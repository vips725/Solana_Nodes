use std::collections::HashMap;
use std::env;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use tonic::transport::Server;
use tonic::{Request, Response, Status};

use crate::collectors::prometheus::AgaveMetricSample;
use crate::intelligence::anomaly::{RpcLatencyDetector, detect_validator_anomalies};
use crate::intelligence::correlation::CrossAgentCorrelator;
use crate::intelligence::reliability::assess_validators;
use crate::intelligence::validator::ValidatorObservation;
use crate::rpc::metrics::RpcObservation;
use crate::storage::postgres::Database;

use crate::transport::proto::monitoring::{
    AgaveMetricSample as ProtoAgaveMetricSample, AgentHeartbeat, ClusterSnapshot, HeartbeatAck,
    IngestAck, ObservationBatch, RpcObservation as ProtoRpcObservation,
    ValidatorObservation as ProtoValidatorObservation,
    monitoring_ingestor_server::{MonitoringIngestor, MonitoringIngestorServer},
};

#[path = "../api.rs"]
pub mod api;

const MAX_VALIDATORS_PER_BATCH: usize = 5_000;
const MAX_RPC_OBSERVATIONS_PER_BATCH: usize = 5_000;
const MAX_AGAVE_METRICS_PER_BATCH: usize = 20_000;

struct MonitoringService {
    database: Database,
    rpc_detector: Mutex<RpcLatencyDetector>,
    cross_agent: Mutex<CrossAgentCorrelator>,
    /// Last time each (agent, entity, code) anomaly was stored. A
    /// delinquent validator otherwise re-emits the identical anomaly
    /// every collection cycle (~200k rows/day observed 2026-12-29),
    /// which helped fill the free Neon quota. In-memory only: a server
    /// restart allows one fresh emission per anomaly, which is fine.
    anomaly_last_stored: Mutex<HashMap<(String, String, String), Instant>>,
}

impl MonitoringService {
    fn new(database: Database) -> Self {
        Self {
            database,
            rpc_detector: Mutex::new(RpcLatencyDetector::default()),
            cross_agent: Mutex::new(CrossAgentCorrelator::default()),
            anomaly_last_stored: Mutex::new(HashMap::new()),
        }
    }
}

// ---------------------------------------------------------
// VALIDATION HELPERS
// ---------------------------------------------------------

fn validate_text(value: &str, field: &str, max_length: usize) -> Result<(), Status> {
    if value.trim().is_empty() {
        return Err(Status::invalid_argument(format!("{field} cannot be empty")));
    }

    if value.len() > max_length {
        return Err(Status::invalid_argument(format!("{field} is too long")));
    }

    Ok(())
}

fn convert_validator(input: ProtoValidatorObservation) -> Result<ValidatorObservation, Status> {
    validate_text(&input.identity, "validator identity", 128)?;
    validate_text(&input.vote_account, "vote account", 128)?;

    if input.commission > 100 {
        return Err(Status::invalid_argument(
            "Validator commission must be between 0 and 100",
        ));
    }

    if let Some(rate) = input.production_rate {
        if !rate.is_finite() || !(0.0..=100.0).contains(&rate) {
            return Err(Status::invalid_argument(
                "Production rate must be between 0 and 100",
            ));
        }
    }

    let commission = u8::try_from(input.commission)
        .map_err(|_| Status::invalid_argument("Invalid commission"))?;

    Ok(ValidatorObservation {
        identity: input.identity,
        vote_account: input.vote_account,
        activated_stake: input.activated_stake,
        commission,
        last_vote: input.last_vote,
        root_slot: input.root_slot,
        assigned_slots: input.assigned_slots,
        produced_blocks: input.produced_blocks,
        missing_slots: input.missing_slots,
        production_rate: input.production_rate,
    })
}

fn convert_rpc_observation(input: ProtoRpcObservation) -> Result<RpcObservation, Status> {
    validate_text(&input.endpoint, "RPC endpoint", 512)?;
    validate_text(&input.method, "RPC method", 128)?;

    if !input.latency_ms.is_finite() || input.latency_ms < 0.0 {
        return Err(Status::invalid_argument(
            "RPC latency must be a finite non-negative number",
        ));
    }

    if let Some(message) = &input.error_message {
        if message.len() > 2_048 {
            return Err(Status::invalid_argument("RPC error message is too long"));
        }
    }

    let timestamp = DateTime::<Utc>::from_timestamp_millis(input.timestamp_unix_ms)
        .ok_or_else(|| Status::invalid_argument("Invalid RPC observation timestamp"))?;

    Ok(RpcObservation {
        timestamp,
        endpoint: input.endpoint,
        method: input.method,
        latency_ms: input.latency_ms,
        success: input.success,
        error_message: input.error_message,
    })
}

