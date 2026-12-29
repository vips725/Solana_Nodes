//! Automatic data-retention (prune) task.
//!
//! Why this exists, in simple words: every collection cycle writes one row
//! per validator (~640) into `validator_observations` and another into
//! `validator_reliability_scores`, plus anomaly rows. Nothing ever deleted
//! old rows, so the free Neon Postgres filled its 1.07 GB storage quota
//! (2026-12-29) and new batches stopped being stored. The dashboard kept
//! serving the last stored batch, which is why its timestamps went stale.
//!
//! This module runs once at server startup and then on an interval
//! (default hourly). For each table it deletes rows older than that
//! table's retention window, in small batches, so no single DELETE holds
//! locks or hammers the database for long. After a table loses a lot of
//! rows it runs a plain `VACUUM` (never `VACUUM FULL`) so Postgres can
//! reuse the freed space for new inserts.
//!
//! Note on Neon storage accounting: deleting rows does not instantly
//! shrink Neon's reported project size — Neon keeps storage history and
//! the reported size can stay high until its own accounting catches up /
//! the monthly quota resets. What matters for ingestion is that freed
//! pages inside the tables get reused by new inserts instead of growing
//! the database further. A manual `VACUUM FULL` would shrink the files
//! but locks the table for the whole rewrite, so it is deliberately NOT
//! run automatically; only run it manually in a maintenance window if
//! ever needed.
//!
//! Every window is env-configurable (hours). Defaults are sized to fit
//! Neon's free 1.07 GB at the default 60s collection interval while
//! covering every window the API actually queries (15 min – 24 h).
//! Raise them if the database plan grows.

use std::time::Duration;

use chrono::{DateTime, Utc};

use crate::storage::postgres::Database;

/// One table's retention rule. Table/column names are hardcoded below —
/// never taken from user input — so interpolating them into SQL is safe.
struct TableRule {
    table: &'static str,
    time_column: &'static str,
    env_var: &'static str,
    default_hours: i64,
}

const RULES: &[TableRule] = &[
    // ~640 rows per cycle: the two big tables. 12 h at 60 s cycles is
    // ~720 points per validator — far more than the history API serves.
    TableRule {
        table: "validator_observations",
        time_column: "timestamp",
        env_var: "RETENTION_VALIDATOR_OBSERVATIONS_HOURS",
        default_hours: 12,
    },
    TableRule {
        table: "validator_reliability_scores",
        time_column: "timestamp",
        env_var: "RETENTION_RELIABILITY_SCORES_HOURS",
        default_hours: 12,
    },
    // Anomalies are deduped to at most one row per validator+code per
    // hour at ingest; 24 h matches the incidents API window.
    TableRule {
        table: "anomaly_events",
        time_column: "occurred_at",
        env_var: "RETENTION_ANOMALY_EVENTS_HOURS",
        default_hours: 24,
    },
    TableRule {
        table: "rpc_observations",
        time_column: "timestamp",
        env_var: "RETENTION_RPC_OBSERVATIONS_HOURS",
        default_hours: 48,
    },
    TableRule {
        table: "agave_metric_samples",
        time_column: "observed_at",
        env_var: "RETENTION_AGAVE_METRIC_SAMPLES_HOURS",
        default_hours: 48,
    },
    TableRule {
        table: "geyser_slot_events",
        time_column: "received_at",
        env_var: "RETENTION_GEYSER_SLOT_EVENTS_HOURS",
        default_hours: 24,
    },
    // One row per cycle: cheap to keep a week for trend charts.
    TableRule {
        table: "cluster_snapshots",
        time_column: "timestamp",
        env_var: "RETENTION_CLUSTER_SNAPSHOTS_HOURS",
        default_hours: 24 * 7,
    },
    TableRule {
        table: "agent_batches",
        time_column: "observed_at",
        env_var: "RETENTION_AGENT_BATCHES_HOURS",
        default_hours: 24 * 7,
    },
    // agent_status is intentionally absent: one row per agent, updated
    // in place, it never grows.
];

