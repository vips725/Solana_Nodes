use std::collections::VecDeque;
use std::env;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::Utc;
use tonic::Request;

use crate::collectors::cluster::{get_block_production, get_current_slot, get_epoch_info};
use crate::collectors::prometheus::scrape_endpoints;
use crate::collectors::validators::get_vote_accounts;
use crate::intelligence::validator::analyse_validators;
use crate::rpc::pool::RpcPool;

use crate::transport::proto::monitoring::{
    AgentHeartbeat, AgaveMetricSample as ProtoAgaveMetricSample,
    ClusterSnapshot, ObservationBatch, RpcObservation as ProtoRpcObservation,
    ValidatorObservation as ProtoValidatorObservation,
    monitoring_ingestor_client::MonitoringIngestorClient,
};

pub async fn run_agent() -> Result<()> {
    let agent_id = env::var("AGENT_ID").context("AGENT_ID must be configured for every agent")?;

    let region = env::var("AGENT_REGION").unwrap_or_else(|_| "local-dev".to_string());

    let grpc_endpoint =
        env::var("GRPC_ENDPOINT").unwrap_or_else(|_| "http://127.0.0.1:50051".to_string());

    let rpc_urls = env::var("RPC_ENDPOINTS")
        .context("RPC_ENDPOINTS is missing")?
        .split(',')
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();

    let rpc = RpcPool::new(rpc_urls)?;

    // Create the gRPC channel.
    // The channel connects lazily when the first request is made.
    let channel = tonic::transport::Endpoint::from_shared(grpc_endpoint.clone())?.connect_lazy();

    let mut client = MonitoringIngestorClient::new(channel);

    // A separate cloned gRPC client sends heartbeats even if RPC collection
    // or batch ingestion is slow.
    let mut heartbeat_client = client.clone();
    let heartbeat_agent_id = agent_id.clone();
    let heartbeat_region = region.clone();
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(15));
        loop {
            ticker.tick().await;
            let heartbeat = AgentHeartbeat {
                agent_id: heartbeat_agent_id.clone(),
                region: heartbeat_region.clone(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                sent_at_unix_ms: Utc::now().timestamp_millis(),
            };

            match heartbeat_client.heartbeat(Request::new(heartbeat)).await {
                Ok(response) => {
                    if response.into_inner().accepted {
                        println!("Heartbeat acknowledged for {heartbeat_agent_id}");
                    } else {
                        eprintln!("Central engine rejected heartbeat for {heartbeat_agent_id}");
                    }
                }
                Err(error) => eprintln!("Heartbeat failed for {heartbeat_agent_id}: {error}"),
            }
        }
    });

    // Keep unsent batches in memory if the central engine is unavailable.
    let mut pending_batches: VecDeque<ObservationBatch> = VecDeque::new();

    let sequence = AtomicU64::new(1);

    let mut interval = tokio::time::interval(Duration::from_secs(10));

    println!("Monitoring agent started.");
    println!("Agent ID: {agent_id}");
    println!("Region: {region}");
    println!("Central engine: {grpc_endpoint}");
    println!("RPC endpoints: {}", rpc.endpoint_count());

    loop {
        interval.tick().await;

        // Don't allow the in-memory queue to grow without a limit.
        if pending_batches.len() < 100 {
            match collect_batch(&rpc, &agent_id, &region, &sequence).await {
                Ok(batch) => {
                    pending_batches.push_back(batch);
                }

                Err(error) => {
                    eprintln!("Collection failed: {error:#}");
                }
            }
        } else {
            eprintln!("Pending queue is full. Skipping this collection cycle.");
        }

        // Try to send the oldest pending batch.
        if let Some(batch) = pending_batches.front().cloned() {
            let mut delivered = false;

            for attempt in 0..3 {
                match client.submit_batch(Request::new(batch.clone())).await {
                    Ok(response) => {
                        let ack = response.into_inner();

                        println!(
                            "Batch {} acknowledged. \
                             Duplicate: {} | Validators: {} | \
                             RPC observations: {} | Agave metrics: {} | Anomalies: {} | \
                             Mean reliability: {:.2}",
                            batch.batch_id,
                            ack.duplicate,
                            ack.accepted_validators,
                            ack.accepted_rpc_observations,
                            ack.accepted_agave_metrics,
                            ack.detected_anomalies,
                            ack.mean_reliability_score
                        );

                        delivered = true;
                        break;
                    }

                    Err(error) => {
                        eprintln!("gRPC attempt {} failed: {}", attempt + 1, error);

                        if attempt < 2 {
                            let delay_ms = 250_u64 * 2_u64.pow(attempt);

                            tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                        }
                    }
                }
            }

            if delivered {
                pending_batches.pop_front();
            } else {
                eprintln!("Batch retained in memory for the next retry cycle.");
            }
        }
    }
}

