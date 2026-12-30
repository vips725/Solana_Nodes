# Solana Validator Reliability Engine

**Validators can look fine from outside and still miss blocks. This system catches that — and explains it.**

Distributed Rust monitoring agents collect real Solana mainnet data (validator votes, leader-slot production, stake, RPC latency) every 60 seconds, queue it in a durable SQLite outbox, and stream it over gRPC to a central engine. The engine scores every validator, detects anomalies, correlates reports across independent agents, stores time-series in PostgreSQL/TimescaleDB, and serves an Axum REST API.

## The differentiator: explainable reliability

Most explorers show numbers. `GET /api/validators/explain` answers what a staker actually asks:

- **Grade + verdict** (A-F) in plain language
- **Why** — reasons weakest-first ("Missed 40 of 100 assigned leader slots", "Vote is 500 slots behind")
- **Stake at risk** — lamports exposed to the reliability gap
- **Attestation-ready snapshot** — canonical payload + SHA-256 hash anyone can re-verify; the Anchor program in `anchor/` anchors the same payload on-chain per validator/slot (devnet deployment pending faucet SOL — labelled honestly in the UI/API until a tx exists)

Reliability score = 60% block production + 25% vote freshness + 15% root freshness (production only judged with >=20 assigned slots).

## Architecture

```
agents (Rust/Tokio, any region)
  RPC pool -> collectors -> SQLite durable outbox -> gRPC (tonic)
central engine (APP_MODE=server, or all = server+agent in one container)
  reliability scoring -> anomaly detection -> cross-agent correlation
  PostgreSQL / TimescaleDB (plain Postgres works too)
  Axum REST API (Bearer auth, CORS allowlist)
```

Optional: Prometheus/Agave metrics collector, Yellowstone Geyser (`--features geyser`).

## API

| Route | What |
|---|---|
| `GET /api/health` | public liveness |
| `GET /api/dashboard/summary` | cluster + mean reliability |
| `GET /api/validators?limit=` | latest validator observations + scores |
| `GET /api/validators/explain?limit=` | grade, verdict, reasons, stake-at-risk, snapshot hash |
| `GET /api/validators/{identity}/attestation` | snapshot payload + hash + Anchor fields |
| `GET /api/validators/{identity}/history` | production history |
| `GET /api/openapi.json` | OpenAPI description |
| `GET /api/anomalies`, `/api/incidents` | anomaly feed, cross-agent incidents |
| `GET /api/agents`, `/api/rpc/summary`, `/api/metrics/timeseries` | agent heartbeats, RPC health, cluster series |

Public and read-only — no API key. Dashboard docs at `#/api`; zero-dependency JS SDK in `sdk/validator-reliability.js`. Responses cached ~20s; poll gently.

## Run

```bash
cp .env.example .env   # set DATABASE_URL
docker compose up -d   # TimescaleDB (set POSTGRES_PASSWORD)
APP_MODE=all cargo run # server + agent, mainnet RPC
cargo test             # scoring / anomaly / explainability tests
```

Deploy: `Dockerfile` + `render.yaml` (Render free web service, health `/api/health`, `DATABASE_URL` from Neon/Render Postgres).

## Dashboard

Live: https://solana-validator.onrender.com — Overview, Validator Explorer + profiles,
Incidents, Analytics, Agents & RPC, **Staker View** (`#/staker`, read-only wallet stake
grading), **Attestation** (`#/attestation`, browser SHA-256 verification + Anchor proof),
**API & SDK** (`#/api`). Every metric is tagged by data reality: real RPC / agent
measurement / calculated / engine-generated.

## Roadmap

Anchor attestation registry devnet deployment (program in `anchor/`, pending faucet SOL) -> webhooks -> multi-region agents -> gRPC TLS/auth.

Built by Vipul Raj Shah - Colosseum Eternal sprint

## Data retention (Neon free-tier storage)

Every cycle writes ~640 validator rows + ~640 score rows, so without pruning the free 1.07 GB Neon quota fills in days and ingestion stalls (observed 2026-12-29: dashboard served a ~16 h-old batch). The server therefore runs a background retention task (`src/storage/retention.rs`): once at startup, then hourly, it deletes rows older than each table's window in small batches (default 5,000) and runs a plain `VACUUM` (never `VACUUM FULL`) after large deletes so freed space is reused by new inserts. Note: deleting rows may not instantly shrink Neon's *reported* project size (Neon keeps storage history; the monthly quota resets on its own cycle) — reuse of freed pages is what keeps ingestion running. Only run `VACUUM FULL` manually in a maintenance window; it locks the table while rewriting it.

Defaults (env-overridable, see `.env.example`): collection every 60 s (`COLLECTION_INTERVAL_SECS`, was 10 s); validator observations + reliability scores kept 12 h, anomalies 24 h (also deduped at ingest to one row per agent+validator+code per hour), RPC/Agave samples 48 h, Geyser events 24 h, cluster snapshots + agent batches 7 d. These cover every window the API queries (15 min–24 h) and fit the free quota; raise them on a bigger database plan.