fn env_i64(name: &str, default: i64) -> i64 {
    std::env::var(name)
        .ok()
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

fn retention_enabled() -> bool {
    !matches!(
        std::env::var("RETENTION_ENABLED")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "0" | "false" | "no" | "off"
    )
}

/// Delete rows older than `cutoff` from one table, in bounded batches.
/// Returns total rows deleted. Stops early (and reports) if the per-run
/// batch cap is hit; the next run continues where this one left off.
async fn prune_table(
    database: &Database,
    rule: &TableRule,
    cutoff: DateTime<Utc>,
    batch_size: i64,
    max_batches: u64,
) -> Result<u64, sqlx::Error> {
    // ctid subquery = "delete at most batch_size matching rows" without
    // needing a primary key (most of these tables have none).
    let sql = format!(
        "DELETE FROM {table} WHERE ctid IN \
         (SELECT ctid FROM {table} WHERE {column} < $1 LIMIT $2)",
        table = rule.table,
        column = rule.time_column,
    );

    let mut total: u64 = 0;
    for batch in 0..max_batches {
        let deleted = sqlx::query(&sql)
            .bind(cutoff)
            .bind(batch_size)
            .execute(database.pool())
            .await?
            .rows_affected();
        total += deleted;
        if deleted < batch_size as u64 {
            return Ok(total);
        }
        if batch + 1 == max_batches {
            println!(
                "Retention: {} hit per-run cap ({} rows deleted, more remain; next run continues)",
                rule.table, total
            );
        }
        // Brief pause between batches so ingestion/API queries are not
        // starved while a big backlog drains.
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(total)
}

/// One full prune pass over every table. A failure on one table is
/// logged and does not stop the others.
pub async fn run_retention_once(database: &Database) {
    let batch_size = env_i64("RETENTION_BATCH_SIZE", 5_000);
    let max_batches = env_i64("RETENTION_MAX_BATCHES_PER_TABLE", 2_000) as u64;
    // Plain VACUUM only when a table actually freed a meaningful amount.
    let vacuum_threshold = env_i64("RETENTION_VACUUM_MIN_ROWS", 50_000) as u64;
    let now = Utc::now();

    for rule in RULES {
        let hours = env_i64(rule.env_var, rule.default_hours);
        let cutoff = now - chrono::Duration::hours(hours);
        match prune_table(database, rule, cutoff, batch_size, max_batches).await {
            Ok(0) => {}
            Ok(deleted) => {
                println!(
                    "Retention: deleted {deleted} rows from {} (keep last {hours}h)",
                    rule.table
                );
                if deleted >= vacuum_threshold {
                    // Plain VACUUM (not FULL): marks freed space reusable
                    // by new inserts without an exclusive table lock.
                    let vacuum_sql = format!("VACUUM {}", rule.table);
                    match sqlx::query(&vacuum_sql).execute(database.pool()).await {
                        Ok(_) => println!("Retention: VACUUM {} done", rule.table),
                        Err(error) => {
                            eprintln!("Retention: VACUUM {} failed: {error}", rule.table)
                        }
                    }
                }
            }
            Err(error) => {
                eprintln!("Retention: prune of {} failed: {error}", rule.table);
            }
        }
    }
}

/// Spawn the background task: prune once at startup (this is what frees a
/// full database after a deploy), then every RETENTION_INTERVAL_SECS
/// (default 3600 = hourly).
pub fn spawn_retention_task(database: Database) {
    if !retention_enabled() {
        println!("Retention: disabled via RETENTION_ENABLED");
        return;
    }
    let interval_secs = env_i64("RETENTION_INTERVAL_SECS", 3_600) as u64;
    tokio::spawn(async move {
        loop {
            run_retention_once(&database).await;
            tokio::time::sleep(Duration::from_secs(interval_secs)).await;
        }
    });
    println!("Retention: background prune task started (every {interval_secs}s)");
}
