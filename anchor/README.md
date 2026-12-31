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

- Program ID (devnet): `C3JWsHHVLGDrXG8JTbQRVpLa85LKQrrFzH1KMqcZKzYN`
- Instruction: `record_attestation(validator_identity, vote_account, score_bps, slot, activated_stake_lamports, commission, stake_at_risk_lamports, payload, snapshot_hash)`
- Event: `AttestationRecorded`

## Status — LIVE on devnet (2026-12-31)

- Deploy tx: `24zTL83JDujL8zEGmw4dyqa935vEGM9oTCUdSBU4fexXSiGxB4Biv5Li4Es8eeYC2Po6DXBajgQTriwJyQkFKA7S` — https://explorer.solana.com/tx/24zTL83JDujL8zEGmw4dyqa935vEGM9oTCUdSBU4fexXSiGxB4Biv5Li4Es8eeYC2Po6DXBajgQTriwJyQkFKA7S?cluster=devnet
- First attestation tx: `4EySpgqfWcaiXphMnmxQm9TrZHGKgQqStX1cLUGLrtibtD2xCUQioJXSsqmdEw7J2GYxe8wTgF91yFejPA6s1jp2` — https://explorer.solana.com/tx/4EySpgqfWcaiXphMnmxQm9TrZHGKgQqStX1cLUGLrtibtD2xCUQioJXSsqmdEw7J2GYxe8wTgF91yFejPA6s1jp2?cluster=devnet
- First attestation PDA: `ABVaKfYpkb8TcauA3p3PveYSbu5HXeNLfGDuG4vTQajr` (validator `3psxMyr7rQzywVp1MXKd1XFmFz33NjydzCoJx9t2sMQW`, score 100.00, slot 488102203)
- Record more snapshots with `scripts/record_attestation.py` (needs `solders`, authority keypair path via env `ATTESTATION_AUTHORITY_KEYPAIR`).

## Build & deploy

```bash
solana config set --url devnet
solana airdrop 2   # or use https://faucet.solana.com
cd anchor/programs/attestation-registry
cargo build-sbf
solana program deploy ../../target/deploy/attestation_registry.so \
  --program-id ../../target/deploy/attestation_registry-keypair.json
```

The program keypair and authority keypair are **not** committed to this repo.
