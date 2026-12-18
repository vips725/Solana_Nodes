use serde::Serialize;

use crate::collectors::cluster::BlockProduction;
use crate::collectors::validators::VoteAccounts;

#[derive(Debug, Clone, Serialize)]
pub struct ValidatorObservation {
    pub identity: String,
    pub vote_account: String,

    pub activated_stake: u64,
    pub commission: u8,

    pub last_vote: u64,
    pub root_slot: u64,

    pub assigned_slots: u64,
    pub produced_blocks: u64,
    pub missing_slots: u64,

    pub production_rate: Option<f64>,
}

pub fn analyse_validators(
    accounts: &VoteAccounts,
    production: &BlockProduction,
) -> Vec<ValidatorObservation> {
    let mut results = Vec::new();

    let production_map = &production.value.by_identity;

    let all_accounts = accounts.current.iter().chain(accounts.delinquent.iter());

    for validator in all_accounts {
        let stats = production_map.get(&validator.node_pubkey);

        let (assigned, produced) = match stats {
            Some(values) => (values[0], values[1]),
            None => (0, 0),
        };

        let missing = assigned.saturating_sub(produced);

        let rate = if assigned > 0 {
            Some(produced as f64 / assigned as f64 * 100.0)
        } else {
            None
        };

        let observation = ValidatorObservation {
            identity: validator.node_pubkey.clone(),
            vote_account: validator.vote_pubkey.clone(),

            activated_stake: validator.activated_stake,
            commission: validator.commission,

            last_vote: validator.last_vote,
            root_slot: validator.root_slot,

            assigned_slots: assigned,
            produced_blocks: produced,
            missing_slots: missing,

            production_rate: rate,
        };

        results.push(observation);
    }

    results
}
