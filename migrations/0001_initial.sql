
DO $$ BEGIN CREATE EXTENSION IF NOT EXISTS timescaledb; EXCEPTION WHEN OTHERS THEN RAISE NOTICE 'timescaledb unavailable, plain postgres mode'; END $$;

-- ==========================================
-- RPC REQUEST OBSERVATIONS
-- ==========================================

CREATE TABLE rpc_observations (
    timestamp TIMESTAMPTZ NOT NULL,
    endpoint TEXT NOT NULL,
    method TEXT NOT NULL,
    latency_ms DOUBLE PRECISION NOT NULL,
    success BOOLEAN NOT NULL,
    error_message TEXT
);

DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_extension WHERE extname='timescaledb') THEN PERFORM create_hypertable('rpc_observations','timestamp',if_not_exists=>TRUE); END IF; END $$;

CREATE INDEX idx_rpc_endpoint_method
ON rpc_observations(endpoint, method, timestamp DESC);


-- ==========================================
-- CLUSTER SNAPSHOTS
-- ==========================================

CREATE TABLE cluster_snapshots (
    timestamp TIMESTAMPTZ NOT NULL,
    current_slot BIGINT NOT NULL,
    epoch BIGINT NOT NULL,
    slot_index BIGINT NOT NULL,
    current_vote_accounts INTEGER NOT NULL,
    delinquent_vote_accounts INTEGER NOT NULL
);

DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_extension WHERE extname='timescaledb') THEN PERFORM create_hypertable('cluster_snapshots','timestamp',if_not_exists=>TRUE); END IF; END $$;


-- ==========================================
-- INDIVIDUAL VALIDATOR OBSERVATIONS
-- ==========================================

CREATE TABLE validator_observations (
    timestamp TIMESTAMPTZ NOT NULL,
    identity TEXT NOT NULL,
    vote_account TEXT NOT NULL,
    activated_stake BIGINT NOT NULL,
    commission INTEGER NOT NULL,
    last_vote BIGINT NOT NULL,
    root_slot BIGINT NOT NULL,
    assigned_slots BIGINT NOT NULL,
    produced_blocks BIGINT NOT NULL,
    missing_slots BIGINT NOT NULL,
    production_rate DOUBLE PRECISION
);

DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_extension WHERE extname='timescaledb') THEN PERFORM create_hypertable('validator_observations','timestamp',if_not_exists=>TRUE); END IF; END $$;

CREATE INDEX idx_validator_identity_time
ON validator_observations(identity, timestamp DESC);