fn convert_agave_metric(input: ProtoAgaveMetricSample) -> Result<AgaveMetricSample, Status> {
    validate_text(&input.endpoint, "Agave metrics endpoint", 512)?;
    validate_text(&input.metric_name, "Agave metric name", 256)?;

    if input.labels.len() > 4_096 {
        return Err(Status::invalid_argument("Agave metric labels are too long"));
    }

    if !input.value.is_finite() {
        return Err(Status::invalid_argument(
            "Agave metric value must be finite",
        ));
    }

    let observed_at = DateTime::<Utc>::from_timestamp_millis(input.timestamp_unix_ms)
        .ok_or_else(|| Status::invalid_argument("Invalid Agave metric timestamp"))?;

    Ok(AgaveMetricSample {
        observed_at,
        endpoint: input.endpoint,
        metric_name: input.metric_name,
        labels: input.labels,
        value: input.value,
    })
}

fn validate_cluster_timestamp(timestamp_ms: i64) -> Result<DateTime<Utc>, Status> {
    DateTime::<Utc>::from_timestamp_millis(timestamp_ms)
        .ok_or_else(|| Status::invalid_argument("Invalid batch timestamp"))
}

// ---------------------------------------------------------
// GRPC SERVICE IMPLEMENTATION
// ---------------------------------------------------------

#[tonic::async_trait]
impl MonitoringIngestor for MonitoringService {
    // -----------------------------------------------------
    // AGENT HEARTBEAT
    // -----------------------------------------------------

    async fn heartbeat(
        &self,
        request: Request<AgentHeartbeat>,
    ) -> Result<Response<HeartbeatAck>, Status> {
        let heartbeat = request.into_inner();

        validate_text(&heartbeat.agent_id, "agent_id", 128)?;
        validate_text(&heartbeat.region, "region", 128)?;
        validate_text(&heartbeat.version, "version", 64)?;

        let _sent_at = DateTime::<Utc>::from_timestamp_millis(heartbeat.sent_at_unix_ms)
            .ok_or_else(|| Status::invalid_argument("Invalid heartbeat timestamp"))?;

        // Use server receipt time for liveness.
        // Never trust the agent's clock for online/offline decisions.
        self.database
            .record_agent_heartbeat(
                &heartbeat.agent_id,
                &heartbeat.region,
                &heartbeat.version,
                Utc::now(),
            )
            .await
            .map_err(|error| Status::internal(format!("Could not record heartbeat: {error:#}")))?;

        Ok(Response::new(HeartbeatAck {
            accepted: true,
            server_time_unix_ms: Utc::now().timestamp_millis(),
        }))
    }

    // -----------------------------------------------------
    // OBSERVATION BATCH INGESTION
    // -----------------------------------------------------

