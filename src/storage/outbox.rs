use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::Utc;
use prost::Message;

use sqlx::{
    Row,
    SqlitePool,
    sqlite::{
        SqliteConnectOptions,
        SqliteJournalMode,
        SqlitePoolOptions,
        SqliteSynchronous,
    },
};

use crate::transport::proto::monitoring::ObservationBatch;

#[derive(Clone)]
pub struct DurableOutbox {
    pool: SqlitePool,
}

pub struct QueuedBatch {
    pub id: i64,
    pub batch: ObservationBatch,
    pub attempts: i64,
}

impl DurableOutbox {
    /// Opens or creates the local SQLite outbox.
    pub async fn connect(path: &str) -> Result<Self> {
        // Create the parent directory if it does not exist.
        let database_path = Path::new(path);

        if let Some(parent) = database_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            tokio::fs::create_dir_all(parent)
                .await
                .context("Could not create outbox directory")?;
        }

        // Configure SQLite for durable local queue storage.
        let options = SqliteConnectOptions::new()
            .filename(database_path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Full)
            .busy_timeout(Duration::from_secs(5));

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .context("Could not open local SQLite outbox")?;

        // Create the queue table.
        sqlx::query(
            r#"
            CREATE TABLE IF NOT EXISTS agent_outbox (
                id INTEGER PRIMARY KEY AUTOINCREMENT,

                agent_id TEXT NOT NULL,
                batch_id TEXT NOT NULL,

                payload BLOB NOT NULL,

                created_at_ms INTEGER NOT NULL,

                attempts INTEGER NOT NULL DEFAULT 0,
                last_attempt_at_ms INTEGER,
                last_error TEXT,

                UNIQUE(agent_id, batch_id)
            )
            "#,
        )
        .execute(&pool)
        .await
        .context("Could not create agent outbox table")?;

        sqlx::query(
            r#"
            CREATE INDEX IF NOT EXISTS idx_agent_outbox_order
            ON agent_outbox(agent_id, id)
            "#,
        )
        .execute(&pool)
        .await?;

        println!("Durable SQLite outbox connected: {path}");

        Ok(Self { pool })
    }

    /// Stores a Protobuf observation batch before network delivery.
    ///
    /// Returns true if a new batch was inserted.
    /// Returns false if the same agent/batch ID already exists.
    pub async fn enqueue(
        &self,
        batch: &ObservationBatch,
    ) -> Result<bool> {
        let payload = batch.encode_to_vec();

        let result = sqlx::query(
            r#"
            INSERT INTO agent_outbox (
                agent_id,
                batch_id,
                payload,
                created_at_ms
            )
            VALUES (?, ?, ?, ?)
            ON CONFLICT(agent_id, batch_id) DO NOTHING
            "#,
        )
        .bind(&batch.agent_id)
        .bind(&batch.batch_id)
        .bind(payload)
        .bind(Utc::now().timestamp_millis())
        .execute(&self.pool)
        .await
        .context("Could not enqueue observation batch")?;

        Ok(result.rows_affected() == 1)
    }

    /// Returns the oldest pending batch for this agent.
    pub async fn next_pending_batch(
        &self,
        agent_id: &str,
    ) -> Result<Option<QueuedBatch>> {
        let row = sqlx::query(
            r#"
            SELECT id, payload, attempts
            FROM agent_outbox
            WHERE agent_id = ?
            ORDER BY id ASC
            LIMIT 1
            "#,
        )
        .bind(agent_id)
        .fetch_optional(&self.pool)
        .await
        .context("Could not read pending outbox batch")?;

        let Some(row) = row else {
            return Ok(None);
        };

        let id: i64 = row.try_get("id")?;
        let payload: Vec<u8> = row.try_get("payload")?;
        let attempts: i64 = row.try_get("attempts")?;

        // Decode the original Protobuf message.
        let batch = ObservationBatch::decode(payload.as_slice())
            .context("Could not decode stored Protobuf batch")?;

        Ok(Some(QueuedBatch {
            id,
            batch,
            attempts,
        }))
    }

    /// Returns the number of batches waiting for this agent.
    pub async fn pending_count(
        &self,
        agent_id: &str,
    ) -> Result<usize> {
        let count: i64 = sqlx::query_scalar(
            r#"
            SELECT COUNT(*)
            FROM agent_outbox
            WHERE agent_id = ?
            "#,
        )
        .bind(agent_id)
        .fetch_one(&self.pool)
        .await?;

        usize::try_from(count)
            .context("Invalid pending outbox count")
    }

    /// Records a failed delivery attempt but retains the batch.
    pub async fn record_failure(
        &self,
        id: i64,
        error: &str,
    ) -> Result<()> {
        let last_error: String =
            error.chars().take(2_000).collect();

        sqlx::query(
            r#"
            UPDATE agent_outbox
            SET
                attempts = attempts + 1,
                last_attempt_at_ms = ?,
                last_error = ?
            WHERE id = ?
            "#,
        )
        .bind(Utc::now().timestamp_millis())
        .bind(last_error)
        .bind(id)
        .execute(&self.pool)
        .await
        .context("Could not record outbox delivery failure")?;

        Ok(())
    }

    /// Deletes a batch only after the central server acknowledges it.
    pub async fn acknowledge(&self, id: i64) -> Result<()> {
        sqlx::query(
            r#"
            DELETE FROM agent_outbox
            WHERE id = ?
            "#,
        )
        .bind(id)
        .execute(&self.pool)
        .await
        .context("Could not remove acknowledged batch")?;

        Ok(())
    }
}