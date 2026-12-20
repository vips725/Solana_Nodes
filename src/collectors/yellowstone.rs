use std::{collections::HashMap, env};

use anyhow::{Context, Result};
use futures::StreamExt;
use yellowstone_grpc_client::{ClientTlsConfig, GeyserGrpcClient};
use yellowstone_grpc_proto::prelude::{
    subscribe_update::UpdateOneof, CommitmentLevel, SubscribeRequest,
    SubscribeRequestFilterSlots, SubscribeRequestPing,
};

use crate::storage::postgres::Database;

/// Optional live slot stream from a Yellowstone Geyser gRPC provider.
/// Requires YELLOWSTONE_ENDPOINT and, if the provider requires it,
/// YELLOWSTONE_X_TOKEN. This is separate from our own agent-ingestion gRPC.
pub async fn run_yellowstone_collector() -> Result<()> {
    let endpoint = env::var("YELLOWSTONE_ENDPOINT")
        .context("YELLOWSTONE_ENDPOINT is required when APP_MODE=geyser")?;
    let token = env::var("YELLOWSTONE_X_TOKEN").ok();
    let agent_id = env::var("AGENT_ID").unwrap_or_else(|_| "geyser-collector-01".to_string());
    let database_url = env::var("DATABASE_URL").context("DATABASE_URL is missing")?;

    let database = Database::connect(&database_url).await?;

    let mut builder = GeyserGrpcClient::build_from_shared(endpoint.clone())?
        .x_token(token)?;

    if endpoint.starts_with("https://") {
        builder = builder.tls_config(ClientTlsConfig::new().with_native_roots())?;
    }

    let mut client = builder.connect().await.context("Could not connect to Yellowstone Geyser")?;

    let mut slots = HashMap::new();
    slots.insert(
        "validator-agent-slots".to_string(),
        SubscribeRequestFilterSlots {
            filter_by_commitment: Some(true),
            interslot_updates: Some(false),
        },
    );

    let request = SubscribeRequest {
        slots,
        commitment: Some(CommitmentLevel::Confirmed as i32),
        ..Default::default()
    };

    let (mut request_sink, mut stream) = client
        .subscribe_with_request(Some(request))
        .await
        .context("Could not subscribe to Yellowstone slot updates")?;

    println!("Yellowstone slot collector connected: {endpoint}");

    while let Some(message) = stream.next().await {
        let update = message.context("Yellowstone stream returned an error")?;

        match update.update_oneof {
            Some(UpdateOneof::Slot(slot_update)) => {
                database
                    .save_geyser_slot_event(
                        &agent_id,
                        slot_update.slot,
                        slot_update.parent,
                        slot_update.status,
                        slot_update.dead_error.as_deref(),
                    )
                    .await
                    .context("Could not persist Yellowstone slot update")?;

                println!(
                    "Geyser slot stored: slot={} parent={:?} status={}",
                    slot_update.slot,
                    slot_update.parent,
                    slot_update.status
                );
            }
            Some(UpdateOneof::Ping(_)) => {
                request_sink
                    .send(SubscribeRequest {
                        ping: Some(SubscribeRequestPing { id: 1 }),
                        ..Default::default()
                    })
                    .await
                    .context("Could not answer Yellowstone ping")?;
            }
            Some(_) | None => {}
        }
    }

    anyhow::bail!("Yellowstone stream ended; restart the collector to reconnect")
}
