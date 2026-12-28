use crate::intelligence::validator::ValidatorObservation;

#[derive(Debug, Clone)]
pub struct ReliabilityAssessment {
    pub identity: String,

    pub score: f64,

    pub production_score: Option<f64>,
    pub vote_freshness_score: f64,
    pub root_freshness_score: f64,

    pub vote_lag_slots: u64,
    pub root_lag_slots: u64,
}

fn vote_freshness_score(lag: u64) -> f64 {
    match lag {
        0..=32 => 100.0,
        33..=64 => 85.0,
        65..=128 => 65.0,
        129..=256 => 35.0,
        _ => 0.0,
    }
}

fn root_freshness_score(lag: u64) -> f64 {
    match lag {
        0..=64 => 100.0,
        65..=128 => 85.0,
        129..=256 => 65.0,
        257..=512 => 35.0,
        _ => 0.0,
    }
}

pub fn assess_validators(
    current_slot: u64,
    validators: &[ValidatorObservation],
) -> Vec<ReliabilityAssessment> {
    validators
        .iter()
        .map(|validator| {
            // How far behind is this validator's latest vote?
            let vote_lag_slots = current_slot.saturating_sub(validator.last_vote);

            // How far behind is its root slot?
            let root_lag_slots = current_slot.saturating_sub(validator.root_slot);

            let vote_score = vote_freshness_score(vote_lag_slots);

            let root_score = root_freshness_score(root_lag_slots);

            // Avoid using a tiny sample to judge production performance.
            let production_score = if validator.assigned_slots >= 20 {
                Some(
                    validator
                        .production_rate
                        .unwrap_or_else(|| {
                            validator.produced_blocks as f64 / validator.assigned_slots as f64
                                * 100.0
                        })
                        .clamp(0.0, 100.0),
                )
            } else {
                None
            };

            // Weighted score. If production data is insufficient,
            // normalize using only the available components.
            let mut weighted_total = 0.0;
            let mut total_weight = 0.0;

            if let Some(production) = production_score {
                weighted_total += production * 0.60;
                total_weight += 0.60;
            }

            weighted_total += vote_score * 0.25;
            total_weight += 0.25;

            weighted_total += root_score * 0.15;
            total_weight += 0.15;

            let score = weighted_total / total_weight;

            ReliabilityAssessment {
                identity: validator.identity.clone(),
                score,
                production_score,
                vote_freshness_score: vote_score,
                root_freshness_score: root_score,
                vote_lag_slots,
                root_lag_slots,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn obs(assigned: u64, produced: u64, vote: u64, root: u64) -> ValidatorObservation {
        ValidatorObservation { identity: "V".into(), vote_account: "Vote".into(), activated_stake: 1, commission: 0,
            last_vote: vote, root_slot: root, assigned_slots: assigned, produced_blocks: produced,
            missing_slots: assigned - produced, production_rate: None }
    }
    #[test] fn perfect_score() { let a = assess_validators(1000, &[obs(100,100,1000,1000)]); assert_eq!(a[0].score, 100.0); }
    #[test] fn small_sample_ignores_production() { let a = assess_validators(1000, &[obs(5,0,1000,1000)]); assert!(a[0].production_score.is_none()); assert_eq!(a[0].score, 100.0); }
    #[test] fn stale_vote_penalised() { let a = assess_validators(1000, &[obs(100,100,100,100)]); assert!(a[0].score < 70.0); }
}
