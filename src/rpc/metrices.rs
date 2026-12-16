
use chrono::{DateTime, Utc};

#[derive(Debug, Clone)]
pub struct RpcObservation {
    pub timestamp: DateTime<Utc>,
    pub endpoint: String,
    pub method: String,
    pub latency_ms: f64,
    pub success: bool,
    pub error_message: Option<String>,
}
