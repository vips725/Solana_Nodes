//! Anchor Attestation Registry — Validator Reliability Engine.
//!
//! Simple words: our Rust engine scores a validator and makes a snapshot
//! payload like `v1|identity|vote|score|slot|stake|commission|at_risk` plus
//! its SHA-256 hash. This program anchors that hash on-chain in a PDA, one
//! account per (validator, slot), so nobody — not even us — can quietly
//! change a published score later. Anyone can recompute the hash from the
//! payload and compare it with the on-chain account.
//!
//! The program itself re-hashes the payload and rejects the instruction if
//! the supplied hash does not match, so a wrong hash can never be anchored.

use anchor_lang::prelude::*;
use anchor_lang::solana_program::hash::hash;

declare_id!("6j1Jy1fugnuwJzafhVu7JGjhsC5CquDCv8zYF2H8sEHe");

#[program]
pub mod attestation_registry {
    use super::*;

    /// Anchor one validator reliability snapshot on-chain.
    ///
    /// `payload` is the canonical snapshot string produced by the engine
    /// (see `src/intelligence/explain.rs` in the main crate) and
    /// `snapshot_hash` must equal SHA-256(payload). The remaining fields are
    /// the parsed payload values, stored so explorers/indexers can read the
    /// attestation without parsing the string.
    pub fn record_attestation(
        ctx: Context<RecordAttestation>,
        validator_identity: Pubkey,
        vote_account: Pubkey,
        score_bps: u16, // reliability score x100, e.g. 9_850 = 98.50
        slot: u64,
        activated_stake_lamports: u64,
        commission: u8,
        stake_at_risk_lamports: u64,
        payload: String,
        snapshot_hash: [u8; 32],
    ) -> Result<()> {
        require!(score_bps <= 10_000, AttestationError::ScoreOutOfRange);
        require!(commission <= 100, AttestationError::CommissionOutOfRange);
        require!(
            payload.len() <= Attestation::MAX_PAYLOAD_LEN,
            AttestationError::PayloadTooLong
        );
        // The core proof check: the anchored hash must be the real
        // SHA-256 of the canonical payload.
        require!(
            hash(payload.as_bytes()).to_bytes() == snapshot_hash,
            AttestationError::HashMismatch
        );

        let attestation = &mut ctx.accounts.attestation;
        attestation.authority = ctx.accounts.authority.key();
        attestation.validator_identity = validator_identity;
        attestation.vote_account = vote_account;
        attestation.score_bps = score_bps;
        attestation.slot = slot;
        attestation.activated_stake_lamports = activated_stake_lamports;
        attestation.commission = commission;
        attestation.stake_at_risk_lamports = stake_at_risk_lamports;
        attestation.snapshot_hash = snapshot_hash;
        attestation.payload = payload;
        attestation.recorded_at = Clock::get()?.unix_timestamp;
        attestation.bump = ctx.bumps.attestation;

        emit!(AttestationRecorded {
            validator_identity,
            vote_account,
            score_bps,
            slot,
            snapshot_hash,
        });
        Ok(())
    }
}

#[derive(Accounts)]
#[instruction(validator_identity: Pubkey, vote_account: Pubkey, score_bps: u16, slot: u64)]
pub struct RecordAttestation<'info> {
    /// The engine operator recording the attestation (pays rent).
    #[account(mut)]
    pub authority: Signer<'info>,

    /// One PDA per (validator, slot): seeds ["attestation", identity, slot].
    /// `init` means the same snapshot can never be overwritten or re-recorded.
    #[account(
        init,
        payer = authority,
        space = Attestation::SPACE,
        seeds = [b"attestation", validator_identity.as_ref(), slot.to_le_bytes().as_ref()],
        bump
    )]
    pub attestation: Account<'info, Attestation>,

    pub system_program: Program<'info, System>,
}

#[account]
pub struct Attestation {
    pub authority: Pubkey,            // 32
    pub validator_identity: Pubkey,   // 32
    pub vote_account: Pubkey,         // 32
    pub score_bps: u16,               // 2
    pub slot: u64,                    // 8
    pub activated_stake_lamports: u64, // 8
    pub commission: u8,               // 1
    pub stake_at_risk_lamports: u64,  // 8
    pub snapshot_hash: [u8; 32],      // 32
    pub payload: String,              // 4 + len
    pub recorded_at: i64,             // 8
    pub bump: u8,                     // 1
}

impl Attestation {
    pub const MAX_PAYLOAD_LEN: usize = 256;
    // 8 discriminator + fixed fields + payload string (4-byte len prefix).
    pub const SPACE: usize =
        8 + 32 + 32 + 32 + 2 + 8 + 8 + 1 + 8 + 32 + (4 + Self::MAX_PAYLOAD_LEN) + 8 + 1;
}

#[event]
pub struct AttestationRecorded {
    pub validator_identity: Pubkey,
    pub vote_account: Pubkey,
    pub score_bps: u16,
    pub slot: u64,
    pub snapshot_hash: [u8; 32],
}

#[error_code]
pub enum AttestationError {
    #[msg("Score must be between 0 and 10000 basis points")]
    ScoreOutOfRange,
    #[msg("Commission must be between 0 and 100")]
    CommissionOutOfRange,
    #[msg("Payload exceeds maximum length")]
    PayloadTooLong,
    #[msg("snapshot_hash is not the SHA-256 of payload")]
    HashMismatch,
}
