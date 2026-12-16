
use std::collections::{HashMap, HashSet};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::Result;

use crate::collectors;
use crate::rpc::client::{RpcClient, RpcMetricsSnapshot};

// ====================================
// VALIDATOR PRODUCTION OBSERVATION
// ====================================

#[derive(Debug)]
pub struct ValidatorObservation {
    pub identity: String,
    pub assigned_slots: u64,
    pub produced_blocks: u64,
    pub missing_opportunities: u64,
    pub production_rate: f64,
}

// ====================================
// COMPLETE TELEMETRY SNAPSHOT
// ====================================

#[derive(Debug)]
pub struct TelemetrySnapshot {
    pub timestamp: u64,

    pub current_slot: u64,
    pub epoch: u64,
    pub epoch_progress: f64,

    pub current_validators: usize,
    pub delinquent_validators: usize,

    pub production_validator_count: usize,

    pub monitored_slots: u64,
    pub produced_blocks: u64,
    pub missing_opportunities: u64,

    pub validator_observations: Vec<ValidatorObservation>,

    pub rpc_metrics: RpcMetricsSnapshot,
}

// ====================================
// COLLECT AND ANALYSE TELEMETRY
// ====================================

pub async fn collect_snapshot(
    rpc: &RpcClient,
) -> Result<TelemetrySnapshot> {

    // 1. Cluster information
    let current_slot =
        collectors::cluster::get_current_slot(rpc).await?;

    let epoch =
        collectors::cluster::get_epoch_info(rpc).await?;

    // 2. Validator information
    let accounts =
        collectors::validators::get_vote_accounts(rpc).await?;

    // 3. Aggregate block production information
    let production =
        collectors::cluster::get_block_production(rpc).await?;

    // 4. Leader schedule
    let schedule =
        collectors::cluster::get_leader_schedule(rpc).await?;

    let epoch_start_slot =
        epoch.absolute_slot.saturating_sub(epoch.slot_index);

    // Inspect the latest 20 completed slots in this epoch.
    let end_slot = epoch.absolute_slot.saturating_sub(1);

    let start_slot = epoch_start_slot.max(
        end_slot.saturating_sub(19)
    );

    let mut validator_observations = Vec::new();

    let mut monitored_slots = 0;
    let mut produced_blocks = 0;
    let mut missing_opportunities = 0;

    if start_slot <= end_slot {
        if let Some(schedule) = schedule {

            // Get slots with finalized blocks.
            let confirmed_blocks =
                collectors::cluster::get_confirmed_blocks(
                    rpc,
                    start_slot,
                    end_slot,
                )
                .await?;

            let produced_slots: HashSet<u64> =
                confirmed_blocks.into_iter().collect();

            // Map absolute slot to validator identity.
            let mut leader_by_slot =
                HashMap::<u64, String>::new();

            for (identity, offsets) in schedule {
                for offset in offsets {
                    let absolute_slot =
                        epoch_start_slot + offset;

                    if absolute_slot >= start_slot
                        && absolute_slot <= end_slot
                    {
                        leader_by_slot.insert(
                            absolute_slot,
                            identity.clone(),
                        );
                    }
                }
            }

            // Map validator identity to (assigned, produced).
            let mut stats =
                HashMap::<String, (u64, u64)>::new();

            for slot in start_slot..=end_slot {
                if let Some(identity) = leader_by_slot.get(&slot) {
                    let entry = stats
                        .entry(identity.clone())
                        .or_insert((0, 0));

                    entry.0 += 1;

                    if produced_slots.contains(&slot) {
                        entry.1 += 1;
                    }
                }
            }

            // Calculate each validator's production statistics.
            for (identity, (assigned, produced)) in stats {
                let missing =
                    assigned.saturating_sub(produced);

                let rate = if assigned > 0 {
                    produced as f64 / assigned as f64 * 100.0
                } else {
                    0.0
                };

                monitored_slots += assigned;
                produced_blocks += produced;
                missing_opportunities += missing;

                validator_observations.push(
                    ValidatorObservation {
                        identity,
                        assigned_slots: assigned,
                        produced_blocks: produced,
                        missing_opportunities: missing,
                        production_rate: rate,
                    }
                );
            }

            validator_observations.sort_by(
                |a, b| b.missing_opportunities
                    .cmp(&a.missing_opportunities)
            );
        }
    }

    let epoch_progress = if epoch.slots_in_epoch > 0 {
        epoch.slot_index as f64
            / epoch.slots_in_epoch as f64
            * 100.0
    } else {
        0.0
    };

    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    // Capture RPC metrics after all collection requests.
    let rpc_metrics = rpc.metrics_snapshot();

    Ok(TelemetrySnapshot {
        timestamp,

        current_slot,
        epoch: epoch.epoch,
        epoch_progress,

        current_validators: accounts.current.len(),
        delinquent_validators: accounts.delinquent.len(),

        production_validator_count:
            production.value.by_identity.len(),

        monitored_slots,
        produced_blocks,
        missing_opportunities,

        validator_observations,

        rpc_metrics,
    })
}