    async fn submit_batch(
        &self,
        request: Request<ObservationBatch>,
    ) -> Result<Response<IngestAck>, Status> {
        let batch = request.into_inner();

        validate_text(&batch.agent_id, "agent_id", 128)?;
        validate_text(&batch.region, "region", 128)?;
        validate_text(&batch.batch_id, "batch_id", 256)?;

        if batch.validators.len() > MAX_VALIDATORS_PER_BATCH {
            return Err(Status::resource_exhausted(
                "Too many validator observations",
            ));
        }

        if batch.rpc_observations.len() > MAX_RPC_OBSERVATIONS_PER_BATCH {
            return Err(Status::resource_exhausted("Too many RPC observations"));
        }

        if batch.agave_metrics.len() > MAX_AGAVE_METRICS_PER_BATCH {
            return Err(Status::resource_exhausted("Too many Agave metric samples"));
        }

        let observed_at = validate_cluster_timestamp(batch.observed_at_unix_ms)?;

        let cluster: ClusterSnapshot = batch
            .cluster
            .ok_or_else(|| Status::invalid_argument("Missing cluster snapshot"))?;

        // Convert Protobuf validator observations.
        let validators = batch
            .validators
            .into_iter()
            .map(convert_validator)
            .collect::<Result<Vec<_>, _>>()?;

        // Convert Protobuf RPC observations.
        let rpc_observations = batch
            .rpc_observations
            .into_iter()
            .map(convert_rpc_observation)
            .collect::<Result<Vec<_>, _>>()?;

        // Convert Protobuf Agave metrics.
        let agave_metrics = batch
            .agave_metrics
            .into_iter()
            .map(convert_agave_metric)
            .collect::<Result<Vec<_>, _>>()?;

        // Check duplicate batches.
        let already_received = self
            .database
            .agent_batch_exists(&batch.agent_id, &batch.batch_id)
            .await
            .map_err(|error| {
                Status::internal(format!("Failed to check batch history: {error:#}"))
            })?;

        if already_received {
            return Ok(Response::new(IngestAck {
                duplicate: true,
                ..Default::default()
            }));
        }

        // Calculate validator reliability.
        let assessments = assess_validators(cluster.current_slot, &validators);

        // Detect validator anomalies.
        let mut anomalies = detect_validator_anomalies(cluster.current_slot, &validators);

        // Cross-agent anomaly correlation.
        {
            let mut correlator = self
                .cross_agent
                .lock()
                .map_err(|_| Status::internal("Cross-agent correlator lock failed"))?;

            let corroborated = correlator.observe(&batch.agent_id, &anomalies);

            anomalies.extend(corroborated);
        }

        // RPC anomaly detection.
        {
            let mut detector = self
                .rpc_detector
                .lock()
                .map_err(|_| Status::internal("RPC anomaly detector lock failed"))?;

            let rpc_anomalies = detector.inspect_batch(&batch.agent_id, &rpc_observations);

            anomalies.extend(rpc_anomalies);
        }

        // Dedupe anomalies: store at most one row per
        // (agent, entity, code) per cooldown (default 1h, env
        // ANOMALY_DEDUPE_SECS; 0 disables). Detection/correlation above
        // still see every anomaly — only storage is throttled.
        {
            let cooldown_secs = env::var("ANOMALY_DEDUPE_SECS")
                .ok()
                .and_then(|value| value.trim().parse::<u64>().ok())
                .unwrap_or(3_600);
            if cooldown_secs > 0 {
                let cooldown = Duration::from_secs(cooldown_secs);
                let now = Instant::now();
                let mut last_stored = self
                    .anomaly_last_stored
                    .lock()
                    .map_err(|_| Status::internal("Anomaly dedupe lock failed"))?;
                // Drop expired entries so the map stays bounded.
                last_stored.retain(|_, stored_at| now.duration_since(*stored_at) < cooldown);
                anomalies.retain(|anomaly| {
                    let key = (
                        batch.agent_id.clone(),
                        anomaly.entity.clone(),
                        anomaly.code.clone(),
                    );
                    if last_stored.contains_key(&key) {
                        false
                    } else {
                        last_stored.insert(key, now);
                        true
                    }
                });
            }
        }

        // Persist the complete batch transactionally.
        let inserted = self
            .database
            .save_agent_batch(
                &batch.agent_id,
                &batch.batch_id,
                &batch.region,
                observed_at,
                cluster.current_slot,
                cluster.epoch,
                cluster.slot_index,
                cluster.block_height,
                cluster.current_vote_accounts as usize,
                cluster.delinquent_vote_accounts as usize,
                &validators,
                &rpc_observations,
                &agave_metrics,
                &assessments,
                &anomalies,
            )
            .await
            .map_err(|error| {
                Status::internal(format!("Failed to persist observation batch: {error:#}"))
            })?;

        if !inserted {
            return Ok(Response::new(IngestAck {
                duplicate: true,
                ..Default::default()
            }));
        }

        let mean_score = if assessments.is_empty() {
            0.0
        } else {
            assessments.iter().map(|item| item.score).sum::<f64>() / assessments.len() as f64
        };

        Ok(Response::new(IngestAck {
            duplicate: false,
            accepted_validators: validators.len() as u32,
            accepted_rpc_observations: rpc_observations.len() as u32,
            detected_anomalies: anomalies.len() as u32,
            mean_reliability_score: mean_score,
            accepted_agave_metrics: agave_metrics.len() as u32,
        }))
    }
}

// ---------------------------------------------------------
// CENTRAL SERVER STARTUP
// ---------------------------------------------------------

pub async fn run_server() -> Result<()> {
    let database_url = env::var("DATABASE_URL").context("DATABASE_URL is missing")?;

    let grpc_bind_address =
        env::var("GRPC_BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:50051".to_string());

    let grpc_address: SocketAddr = grpc_bind_address
        .parse()
        .context("Invalid GRPC_BIND_ADDR")?;

    // Connect to PostgreSQL.
    let database = Database::connect(&database_url).await?;

    // Start the retention/prune task (runs immediately, then hourly):
    // deletes rows past each table's retention window so the free Neon
    // storage quota cannot fill up and stall ingestion again.
    crate::storage::retention::spawn_retention_task(database.clone());

    // Start the persistent stale-agent detection task.
    let stale_database = database.clone();

    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(std::time::Duration::from_secs(30));

        loop {
            ticker.tick().await;

            match stale_database.mark_stale_agents(45).await {
                Ok(count) if count > 0 => {
                    println!("Marked {count} monitoring agents offline.");
                }

                Ok(_) => {}

                Err(error) => {
                    eprintln!("Agent stale-status sweep failed: {error:#}");
                }
            }
        }
    });

    // Create the gRPC service.
    let service = MonitoringService::new(database.clone());

    println!("Central reliability engine starting.");

    // Start the gRPC server.
    let grpc_server = async move {
        println!("gRPC listening on {}", grpc_address);

        Server::builder()
            .add_service(MonitoringIngestorServer::new(service))
            .serve(grpc_address)
            .await
            .context("gRPC server failed")
    };

    // Start the Axum REST API using the same database pool.
    let http_server = api::run_api(database);

    println!("Starting gRPC and Axum services.");

    // Run both servers concurrently.
    //
    // gRPC: port 50051
    // Axum: port 8080
    //
    // Neither server blocks the other.
    tokio::try_join!(grpc_server, http_server)?;

    Ok(())
}
