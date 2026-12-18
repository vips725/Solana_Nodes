use std::collections::HashMap;

use anyhow::{Result, anyhow};
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use crate::rpc::pool::RpcPool;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EpochInfo {
    pub epoch: u64,
    pub slot_index: u64,
    pub slots_in_epoch: u64,
    pub absolute_slot: u64,
    pub block_height: u64,
}

pub async fn get_current_slot(rpc: &RpcPool) -> Result<u64> {
    rpc.call("getSlot", json!([])).await
}

pub async fn get_epoch_info(rpc: &RpcPool) -> Result<EpochInfo> {
    rpc.call("getEpochInfo", json!([])).await
}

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

pub async fn get_block_production(rpc: &RpcPool) -> Result<BlockProduction> {
    rpc.call("getBlockProduction", json!([{"commitment": "finalized"}]))
        .await
}

pub async fn get_leader_schedule(rpc: &RpcPool) -> Result<Option<HashMap<String, Vec<u64>>>> {
    let response: Value = rpc
        .call(
            "getLeaderSchedule",
            json!([null, {"commitment": "finalized"}]),
        )
        .await?;

    if response.is_null() {
        return Ok(None);
    }

    let schedule = serde_json::from_value(response)
        .map_err(|error| anyhow!("Invalid leader schedule: {}", error))?;

    Ok(Some(schedule))
}

pub async fn get_confirmed_blocks(
    rpc: &RpcPool,
    start_slot: u64,
    end_slot: u64,
) -> Result<Vec<u64>> {
    rpc.call(
        "getBlocks",
        json!([
            start_slot,
            end_slot,
            {"commitment": "finalized"}
        ]),
    )
    .await
}
