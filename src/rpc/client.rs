
use anyhow::{anyhow, Context, Result};
use reqwest::Client;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

pub struct RpcClient {
    client: Client,
    url: String,
    next_id: AtomicU64,

    // RPC health metrics
    total_requests: AtomicU64,
    successful_requests: AtomicU64,
    failed_requests: AtomicU64,
    timeout_requests: AtomicU64,

    // Latency metrics, stored in nanoseconds
    total_latency_ns: AtomicU64,
    max_latency_ns: AtomicU64,
}

#[derive(Debug, Clone)]
pub struct RpcMetrics {
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub timeout_requests: u64,
    pub average_latency_ms: f64,
    pub max_latency_ms: f64,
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
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("Failed to create HTTP client");

        Self {
            client,
            url,
            next_id: AtomicU64::new(1),

            total_requests: AtomicU64::new(0),
            successful_requests: AtomicU64::new(0),
            failed_requests: AtomicU64::new(0),
            timeout_requests: AtomicU64::new(0),

            total_latency_ns: AtomicU64::new(0),
            max_latency_ns: AtomicU64::new(0),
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
        self.total_requests.fetch_add(1, Ordering::Relaxed);

        let started = Instant::now();

        let result = self.call_inner(method, params).await;

        let elapsed_ns = started.elapsed().as_nanos() as u64;

        self.total_latency_ns
            .fetch_add(elapsed_ns, Ordering::Relaxed);

        self.update_max_latency(elapsed_ns);

        match &result {
            Ok(_) => {
                self.successful_requests
                    .fetch_add(1, Ordering::Relaxed);
            }

            Err(error) => {
                self.failed_requests
                    .fetch_add(1, Ordering::Relaxed);

                let is_timeout = error.chain().any(|cause| {
                    cause
                        .downcast_ref::<reqwest::Error>()
                        .is_some_and(|e| e.is_timeout())
                });

                if is_timeout {
                    self.timeout_requests
                        .fetch_add(1, Ordering::Relaxed);
                }
            }
        }

        result
    }

    async fn call_inner<T>(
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
    }

    fn update_max_latency(&self, latency_ns: u64) {
        let mut current = self.max_latency_ns.load(Ordering::Relaxed);

        while latency_ns > current {
            match self.max_latency_ns.compare_exchange_weak(
                current,
                latency_ns,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => current = actual,
            }
        }
    }

    pub fn get_metrics(&self) -> RpcMetrics {
        let total = self.total_requests.load(Ordering::Relaxed);
        let total_latency =
            self.total_latency_ns.load(Ordering::Relaxed);

        let average_latency_ms = if total > 0 {
            total_latency as f64 / total as f64 / 1_000_000.0
        } else {
            0.0
        };

        RpcMetrics {
            total_requests: total,
            successful_requests: self
                .successful_requests
                .load(Ordering::Relaxed),
            failed_requests: self
                .failed_requests
                .load(Ordering::Relaxed),
            timeout_requests: self
                .timeout_requests
                .load(Ordering::Relaxed),
            average_latency_ms,
            max_latency_ms: self.max_latency_ns
                .load(Ordering::Relaxed) as f64
                / 1_000_000.0,
        }
    }
}
