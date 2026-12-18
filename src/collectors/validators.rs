use anyhow::Result;
use serde::Deserialize;
use serde_json::json;

use crate::rpc::pool::RpcPool;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoteAccount {
    pub vote_pubkey: String,
    pub node_pubkey: String,
    pub activated_stake: u64,
    pub commission: u8,
    pub epoch_vote_account: bool,
    pub last_vote: u64,
    pub root_slot: u64,
}

#[derive(Debug, Deserialize)]
pub struct VoteAccounts {
    pub current: Vec<VoteAccount>,
    pub delinquent: Vec<VoteAccount>,
}

pub async fn get_vote_accounts(rpc: &RpcPool) -> Result<VoteAccounts> {
    rpc.call("getVoteAccounts", json!([])).await
}
