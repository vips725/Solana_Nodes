use std::env;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::Utc;
use tonic::Request;

use crate::collectors::cluster::{
    get_block_production,
    get_current_slot,
    get_epoch_info,
};
use crate::collectors::prometheus::scrape_endpoints;
use crate::collectors::validators::get_vote_accounts;
use crate::intelligence::validator::analyse_validators;
use crate::rpc::pool::RpcPool;
use crate::storage::outbox::DurableOutbox;

use crate::transport::proto::monitoring::{
    AgentHeartbeat,
    AgaveMetricSample as ProtoAgaveMetricSample,
    ClusterSnapshot,
    ObservationBatch,
    RpcObservation as ProtoRpcObservation,
    ValidatorObservation as ProtoValidatorObservation,
    monitoring_ingestor_client::MonitoringIngestorClient,
};

const COLLECTION_INTERVAL_SECONDS: u64 = 10;
const HEARTBEAT_INTERVAL_SECONDS: u64 = 15;
const MAX_PENDING_BATCHES: usize = 1_000;

pub async fn run_agent() -> Result<()> {
    let agent_id = env::var("AGENT_ID")
        .context("AGENT_ID must be configured for every agent")?;

    let region = env::var("AGENT_REGION")
        .unwrap_or_else(|_| "local-dev".to_string());

    let grpc_endpoint = env::var("GRPC_ENDPOINT")
        .unwrap_or_else(|_| "http://127.0.0.1:50051".to_string());

    let rpc_urls = env::var("RPC_ENDPOINTS")
        .context("RPC_ENDPOINTS is missing")?
        .split(',')
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();

    let rpc = RpcPool::new(rpc_urls)?;

    // Sanitize the agent ID before using it in a local file path.
    let safe_agent_id: String = agent_id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric()
                || character == '-'
                || character == '_'
            {
                character
            } else {
                '_'
            }
        })
        .collect();

    let outbox_path = env::var("OUTBOX_PATH")
        .unwrap_or_else(|_| {
            format!("data/{safe_agent_id}.sqlite")
        });

    // Open the durable local batch queue.
    let outbox = DurableOutbox::connect(&outbox_path).await?;

    // Create the gRPC channel.
    let channel = tonic::transport::Endpoint::from_shared(
        grpc_endpoint.clone(),
    )?
    .connect_lazy();

    let mut client = MonitoringIngestorClient::new(channel.clone());

    // Run heartbeats independently of batch collection and delivery.
    let mut heartbeat_client =
        MonitoringIngestorClient::new(channel);

    let heartbeat_agent_id = agent_id.clone();
    let heartbeat_region = region.clone();

    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(
            Duration::from_secs(HEARTBEAT_INTERVAL_SECONDS),
        );

        ticker.set_missed_tick_behavior(
            tokio::time::MissedTickBehavior::Skip,
        );

        loop {
            ticker.tick().await;

            let heartbeat = AgentHeartbeat {
                agent_id: heartbeat_agent_id.clone(),
                region: heartbeat_region.clone(),
                version: env!("CARGO_PKG_VERSION").to_string(),
                sent_at_unix_ms: Utc::now().timestamp_millis(),
            };

            match heartbeat_client
                .heartbeat(Request::new(heartbeat))
                .await
            {
                Ok(response) => {
                    let inner = response.into_inner();
                    if inner.accepted {
                        println!(
                            "Heartbeat acknowledged: {heartbeat_agent_id}"
                        );
                    } else {
                        eprintln!(
                            "Heartbeat rejected: {heartbeat_agent_id}"
                        );
                    }
                }
                Err(error) => {
                    eprintln!(
                        "Heartbeat failed for {heartbeat_agent_id}: {error}"
                    );
                }
            }
        }
    });

    let sequence = AtomicU64::new(1);

    let mut interval = tokio::time::interval(
        Duration::from_secs(COLLECTION_INTERVAL_SECONDS),
    );

    println!("Monitoring agent started.");
    println!("Agent ID: {agent_id}");
    println!("Region: {region}");
    println!("Central engine: {grpc_endpoint}");
    println!("RPC endpoints: {}", rpc.endpoint_count());
    println!("Durable outbox: {outbox_path}");

    let pending = outbox.pending_count(&agent_id).await?;

    println!("Recovered {pending} pending batches from local storage.");

    loop {
        interval.tick().await;

        // Step 1: Collect and persist a new batch.
        let pending_count = outbox.pending_count(&agent_id).await?;

        if pending_count < MAX_PENDING_BATCHES {
            match collect_batch(
                &rpc,
                &agent_id,
                &region,
                &sequence,
            )
            .await
            {
                Ok(batch) => {
                    match outbox.enqueue(&batch).await {
                        Ok(true) => {
                            println!(
                                "Batch persisted locally: {}",
                                batch.batch_id
                            );
                        }

                        Ok(false) => {
                            println!(
                                "Batch already exists in outbox: {}",
                                batch.batch_id
                            );
                        }

                        Err(error) => {
                            eprintln!(
                                "Could not persist batch locally: {error:#}"
                            );
                        }
                    }
                }

                Err(error) => {
                    eprintln!("Collection failed: {error:#}");
                }
            }
        } else {
            eprintln!(
                "Outbox is full ({pending_count} batches). \
                 Skipping collection until delivery catches up."
            );
        }

        // Step 2: Retrieve the oldest batch from SQLite.
        let queued = match outbox
            .next_pending_batch(&agent_id)
            .await
        {
            Ok(Some(queued)) => queued,

            Ok(None) => continue,

            Err(error) => {
                eprintln!("Could not read local outbox: {error:#}");
                continue;
            }
        };

        println!(
            "Sending batch {} (previous attempts: {})",
            queued.batch.batch_id,
            queued.attempts
        );

        // Step 3: Send the batch with bounded retries.
        let mut delivered = false;
        let mut last_error = String::new();

        for attempt in 0..3 {
            match client
                .submit_batch(Request::new(queued.batch.clone()))
                .await
            {
                Ok(response) => {
                    let ack = response.into_inner();

                    println!(
                        "Batch acknowledged: {} | Duplicate: {} | \
                         Validators: {} | RPC observations: {} | \
                         Agave metrics: {} | Anomalies: {} | \
                         Mean reliability: {:.2}",
                        queued.batch.batch_id,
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
                    last_error = error.to_string();

                    eprintln!(
                        "Delivery attempt {} failed: {}",
                        attempt + 1,
                        last_error
                    );

                    if attempt < 2 {
                        let delay_ms =
                            250_u64 * 2_u64.pow(attempt);

                        tokio::time::sleep(
                            Duration::from_millis(delay_ms),
                        )
                        .await;
                    }
                }
            }
        }

        // Step 4: Delete only after the central server acknowledges.
        if delivered {
            outbox.acknowledge(queued.id).await?;

            println!(
                "Batch removed from local outbox: {}",
                queued.batch.batch_id
            );
        } else {
            // Failed batches remain on disk for the next cycle/restart.
            outbox
                .record_failure(queued.id, &last_error)
                .await?;

            eprintln!(
                "Batch retained in SQLite for later retry: {}",
                queued.batch.batch_id
            );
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

    // 3. Analyse validators locally.
    let validators =
        analyse_validators(&vote_accounts, &block_production);

    // 4. Get RPC observations from this collection cycle.
    let rpc_observations = rpc.take_observations();

    let observed_at = Utc::now();

    let sequence_number =
        sequence.fetch_add(1, Ordering::Relaxed);

    let batch_id = format!(
        "{}-{}-{}",
        agent_id,
        observed_at.timestamp_millis(),
        sequence_number
    );

    // 5. Convert validator observations to Protobuf.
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

    // 6. Convert RPC observations to Protobuf.
    let proto_rpc_observations = rpc_observations
        .into_iter()
        .map(|observation| ProtoRpcObservation {
            timestamp_unix_ms:
                observation.timestamp.timestamp_millis(),
            endpoint: observation.endpoint,
            method: observation.method,
            latency_ms: observation.latency_ms,
            success: observation.success,
            error_message: observation.error_message,
        })
        .collect();

    // 7. Optionally collect Agave Prometheus metrics.
    let metric_endpoints = env::var("AGAVE_METRICS_ENDPOINTS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();

    let agave_metrics = if metric_endpoints.is_empty() {
        Vec::new()
    } else {
        scrape_endpoints(&metric_endpoints).await?
    };

    let proto_agave_metrics = agave_metrics
        .into_iter()
        .map(|sample| ProtoAgaveMetricSample {
            timestamp_unix_ms:
                sample.observed_at.timestamp_millis(),
            endpoint: sample.endpoint,
            metric_name: sample.metric_name,
            labels: sample.labels,
            value: sample.value,
        })
        .collect();

    // 8. Build the final Protobuf batch.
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

            current_vote_accounts: u32::try_from(
                vote_accounts.current.len(),
            )
            .context("Too many current vote accounts")?,

            delinquent_vote_accounts: u32::try_from(
                vote_accounts.delinquent.len(),
            )
            .context("Too many delinquent vote accounts")?,
        }),

        validators: proto_validators,
        rpc_observations: proto_rpc_observations,
        agave_metrics: proto_agave_metrics,
    })
}