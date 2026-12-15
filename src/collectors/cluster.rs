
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
