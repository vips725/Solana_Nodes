
use std::collections::HashMap;

use anyhow::{anyhow, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::rpc::client::RpcClient;

// ====================================
// EPOCH INFORMATION
// ====================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpochInfo {
    pub epoch: u64,
    pub slot_index: u64,
    pub slots_in_epoch: u64,
    pub absolute_slot: u64,
    pub block_height: u64,
}

pub async fn get_current_slot(rpc: &RpcClient) -> Result<u64> {
    let slot: u64 = rpc.call("getSlot", json!([])).await?;
    Ok(slot)
}

pub async fn get_epoch_info(rpc: &RpcClient) -> Result<EpochInfo> {
    let info: EpochInfo = rpc.call("getEpochInfo", json!([])).await?;
    Ok(info)
}

// ====================================
// BLOCK PRODUCTION INFORMATION
// ====================================

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlockProduction {
    pub context: ProductionContext,
    pub value: ProductionValue,
}

#[derive(Debug, Deserialize)]
pub struct ProductionContext {
    pub slot: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductionValue {
    pub by_identity: HashMap<String, [u64; 2]>,
    pub range: ProductionRange,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProductionRange {
    pub first_slot: u64,
    pub last_slot: u64,
}

pub async fn get_block_production(
    rpc: &RpcClient,
) -> Result<BlockProduction> {
    let production: BlockProduction = rpc
        .call(
            "getBlockProduction",
            json!([{"commitment": "finalized"}]),
        )
        .await?;

    Ok(production)
}

// ====================================
// LEADER SCHEDULE
// ====================================

pub async fn get_leader_schedule(
    rpc: &RpcClient,
) -> Result<Option<HashMap<String, Vec<u64>>>> {
    let response: Value = rpc
        .call(
            "getLeaderSchedule",
            json!([null, {"commitment": "finalized"}]),
        )
        .await?;

    if response.is_null() {
        return Ok(None);
    }

    let schedule: HashMap<String, Vec<u64>> =
        serde_json::from_value(response)
            .map_err(|e| anyhow!("Invalid leader schedule: {}", e))?;

    Ok(Some(schedule))
}

// ====================================
// ACTUAL PRODUCED BLOCKS
// ====================================

pub async fn get_confirmed_blocks(
    rpc: &RpcClient,
    start_slot: u64,
    end_slot: u64,
) -> Result<Vec<u64>> {
    let blocks: Vec<u64> = rpc
        .call(
            "getBlocks",
            json!([
                start_slot,
                end_slot,
                {"commitment": "finalized"}
            ]),
        )
        .await?;

    Ok(blocks)
}
