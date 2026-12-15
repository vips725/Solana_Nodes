
use anyhow::Result;
use serde::Deserialize;
use serde_json::json;

use crate::rpc::client::RpcClient;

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

use std::collections::HashMap;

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
