//! Explainable reliability: the differentiator.
//!
//! validators.app / Helius show numbers. We answer three questions a staker
//! actually asks: *why* is this score what it is, *how much stake* is exposed
//! to that weakness, and *can I verify* this score later (attestation-ready
//! snapshot hash, Anchor program will anchor the same canonical payload).

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::intelligence::reliability::ReliabilityAssessment;
use crate::intelligence::validator::ValidatorObservation;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ScoreExplanation {
    pub identity: String,
    pub score: f64,
    pub grade: &'static str,
    pub verdict: String,
    /// Plain-language reasons, weakest first. Empty = healthy.
    pub reasons: Vec<String>,
    pub weakest_component: &'static str,
    /// Lamports of activated stake exposed to the reliability gap.
    pub stake_at_risk_lamports: u64,
    /// SHA-256 of the canonical snapshot payload (attestation-ready).
    pub snapshot_hash: String,
    pub snapshot_payload: String,
}

pub fn grade(score: f64) -> &'static str {
    match score {
        s if s >= 95.0 => "A",
        s if s >= 85.0 => "B",
        s if s >= 70.0 => "C",
        s if s >= 50.0 => "D",
        _ => "F",
    }
}

pub fn explain(
    assessment: &ReliabilityAssessment,
    observation: &ValidatorObservation,
    current_slot: u64,
) -> ScoreExplanation {
    let mut reasons: Vec<(f64, String)> = Vec::new();

    if let Some(production) = assessment.production_score {
        if production < 95.0 {
            reasons.push((
                production,
                format!(
                    "Missed {} of {} assigned leader slots ({:.1}% produced)",
                    observation.missing_slots, observation.assigned_slots, production
                ),
            ));
        }
    } else {
        reasons.push((
            50.0,
            format!(
                "Only {} assigned slots so far - production not judged yet",
                observation.assigned_slots
            ),
        ));
    }
    if assessment.vote_freshness_score < 100.0 {
        reasons.push((
            assessment.vote_freshness_score,
            format!("Vote is {} slots behind the cluster", assessment.vote_lag_slots),
        ));
    }
    if assessment.root_freshness_score < 100.0 {
        reasons.push((
            assessment.root_freshness_score,
            format!("Root slot is {} slots behind", assessment.root_lag_slots),
        ));
    }
    reasons.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));

    let components: [(&'static str, f64); 3] = [
        ("production", assessment.production_score.unwrap_or(100.0)),
        ("vote_freshness", assessment.vote_freshness_score),
        ("root_freshness", assessment.root_freshness_score),
    ];
    let weakest = components
        .iter()
        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        .map(|c| c.0)
        .unwrap_or("production");

    let gap = (100.0 - assessment.score).clamp(0.0, 100.0) / 100.0;
    let stake_at_risk = (observation.activated_stake as f64 * gap) as u64;

    let verdict = match grade(assessment.score) {
        "A" => "Healthy - producing, voting and rooting with the cluster".to_string(),
        "B" => "Mostly healthy - small reliability gap, watch it".to_string(),
        "C" => "Degraded - stakers should ask why before delegating more".to_string(),
        "D" => "Unreliable - meaningful stake is exposed to missed rewards".to_string(),
        _ => "Critical - likely delinquent or badly behind the cluster".to_string(),
    };

    // Canonical payload: exactly what the Anchor attestation will anchor.
    let payload = format!(
        "v1|{}|{}|{:.2}|{}|{}|{}|{}",
        observation.identity,
        observation.vote_account,
        assessment.score,
        current_slot,
        observation.activated_stake,
        observation.commission,
        stake_at_risk
    );
    let hash = format!("{:x}", Sha256::digest(payload.as_bytes()));

    ScoreExplanation {
        identity: observation.identity.clone(),
        score: assessment.score,
        grade: grade(assessment.score),
        verdict,
        reasons: reasons.into_iter().map(|(_, r)| r).collect(),
        weakest_component: weakest,
        stake_at_risk_lamports: stake_at_risk,
        snapshot_hash: hash,
        snapshot_payload: payload,
    }
}

/// Anyone can re-verify a published snapshot without trusting our server.
pub fn verify_snapshot(payload: &str, expected_hash: &str) -> bool {
    format!("{:x}", Sha256::digest(payload.as_bytes())) == expected_hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intelligence::reliability::assess_validators;

    fn obs(assigned: u64, produced: u64, last_vote: u64, root: u64) -> ValidatorObservation {
        ValidatorObservation {
            identity: "Val111".into(),
            vote_account: "Vote111".into(),
            activated_stake: 1_000_000_000_000,
            commission: 5,
            last_vote,
            root_slot: root,
            assigned_slots: assigned,
            produced_blocks: produced,
            missing_slots: assigned - produced,
            production_rate: None,
        }
    }

    #[test]
    fn healthy_validator_grade_a_no_risk() {
        let o = obs(100, 100, 1000, 1000);
        let a = assess_validators(1000, std::slice::from_ref(&o));
        let e = explain(&a[0], &o, 1000);
        assert_eq!(e.grade, "A");
        assert_eq!(e.stake_at_risk_lamports, 0);
        assert!(e.reasons.is_empty());
    }

    #[test]
    fn weak_validator_explains_why_and_stake_at_risk() {
        let o = obs(100, 60, 500, 400);
        let a = assess_validators(1000, std::slice::from_ref(&o));
        let e = explain(&a[0], &o, 1000);
        assert!(e.score < 70.0);
        assert!(!e.reasons.is_empty());
        assert!(e.stake_at_risk_lamports > 0);
    }

    #[test]
    fn snapshot_hash_verifies_and_tamper_fails() {
        let o = obs(100, 90, 990, 980);
        let a = assess_validators(1000, std::slice::from_ref(&o));
        let e = explain(&a[0], &o, 1000);
        assert!(verify_snapshot(&e.snapshot_payload, &e.snapshot_hash));
        assert!(!verify_snapshot(&format!("{}x", e.snapshot_payload), &e.snapshot_hash));
    }
}
