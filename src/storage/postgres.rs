
use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Utc};
use sqlx::{postgres::PgPoolOptions, PgPool};

use crate::intelligence::validator::ValidatorObservation;
use crate::rpc::metrics::RpcObservation;

pub struct Database {
    pool: PgPool,
}

impl Database {
    
pub async fn connect(database_url: &str) -> Result<Self> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await
        .context("Failed to connect to PostgreSQL")?;

    // Resolve migrations from the Cargo project root.
    let migrations_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("migrations");

    // Load and execute migrations at runtime.
    let migrator = sqlx::migrate::Migrator::new(migrations_path)
        .await
        .context("Failed to load database migrations")?;

    migrator
        .run(&pool)
        .await
        .context("Failed to run database migrations")?;

    println!("PostgreSQL + TimescaleDB connected.");

    Ok(Self { pool })
}

    pub async fn save_rpc_observations(
        &self,
        observations: &[RpcObservation],
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;

        for observation in observations {
            sqlx::query(
                r#"
                INSERT INTO rpc_observations (
                    timestamp,
                    endpoint,
                    method,
                    latency_ms,
                    success,
                    error_message
                )
                VALUES ($1, $2, $3, $4, $5, $6)
                "#
            )
            .bind(observation.timestamp)
            .bind(&observation.endpoint)
            .bind(&observation.method)
            .bind(observation.latency_ms)
            .bind(observation.success)
            .bind(&observation.error_message)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;

        Ok(())
    }

    pub async fn save_cluster_snapshot(
        &self,
        timestamp: DateTime<Utc>,
        slot: u64,
        epoch: u64,
        slot_index: u64,
        current_validators: usize,
        delinquent_validators: usize,
    ) -> Result<()> {
        let slot = i64::try_from(slot)?;
        let epoch = i64::try_from(epoch)?;
        let slot_index = i64::try_from(slot_index)?;

        let current_validators =
            i32::try_from(current_validators)?;

        let delinquent_validators =
            i32::try_from(delinquent_validators)?;

        sqlx::query(
            r#"
            INSERT INTO cluster_snapshots (
                timestamp,
                current_slot,
                epoch,
                slot_index,
                current_vote_accounts,
                delinquent_vote_accounts
            )
            VALUES ($1, $2, $3, $4, $5, $6)
            "#
        )
        .bind(timestamp)
        .bind(slot)
        .bind(epoch)
        .bind(slot_index)
        .bind(current_validators)
        .bind(delinquent_validators)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    pub async fn save_validator_observations(
        &self,
        timestamp: DateTime<Utc>,
        validators: &[ValidatorObservation],
    ) -> Result<()> {
        let mut tx = self.pool.begin().await?;

        for validator in validators {
            let activated_stake =
                i64::try_from(validator.activated_stake)?;

            let last_vote =
                i64::try_from(validator.last_vote)?;

            let root_slot =
                i64::try_from(validator.root_slot)?;

            let assigned_slots =
                i64::try_from(validator.assigned_slots)?;

            let produced_blocks =
                i64::try_from(validator.produced_blocks)?;

            let missing_slots =
                i64::try_from(validator.missing_slots)?;

            sqlx::query(
                r#"
                INSERT INTO validator_observations (
                    timestamp,
                    identity,
                    vote_account,
                    activated_stake,
                    commission,
                    last_vote,
                    root_slot,
                    assigned_slots,
                    produced_blocks,
                    missing_slots,
                    production_rate
                )
                VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)
                "#
            )
            .bind(timestamp)
            .bind(&validator.identity)
            .bind(&validator.vote_account)
            .bind(activated_stake)
            .bind(i32::from(validator.commission))
            .bind(last_vote)
            .bind(root_slot)
            .bind(assigned_slots)
            .bind(produced_blocks)
            .bind(missing_slots)
            .bind(validator.production_rate)
            .execute(&mut *tx)
            .await?;
        }

        tx.commit().await?;

        Ok(())
    }

    pub async fn get_validator_history(
        &self,
        identity: &str,
        limit: i64,
    ) -> Result<Vec<ValidatorHistoryRow>> {
        if limit <= 0 {
            return Err(anyhow!("History limit must be positive"));
        }

        let rows = sqlx::query_as::<_, ValidatorHistoryRow>(
            r#"
            SELECT
                timestamp,
                identity,
                assigned_slots,
                produced_blocks,
                missing_slots,
                production_rate
            FROM validator_observations
            WHERE identity = $1
            ORDER BY timestamp DESC
            LIMIT $2
            "#
        )
        .bind(identity)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn get_rpc_summary(
        &self,
    ) -> Result<Vec<RpcSummaryRow>> {
        let rows = sqlx::query_as::<_, RpcSummaryRow>(
            r#"
            SELECT
                endpoint,
                method,
                COUNT(*)::BIGINT AS total_requests,
                COUNT(*) FILTER (WHERE success)::BIGINT
                    AS successful_requests,
                COUNT(*) FILTER (WHERE NOT success)::BIGINT
                    AS failed_requests,
                AVG(latency_ms)::DOUBLE PRECISION
                    AS average_latency_ms
            FROM rpc_observations
            WHERE timestamp > NOW() - INTERVAL '1 hour'
            GROUP BY endpoint, method
            ORDER BY endpoint, method
            "#
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }
}

#[derive(Debug, sqlx::FromRow)]
pub struct ValidatorHistoryRow {
    pub timestamp: DateTime<Utc>,
    pub identity: String,
    pub assigned_slots: i64,
    pub produced_blocks: i64,
    pub missing_slots: i64,
    pub production_rate: Option<f64>,
}

#[derive(Debug, sqlx::FromRow)]
pub struct RpcSummaryRow {
    pub endpoint: String,
    pub method: String,
    pub total_requests: i64,
    pub successful_requests: i64,
    pub failed_requests: i64,
    pub average_latency_ms: Option<f64>,
}
