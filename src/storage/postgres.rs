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
