use crate::intelligence::anomaly::AnomalyEvent;
use crate::intelligence::reliability::ReliabilityAssessment;
use anyhow::{Context, Result, anyhow};

use chrono::{DateTime, Utc};
use sqlx::{PgPool, postgres::PgPoolOptions};

use crate::intelligence::validator::ValidatorObservation;
use crate::rpc::metrics::RpcObservation;

use serde::Serialize;
use sqlx::Row;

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
        let migrations_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("migrations");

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

    pub async fn save_rpc_observations(&self, observations: &[RpcObservation]) -> Result<()> {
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
                "#,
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

        let current_validators = i32::try_from(current_validators)?;

        let delinquent_validators = i32::try_from(delinquent_validators)?;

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
            "#,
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
            let activated_stake = i64::try_from(validator.activated_stake)?;

            let last_vote = i64::try_from(validator.last_vote)?;

            let root_slot = i64::try_from(validator.root_slot)?;

            let assigned_slots = i64::try_from(validator.assigned_slots)?;

            let produced_blocks = i64::try_from(validator.produced_blocks)?;

            let missing_slots = i64::try_from(validator.missing_slots)?;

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
                "#,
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
    pub async fn agent_batch_exists(&self, agent_id: &str, batch_id: &str) -> Result<bool> {
        let exists = sqlx::query_scalar::<_, bool>(
            r#"
        SELECT EXISTS (
            SELECT 1
            FROM agent_batches
            WHERE agent_id = $1 AND batch_id = $2
        )
        "#,
        )
        .bind(agent_id)
        .bind(batch_id)
        .fetch_one(&self.pool)
        .await?;

        Ok(exists)
    }

    pub async fn save_agent_batch(
        &self,
        agent_id: &str,
        batch_id: &str,
        region: &str,
        observed_at: DateTime<Utc>,

        current_slot: u64,
        epoch: u64,
        slot_index: u64,
        block_height: u64,

        current_validators: usize,
        delinquent_validators: usize,

        validators: &[ValidatorObservation],
        rpc_observations: &[RpcObservation],

        assessments: &[ReliabilityAssessment],
        anomalies: &[AnomalyEvent],
    ) -> Result<bool> {
        let mut tx = self.pool.begin().await?;

        // The database constraint is the final protection against
        // two copies of the same batch being committed concurrently.
        let inserted = sqlx::query_scalar::<_, String>(
            r#"
        INSERT INTO agent_batches (
            agent_id,
            batch_id,
            region,
            observed_at,
            validator_count,
            rpc_observation_count
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        ON CONFLICT (agent_id, batch_id) DO NOTHING
        RETURNING batch_id
        "#,
        )
        .bind(agent_id)
        .bind(batch_id)
        .bind(region)
        .bind(observed_at)
        .bind(i32::try_from(validators.len())?)
        .bind(i32::try_from(rpc_observations.len())?)
        .fetch_optional(&mut *tx)
        .await?;

        // Already received and committed.
        if inserted.is_none() {
            tx.rollback().await?;
            return Ok(false);
        }

        let current_slot = i64::try_from(current_slot)?;
        let epoch = i64::try_from(epoch)?;
        let slot_index = i64::try_from(slot_index)?;
        let block_height = i64::try_from(block_height)?;

        let current_validators = i32::try_from(current_validators)?;
        let delinquent_validators = i32::try_from(delinquent_validators)?;

        // 1. Save the cluster snapshot.
        sqlx::query(
            r#"
        INSERT INTO cluster_snapshots (
            timestamp,
            agent_id,
            current_slot,
            epoch,
            slot_index,
            block_height,
            current_vote_accounts,
            delinquent_vote_accounts
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        "#,
        )
        .bind(observed_at)
        .bind(agent_id)
        .bind(current_slot)
        .bind(epoch)
        .bind(slot_index)
        .bind(block_height)
        .bind(current_validators)
        .bind(delinquent_validators)
        .execute(&mut *tx)
        .await?;

        // 2. Save all RPC observations.
        for observation in rpc_observations {
            sqlx::query(
                r#"
            INSERT INTO rpc_observations (
                timestamp,
                agent_id,
                endpoint,
                method,
                latency_ms,
                success,
                error_message
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            "#,
            )
            .bind(observation.timestamp)
            .bind(agent_id)
            .bind(&observation.endpoint)
            .bind(&observation.method)
            .bind(observation.latency_ms)
            .bind(observation.success)
            .bind(&observation.error_message)
            .execute(&mut *tx)
            .await?;
        }

        // 3. Save validator observations.
        for validator in validators {
            sqlx::query(
                r#"
            INSERT INTO validator_observations (
                timestamp,
                agent_id,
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
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
            "#,
            )
            .bind(observed_at)
            .bind(agent_id)
            .bind(&validator.identity)
            .bind(&validator.vote_account)
            .bind(i64::try_from(validator.activated_stake)?)
            .bind(i32::from(validator.commission))
            .bind(i64::try_from(validator.last_vote)?)
            .bind(i64::try_from(validator.root_slot)?)
            .bind(i64::try_from(validator.assigned_slots)?)
            .bind(i64::try_from(validator.produced_blocks)?)
            .bind(i64::try_from(validator.missing_slots)?)
            .bind(validator.production_rate)
            .execute(&mut *tx)
            .await?;
        }

        // 4. Save the reliability scores.
        for assessment in assessments {
            sqlx::query(
                r#"
            INSERT INTO validator_reliability_scores (
                timestamp,
                agent_id,
                identity,
                score,
                production_score,
                vote_freshness_score,
                root_freshness_score,
                vote_lag_slots,
                root_lag_slots
            )
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
            "#,
            )
            .bind(observed_at)
            .bind(agent_id)
            .bind(&assessment.identity)
            .bind(assessment.score)
            .bind(assessment.production_score)
            .bind(assessment.vote_freshness_score)
            .bind(assessment.root_freshness_score)
            .bind(i64::try_from(assessment.vote_lag_slots)?)
            .bind(i64::try_from(assessment.root_lag_slots)?)
            .execute(&mut *tx)
            .await?;
        }

        // 5. Save detected anomaly events.
        for anomaly in anomalies {
            sqlx::query(
                r#"
            INSERT INTO anomaly_events (
                occurred_at,
                agent_id,
                source,
                entity,
                code,
                severity,
                message,
                value
            )
            VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
            "#,
            )
            .bind(observed_at)
            .bind(agent_id)
            .bind(&anomaly.source)
            .bind(&anomaly.entity)
            .bind(&anomaly.code)
            .bind(&anomaly.severity)
            .bind(&anomaly.message)
            .bind(anomaly.value)
            .execute(&mut *tx)
            .await?;
        }

        // Commit the batch and all its related records together.
        tx.commit().await?;

        Ok(true)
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
            "#,
        )
        .bind(identity)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn get_rpc_summary(&self) -> Result<Vec<RpcSummaryRow>> {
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
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }
}

#[derive(Debug,Serialize, sqlx::FromRow)]
pub struct ValidatorHistoryRow {
    pub timestamp: DateTime<Utc>,
    pub identity: String,
    pub assigned_slots: i64,
    pub produced_blocks: i64,
    pub missing_slots: i64,
    pub production_rate: Option<f64>,
}

#[derive(Debug,Serialize, sqlx::FromRow)]
pub struct RpcSummaryRow {
    pub endpoint: String,
    pub method: String,
    pub total_requests: i64,
    pub successful_requests: i64,
    pub failed_requests: i64,
    pub average_latency_ms: Option<f64>,
        pub async fn get_dashboard_summary(
        &self,
    ) -> Result<serde_json::Value> {
        let latest_cluster = sqlx::query(
            r#"
            SELECT
                timestamp,
                agent_id,
                current_slot,
                epoch,
                slot_index,
                block_height,
                current_vote_accounts,
                delinquent_vote_accounts
            FROM cluster_snapshots
            ORDER BY timestamp DESC
            LIMIT 1
            "#,
        )
        .fetch_optional(&self.pool)
        .await?;

        let online_agents: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM agent_status WHERE status = 'online'",
        )
        .fetch_one(&self.pool)
        .await?;

        let total_agents: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM agent_status",
        )
        .fetch_one(&self.pool)
        .await?;

        let validator_count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(DISTINCT identity)
            FROM validator_observations
            WHERE timestamp >= NOW() - INTERVAL '15 minutes'
            "#,
        )
        .fetch_one(&self.pool)
        .await?;

        let mean_reliability: Option<f64> = sqlx::query_scalar(
            r#"
            SELECT AVG(score)::DOUBLE PRECISION
            FROM validator_reliability_scores
            WHERE timestamp >= NOW() - INTERVAL '1 hour'
            "#,
        )
        .fetch_one(&self.pool)
        .await?;

        let recent_anomalies: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM anomaly_events
            WHERE occurred_at >= NOW() - INTERVAL '24 hours'
            "#,
        )
        .fetch_one(&self.pool)
        .await?;

        let critical_anomalies: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM anomaly_events
            WHERE severity = 'critical'
              AND occurred_at >= NOW() - INTERVAL '24 hours'
            "#,
        )
        .fetch_one(&self.pool)
        .await?;

        let cluster = if let Some(row) = latest_cluster {
            serde_json::json!({
                "timestamp": row.try_get::<chrono::DateTime<Utc>, _>("timestamp")?,
                "agent_id": row.try_get::<String, _>("agent_id")?,
                "current_slot": row.try_get::<i64, _>("current_slot")?,
                "epoch": row.try_get::<i64, _>("epoch")?,
                "slot_index": row.try_get::<i64, _>("slot_index")?,
                "block_height": row.try_get::<i64, _>("block_height")?,
                "current_vote_accounts": row.try_get::<i32, _>("current_vote_accounts")?,
                "delinquent_vote_accounts": row.try_get::<i32, _>("delinquent_vote_accounts")?
            })
        } else {
            serde_json::Value::Null
        };

        Ok(serde_json::json!({
            "online_agents": online_agents,
            "total_agents": total_agents,
            "validator_count": validator_count,
            "mean_reliability": mean_reliability,
            "recent_anomalies": recent_anomalies,
            "critical_anomalies": critical_anomalies,
            "cluster": cluster
        }))
    }

    pub async fn get_agents(
        &self,
    ) -> Result<Vec<AgentStatusApiRow>> {
        let rows = sqlx::query_as::<_, AgentStatusApiRow>(
            r#"
            SELECT
                agent_id,
                region,
                version,
                first_seen_at,
                last_seen_at,
                last_heartbeat_at,
                status
            FROM agent_status
            ORDER BY last_heartbeat_at DESC
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn get_latest_validators(
        &self,
        limit: i64,
    ) -> Result<Vec<ValidatorApiRow>> {
        let rows = sqlx::query_as::<_, ValidatorApiRow>(
            r#"
            SELECT *
            FROM (
                SELECT DISTINCT ON (v.identity)
                    v.timestamp,
                    v.agent_id,
                    v.identity,
                    v.vote_account,
                    v.activated_stake,
                    v.commission,
                    v.last_vote,
                    v.root_slot,
                    v.assigned_slots,
                    v.produced_blocks,
                    v.missing_slots,
                    v.production_rate,
                    score.reliability_score
                FROM validator_observations v
                LEFT JOIN LATERAL (
                    SELECT s.score AS reliability_score
                    FROM validator_reliability_scores s
                    WHERE s.identity = v.identity
                    ORDER BY s.timestamp DESC
                    LIMIT 1
                ) score ON TRUE
                ORDER BY v.identity, v.timestamp DESC
            ) latest
            ORDER BY reliability_score ASC NULLS LAST, timestamp DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn get_anomalies(
        &self,
        limit: i64,
        severity: Option<&str>,
    ) -> Result<Vec<AnomalyApiRow>> {
        let rows = sqlx::query_as::<_, AnomalyApiRow>(
            r#"
            SELECT
                id,
                occurred_at,
                agent_id,
                source,
                entity,
                code,
                severity,
                message,
                value
            FROM anomaly_events
            WHERE ($1::TEXT IS NULL OR severity = $1)
            ORDER BY occurred_at DESC
            LIMIT $2
            "#,
        )
        .bind(severity)
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    // An incident is currently an aggregation of similar anomaly
    // events for the same entity and anomaly code during the last day.
    // This is a first-pass grouping, not a human-confirmed incident.
    pub async fn get_incidents(
        &self,
        limit: i64,
    ) -> Result<Vec<IncidentApiRow>> {
        let rows = sqlx::query_as::<_, IncidentApiRow>(
            r#"
            SELECT
                entity,
                code,
                CASE
                    WHEN BOOL_OR(severity = 'critical') THEN 'critical'
                    WHEN BOOL_OR(severity = 'warning') THEN 'warning'
                    ELSE 'info'
                END AS severity,
                COUNT(*)::BIGINT AS event_count,
                COUNT(DISTINCT agent_id)::BIGINT AS reporter_count,
                MIN(occurred_at) AS first_seen,
                MAX(occurred_at) AS last_seen,
                (ARRAY_AGG(message ORDER BY occurred_at DESC))[1]
                    AS latest_message
            FROM anomaly_events
            WHERE occurred_at >= NOW() - INTERVAL '24 hours'
            GROUP BY entity, code
            ORDER BY MAX(occurred_at) DESC
            LIMIT $1
            "#,
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    pub async fn get_metrics_timeseries(
        &self,
        hours: i64,
    ) -> Result<Vec<MetricTimeseriesRow>> {
        let rows = sqlx::query_as::<_, MetricTimeseriesRow>(
            r#"
            SELECT
                time_bucket(INTERVAL '5 minutes', timestamp) AS bucket,
                MAX(current_slot)::BIGINT AS current_slot,
                AVG(current_vote_accounts)::DOUBLE PRECISION
                    AS average_vote_accounts,
                AVG(delinquent_vote_accounts)::DOUBLE PRECISION
                    AS average_delinquent_vote_accounts
            FROM cluster_snapshots
            WHERE timestamp >= NOW() - ($1 * INTERVAL '1 hour')
            GROUP BY bucket
            ORDER BY bucket ASC
            "#,
        )
        .bind(hours)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }
}
#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AgentStatusApiRow {
    pub agent_id: String,
    pub region: String,
    pub version: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub last_heartbeat_at: DateTime<Utc>,
    pub status: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct ValidatorApiRow {
    pub timestamp: DateTime<Utc>,
    pub agent_id: String,
    pub identity: String,
    pub vote_account: String,
    pub activated_stake: i64,
    pub commission: i32,
    pub last_vote: i64,
    pub root_slot: i64,
    pub assigned_slots: i64,
    pub produced_blocks: i64,
    pub missing_slots: i64,
    pub production_rate: Option<f64>,
    pub reliability_score: Option<f64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct AnomalyApiRow {
    pub id: i64,
    pub occurred_at: DateTime<Utc>,
    pub agent_id: String,
    pub source: String,
    pub entity: String,
    pub code: String,
    pub severity: String,
    pub message: String,
    pub value: Option<f64>,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct IncidentApiRow {
    pub entity: String,
    pub code: String,
    pub severity: String,
    pub event_count: i64,
    pub reporter_count: i64,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
    pub latest_message: String,
}

#[derive(Debug, Serialize, sqlx::FromRow)]
pub struct MetricTimeseriesRow {
    pub bucket: DateTime<Utc>,
    pub current_slot: i64,
    pub average_vote_accounts: Option<f64>,
    pub average_delinquent_vote_accounts: Option<f64>,
}

