use anyhow::{Result, anyhow};
use serde::de::DeserializeOwned;
use serde_json::Value;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use std::time::Duration;

use super::client::RpcClient;
use super::metrics::RpcObservation;

pub struct RpcPool {
    clients: Vec<RpcClient>,
    next_endpoint: AtomicUsize,
    observations: Arc<Mutex<Vec<RpcObservation>>>,
    max_attempts: usize,
}

impl RpcPool {
    pub fn new(urls: Vec<String>) -> Result<Self> {
        if urls.is_empty() {
            return Err(anyhow!("At least one RPC endpoint is required"));
        }

        let observations = Arc::new(Mutex::new(Vec::new()));

        let mut clients = Vec::new();

        for url in urls {
            clients.push(RpcClient::new(url, observations.clone())?);
        }

        Ok(Self {
            max_attempts: 3,
            clients,
            next_endpoint: AtomicUsize::new(0),
            observations,
        })
    }

    pub async fn call<T>(&self, method: &str, params: Value) -> Result<T>
    where
        T: DeserializeOwned,
    {
        let mut last_error = None;

        for attempt in 0..self.max_attempts {
            let index = self.next_endpoint.fetch_add(1, Ordering::Relaxed) % self.clients.len();

            let client = &self.clients[index];

            match client.call(method, params.clone()).await {
                Ok(result) => return Ok(result),

                Err(error) => {
                    eprintln!("RPC endpoint {} failed: {}", index, error);

                    last_error = Some(error);

                    if attempt + 1 < self.max_attempts {
                        let delay_ms = 500_u64
                            .saturating_mul(2_u64.saturating_pow(attempt as u32))
                            .min(8000);

                        tokio::time::sleep(Duration::from_millis(delay_ms)).await;
                    }
                }
            }
        }

        Err(anyhow!(
            "All RPC attempts failed: {}",
            last_error
                .map(|error| format!("{:#}", error))
                .unwrap_or_else(|| "Unknown error".to_string())
        ))
    }

    pub fn take_observations(&self) -> Vec<RpcObservation> {
        if let Ok(mut records) = self.observations.lock() {
            std::mem::take(&mut *records)
        } else {
            Vec::new()
        }
    }

    pub fn endpoint_count(&self) -> usize {
        self.clients.len()
    }
}
