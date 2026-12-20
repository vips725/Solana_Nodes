use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::intelligence::anomaly::AnomalyEvent;

/// Correlates the same validator warning reported by independent agents.
/// This is corroboration, not proof: agents may share an RPC provider.
#[derive(Debug, Default)]
pub struct CrossAgentCorrelator {
    reports: HashMap<(String, String), HashMap<String, Instant>>,
    last_emitted: HashMap<(String, String), Instant>,
}

impl CrossAgentCorrelator {
    pub fn observe(
        &mut self,
        agent_id: &str,
        anomalies: &[AnomalyEvent],
    ) -> Vec<AnomalyEvent> {
        let now = Instant::now();
        let window = Duration::from_secs(120);
        let mut correlated = Vec::new();

        for anomaly in anomalies.iter().filter(|item| item.source == "validator") {
            let key = (anomaly.entity.clone(), anomaly.code.clone());
            let reports = self.reports.entry(key.clone()).or_default();

            reports.retain(|_, seen_at| now.duration_since(*seen_at) <= window);
            reports.insert(agent_id.to_string(), now);

            if reports.len() >= 2 {
                let should_emit = self.last_emitted
                    .get(&key)
                    .map(|last| now.duration_since(*last) >= window)
                    .unwrap_or(true);

                if should_emit {
                    self.last_emitted.insert(key.clone(), now);
                    correlated.push(AnomalyEvent {
                        source: "cross_agent".to_string(),
                        code: "MULTI_AGENT_CORROBORATION".to_string(),
                        severity: anomaly.severity.clone(),
                        entity: anomaly.entity.clone(),
                        message: format!(
                            "{} independent monitoring agents reported {} within 120 seconds",
                            reports.len(),
                            anomaly.code
                        ),
                        value: anomaly.value,
                    });
                }
            }
        }

        self.reports.retain(|_, agents| {
            agents.retain(|_, seen_at| now.duration_since(*seen_at) <= window);
            !agents.is_empty()
        });
        correlated
    }
}
