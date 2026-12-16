
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

pub struct RpcClient {
    client: Client,
    url: String,
    next_id: AtomicU64,
    metrics: RpcMetrics,
}

struct RpcMetrics {
    total_requests: AtomicU64,
    successful_requests: AtomicU64,
    failed_requests: AtomicU64,
    total_latency_micros: AtomicU64,
    last_latency_micros: AtomicU64,
}

#[derive(Debug, Clone, Copy)]
pub struct RpcMetricsSnapshot {
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub average_latency_ms: f64,
    pub last_latency_ms: f64,
}

#[derive(Deserialize)]
struct RpcResponse<T> {
    result: Option<T>,
    error: Option<RpcError>,
}

#[derive(Deserialize)]
struct RpcError {
    code: i64,
    message: String,
}

impl RpcClient {
    pub fn new(url: String) -> Self {
        Self {
            client: Client::new(),
            url,
            next_id: AtomicU64::new(1),
            metrics: RpcMetrics {
                total_requests: AtomicU64::new(0),
                successful_requests: AtomicU64::new(0),
                failed_requests: AtomicU64::new(0),
                total_latency_micros: AtomicU64::new(0),
                last_latency_micros: AtomicU64::new(0),
            },
        }
    }

    pub async fn call<T>(
        &self,
        method: &str,
        params: Value,
    ) -> Result<T>
    where
        T: DeserializeOwned,
    {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);

        let request_body = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });

        let started = Instant::now();

        // Timeout applies to the complete request and response parsing.
        let result = tokio::time::timeout(
            Duration::from_secs(10),
            async {
                let response = self
                    .client
                    .post(&self.url)
                    .json(&request_body)
                    .send()
                    .await
                    .context("Failed to send RPC request")?;

                let response = response
                    .error_for_status()
                    .context("RPC server returned an HTTP error")?;

                let data: RpcResponse<T> = response
                    .json()
                    .await
                    .context("Failed to parse RPC response")?;

                if let Some(error) = data.error {
                    return Err(anyhow!(
                        "RPC error {}: {}",
                        error.code,
                        error.message
                    ));
                }

                data.result.ok_or_else(|| {
                    anyhow!("RPC response did not contain a result")
                })
            },
        )
        .await;

        let latency = started.elapsed().as_micros().min(u64::MAX as u128)
            as u64;

        self.metrics.total_requests.fetch_add(1, Ordering::Relaxed);

        self.metrics
            .total_latency_micros
            .fetch_add(latency, Ordering::Relaxed);

        self.metrics
            .last_latency_micros
            .store(latency, Ordering::Relaxed);

        match result {
            Ok(Ok(value)) => {
                self.metrics
                    .successful_requests
                    .fetch_add(1, Ordering::Relaxed);

                Ok(value)
            }

            Ok(Err(error)) => {
                self.metrics
                    .failed_requests
                    .fetch_add(1, Ordering::Relaxed);

                Err(error)
            }

            Err(_) => {
                self.metrics
                    .failed_requests
                    .fetch_add(1, Ordering::Relaxed);

                Err(anyhow!("RPC request timed out after 10 seconds"))
            }
        }
    }

    pub fn metrics_snapshot(&self) -> RpcMetricsSnapshot {
        let total = self.metrics.total_requests.load(Ordering::Relaxed);

        let successful = self.metrics
            .successful_requests
            .load(Ordering::Relaxed);

        let failed = self.metrics
            .failed_requests
            .load(Ordering::Relaxed);

        let total_latency = self.metrics
            .total_latency_micros
            .load(Ordering::Relaxed);

        let last_latency = self.metrics
            .last_latency_micros
            .load(Ordering::Relaxed);

        let average_latency_ms = if total > 0 {
            total_latency as f64 / total as f64 / 1000.0
        } else {
            0.0
        };

        RpcMetricsSnapshot {
            total_requests: total,
            successful_requests: successful,
            failed_requests: failed,
            average_latency_ms,
            last_latency_ms: last_latency as f64 / 1000.0,
        }
    }
}
