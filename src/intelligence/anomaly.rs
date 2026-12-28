use std::collections::HashMap;

use crate::intelligence::validator::ValidatorObservation;
use crate::rpc::metrics::RpcObservation;

#[derive(Debug, Clone)]
pub struct AnomalyEvent {
    pub source: String,
    pub code: String,
    pub severity: String,
    pub entity: String,
    pub message: String,
    pub value: Option<f64>,
}

pub fn detect_validator_anomalies(
    current_slot: u64,
    validators: &[ValidatorObservation],
) -> Vec<AnomalyEvent> {
    let mut anomalies = Vec::new();

    for validator in validators {
        let vote_lag = current_slot.saturating_sub(validator.last_vote);

        let root_lag = current_slot.saturating_sub(validator.root_slot);

        // A low production rate is meaningful only with enough samples.
        if validator.assigned_slots >= 20 {
            let rate = validator.production_rate.unwrap_or_else(|| {
                validator.produced_blocks as f64 / validator.assigned_slots as f64 * 100.0
            });

            if rate < 90.0 {
                let severity = if rate < 70.0 { "critical" } else { "warning" };

                anomalies.push(AnomalyEvent {
                    source: "validator".to_string(),
                    code: "LOW_BLOCK_PRODUCTION".to_string(),
                    severity: severity.to_string(),
                    entity: validator.identity.clone(),
                    message: format!("Validator production rate is {:.2}%", rate),
                    value: Some(rate),
                });
            }
        }

        if vote_lag > 128 {
            let severity = if vote_lag > 512 {
                "critical"
            } else {
                "warning"
            };

            anomalies.push(AnomalyEvent {
                source: "validator".to_string(),
                code: "HIGH_VOTE_LAG".to_string(),
                severity: severity.to_string(),
                entity: validator.identity.clone(),
                message: format!("Validator latest vote is {} slots behind", vote_lag),
                value: Some(vote_lag as f64),
            });
        }

        if root_lag > 256 {
            let severity = if root_lag > 1024 {
                "critical"
            } else {
                "warning"
            };

            anomalies.push(AnomalyEvent {
                source: "validator".to_string(),
                code: "HIGH_ROOT_LAG".to_string(),
                severity: severity.to_string(),
                entity: validator.identity.clone(),
                message: format!("Validator root is {} slots behind", root_lag),
                value: Some(root_lag as f64),
            });
        }
    }

    anomalies
}

// Running statistics for one agent, RPC endpoint and method.
#[derive(Debug, Default)]
struct RunningStats {
    samples: u64,
    mean: f64,
    squared_deviation_sum: f64,
}

impl RunningStats {
    fn is_latency_spike(&self, latency_ms: f64) -> bool {
        // Don't judge an endpoint until the baseline has enough samples.
        if self.samples < 20 {
            return false;
        }

        let variance = self.squared_deviation_sum / (self.samples - 1) as f64;

        let standard_deviation = variance.sqrt();

        latency_ms > self.mean + 3.0 * standard_deviation
            && latency_ms > self.mean * 2.0
            && latency_ms > 250.0
    }

    fn update(&mut self, value: f64) {
        self.samples += 1;

        let difference = value - self.mean;
        self.mean += difference / self.samples as f64;

        let difference_after_update = value - self.mean;

        self.squared_deviation_sum += difference * difference_after_update;
    }
}

#[derive(Debug, Default)]
pub struct RpcLatencyDetector {
    baselines: HashMap<(String, String, String), RunningStats>,
}

impl RpcLatencyDetector {
    pub fn inspect_batch(
        &mut self,
        agent_id: &str,
        observations: &[RpcObservation],
    ) -> Vec<AnomalyEvent> {
        let mut anomalies = Vec::new();

        for observation in observations {
            let entity = format!("{} / {}", observation.endpoint, observation.method);

            if !observation.success {
                anomalies.push(AnomalyEvent {
                    source: "rpc".to_string(),
                    code: "RPC_REQUEST_FAILED".to_string(),
                    severity: "warning".to_string(),
                    entity: entity.clone(),
                    message: observation
                        .error_message
                        .clone()
                        .unwrap_or_else(|| "RPC request failed".to_string()),
                    value: Some(observation.latency_ms),
                });

                // Failed requests should not distort the latency baseline.
                continue;
            }

            let key = (
                agent_id.to_string(),
                observation.endpoint.clone(),
                observation.method.clone(),
            );

            let baseline = self.baselines.entry(key).or_default();

            if observation.latency_ms >= 2_000.0 {
                anomalies.push(AnomalyEvent {
                    source: "rpc".to_string(),
                    code: "RPC_HIGH_LATENCY".to_string(),
                    severity: "critical".to_string(),
                    entity: entity.clone(),
                    message: format!("RPC request took {:.2} ms", observation.latency_ms),
                    value: Some(observation.latency_ms),
                });
            } else if baseline.is_latency_spike(observation.latency_ms) {
                anomalies.push(AnomalyEvent {
                    source: "rpc".to_string(),
                    code: "RPC_LATENCY_SPIKE".to_string(),
                    severity: "warning".to_string(),
                    entity: entity.clone(),
                    message: format!(
                        "Latency {:.2} ms is unusually high compared with \
                         the historical baseline of {:.2} ms",
                        observation.latency_ms, baseline.mean
                    ),
                    value: Some(observation.latency_ms),
                });
            }

            // Update only after checking against the previous baseline.
            baseline.update(observation.latency_ms);
        }

        anomalies
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn obs(assigned: u64, produced: u64, vote: u64, root: u64) -> ValidatorObservation {
        ValidatorObservation { identity: "V".into(), vote_account: "Vote".into(), activated_stake: 1, commission: 0,
            last_vote: vote, root_slot: root, assigned_slots: assigned, produced_blocks: produced,
            missing_slots: assigned - produced, production_rate: None }
    }
    #[test] fn healthy_no_anomaly() { assert!(detect_validator_anomalies(1000, &[obs(100,100,1000,1000)]).is_empty()); }
    #[test] fn low_production_critical() { let a = detect_validator_anomalies(1000, &[obs(100,50,1000,1000)]); assert_eq!(a[0].code, "LOW_BLOCK_PRODUCTION"); assert_eq!(a[0].severity, "critical"); }
    #[test] fn vote_lag_detected() { let a = detect_validator_anomalies(1000, &[obs(100,100,100,1000)]); assert!(a.iter().any(|x| x.code=="HIGH_VOTE_LAG")); }
}
