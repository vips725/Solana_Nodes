
use serde::Serialize;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::rpc::client::RpcMetrics;

#[derive(Debug, Serialize)]
pub struct TelemetrySnapshot {
    pub timestamp_ms: u128,

    // Cluster information
    pub current_slot: u64,
    pub current_epoch: u64,
    pub slot_index: u64,

    // Validator information
    pub current_vote_accounts: usize,
    pub delinquent_vote_accounts: usize,

    // RPC health
    pub rpc_total_requests: u64,
    pub rpc_successful_requests: u64,
    pub rpc_failed_requests: u64,
    pub rpc_timeout_requests: u64,

    // RPC latency
    pub rpc_average_latency_ms: f64,
    pub rpc_max_latency_ms: f64,
}

impl TelemetrySnapshot {
    pub fn new(
        current_slot: u64,
        current_epoch: u64,
        slot_index: u64,
        current_vote_accounts: usize,
        delinquent_vote_accounts: usize,
        metrics: RpcMetrics,
    ) -> Self {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("System clock is before Unix epoch")
            .as_millis();

        Self {
            timestamp_ms,

            current_slot,
            current_epoch,
            slot_index,

            current_vote_accounts,
            delinquent_vote_accounts,

            rpc_total_requests: metrics.total_requests,
            rpc_successful_requests: metrics.successful_requests,
            rpc_failed_requests: metrics.failed_requests,
            rpc_timeout_requests: metrics.timeout_requests,

            rpc_average_latency_ms: metrics.average_latency_ms,
            rpc_max_latency_ms: metrics.max_latency_ms,
        }
    }
}
