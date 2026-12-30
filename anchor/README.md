# Anchor Attestation Registry

On-chain proof for the Validator Reliability Engine's explainable scores.

**Simple words:** the engine scores a validator and builds a canonical
snapshot payload — `v1|identity|vote_account|score|slot|stake|commission|stake_at_risk`
— plus its SHA-256 hash. This Anchor program stores that hash (and the parsed
fields) in a PDA seeded `["attestation", validator_identity, slot]`. The
program re-hashes the payload on-chain and rejects any instruction whose hash
does not match, and `init` makes each (validator, slot) attestation
write-once. Anyone can fetch the payload from the public API, recompute the
hash in their browser (the dashboard's Attestation page does exactly this),
and compare it with the on-chain account.

- Program ID (devnet): `6j1Jy1fugnuwJzafhVu7JGjhsC5CquDCv8zYF2H8sEHe`
- Instruction: `record_attestation(validator_identity, vote_account, score_bps, slot, activated_stake_lamports, commission, stake_at_risk_lamports, payload, snapshot_hash)`
- Event: `AttestationRecorded`

## Status — honest label

The program source is in this repo and BPF-builds with `cargo build-sbf`.
**Devnet deployment is pending**: the deploy authority wallet needs devnet
SOL and the public faucet was rate-limiting this environment when the program
was added (2026-12-30). Until a deployment transaction exists, the live
dashboard labels this layer "Anchor program ready · devnet deploy pending"
and the verifiable proof shown is the SHA-256 snapshot hash itself — no
on-chain attestation is claimed before it exists.

## Build & deploy (once the wallet has devnet SOL)

```bash
solana config set --url devnet
solana airdrop 2   # or use https://faucet.solana.com
cd anchor/programs/attestation-registry
cargo build-sbf
solana program deploy ../../target/deploy/attestation_registry.so \
  --program-id ../../target/deploy/attestation_registry-keypair.json
```

The program keypair and authority keypair are **not** committed to this repo.
