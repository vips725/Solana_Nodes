use anyhow::{Context, Result, anyhow};
use chrono::Utc;
use reqwest::Client;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

use std::time::{Duration, Instant};

use super::metrics::RpcObservation;

pub struct RpcClient {
    client: Client,
    url: String,
    next_id: AtomicU64,
    observations: Arc<Mutex<Vec<RpcObservation>>>,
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
    pub fn new(url: String, observations: Arc<Mutex<Vec<RpcObservation>>>) -> Result<Self> {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .context("Failed to build HTTP client")?;

        Ok(Self {
            client,
            url,
            next_id: AtomicU64::new(1),
            observations,
        })
    }

    pub async fn call<T>(&self, method: &str, params: Value) -> Result<T>
    where
        T: DeserializeOwned,
    {
        let started = Instant::now();

        let result = self.call_inner(method, params).await;

        let latency_ms = started.elapsed().as_secs_f64() * 1000.0;

        let observation = RpcObservation {
            timestamp: Utc::now(),
            endpoint: self.url.clone(),
            method: method.to_string(),
            latency_ms,
            success: result.is_ok(),
            error_message: result.as_ref().err().map(|error| format!("{:#}", error)),
        };

        if let Ok(mut records) = self.observations.lock() {
            records.push(observation);
        }

        result
    }

    async fn call_inner<T>(&self, method: &str, params: Value) -> Result<T>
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
            .context("RPC HTTP request failed")?;

        let response = response
            .error_for_status()
            .context("RPC server returned HTTP error")?;

        let data: RpcResponse<T> = response
            .json()
            .await
            .context("Failed to deserialize RPC response")?;

        if let Some(error) = data.error {
            return Err(anyhow!("RPC error {}: {}", error.code, error.message));
        }

        data.result
            .ok_or_else(|| anyhow!("RPC response did not contain a result"))
    }
}