async fn collect_batch(
    rpc: &RpcPool,
    agent_id: &str,
    region: &str,
    sequence: &AtomicU64,
) -> Result<ObservationBatch> {
    // 1. Collect cluster information.
    let current_slot = get_current_slot(rpc).await?;

    let epoch_info = get_epoch_info(rpc).await?;

    // 2. Collect validator information.
    let vote_accounts = get_vote_accounts(rpc).await?;

    let block_production = get_block_production(rpc).await?;

    // 3. Analyse validators locally before sending.
    let validators = analyse_validators(&vote_accounts, &block_production);

    // 4. Drain RPC observations collected during this cycle.
    let rpc_observations = rpc.take_observations();

    let observed_at = Utc::now();
    let sequence_number = sequence.fetch_add(1, Ordering::Relaxed);

    let batch_id = format!(
        "{}-{}-{}",
        agent_id,
        observed_at.timestamp_millis(),
        sequence_number
    );

    // 5. Convert internal Rust validator data into Protobuf data.
    let proto_validators = validators
        .into_iter()
        .map(|validator| ProtoValidatorObservation {
            identity: validator.identity,
            vote_account: validator.vote_account,
            activated_stake: validator.activated_stake,
            commission: u32::from(validator.commission),
            last_vote: validator.last_vote,
            root_slot: validator.root_slot,
            assigned_slots: validator.assigned_slots,
            produced_blocks: validator.produced_blocks,
            missing_slots: validator.missing_slots,
            production_rate: validator.production_rate,
        })
        .collect();

    // 6. Convert RPC observations into Protobuf data.
    let proto_rpc_observations = rpc_observations
        .into_iter()
        .map(|observation| ProtoRpcObservation {
            timestamp_unix_ms: observation.timestamp.timestamp_millis(),

            endpoint: observation.endpoint,
            method: observation.method,
            latency_ms: observation.latency_ms,
            success: observation.success,
            error_message: observation.error_message,
        })
        .collect();

    // Optional direct scrape of Agave's Prometheus metrics endpoint(s).
    // Configure AGAVE_METRICS_ENDPOINTS as comma-separated HTTP URLs.
    let metrics_endpoints = env::var("AGAVE_METRICS_ENDPOINTS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|endpoint| !endpoint.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();

    let agave_metrics = if metrics_endpoints.is_empty() {
        Vec::new()
    } else {
        scrape_endpoints(&metrics_endpoints).await?
    };

    let proto_agave_metrics = agave_metrics
        .into_iter()
        .map(|sample| ProtoAgaveMetricSample {
            timestamp_unix_ms: sample.observed_at.timestamp_millis(),
            endpoint: sample.endpoint,
            metric_name: sample.metric_name,
            labels: sample.labels,
            value: sample.value,
        })
        .collect();

    Ok(ObservationBatch {
        agent_id: agent_id.to_string(),
        region: region.to_string(),
        batch_id,

        observed_at_unix_ms: observed_at.timestamp_millis(),

        cluster: Some(ClusterSnapshot {
            current_slot,
            epoch: epoch_info.epoch,
            slot_index: epoch_info.slot_index,
            block_height: epoch_info.block_height,

            current_vote_accounts: u32::try_from(vote_accounts.current.len())
                .context("Too many current vote accounts")?,

            delinquent_vote_accounts: u32::try_from(vote_accounts.delinquent.len())
                .context("Too many delinquent vote accounts")?,
        }),

        validators: proto_validators,
        rpc_observations: proto_rpc_observations,
        agave_metrics: proto_agave_metrics,
    })
}

        