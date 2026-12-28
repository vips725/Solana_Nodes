-- Identify which monitoring agent produced each observation.

ALTER TABLE rpc_observations
ADD COLUMN IF NOT EXISTS agent_id TEXT NOT NULL DEFAULT 'local-agent';

ALTER TABLE cluster_snapshots
ADD COLUMN IF NOT EXISTS agent_id TEXT NOT NULL DEFAULT 'local-agent';

ALTER TABLE cluster_snapshots
ADD COLUMN IF NOT EXISTS block_height BIGINT NOT NULL DEFAULT 0;

ALTER TABLE validator_observations
ADD COLUMN IF NOT EXISTS agent_id TEXT NOT NULL DEFAULT 'local-agent';


-- One record per agent submission.
-- The composite primary key prevents the same agent batch
-- from being stored more than once.

CREATE TABLE IF NOT EXISTS agent_batches (
    agent_id TEXT NOT NULL,
    batch_id TEXT NOT NULL,
    region TEXT NOT NULL,
    observed_at TIMESTAMPTZ NOT NULL,
    received_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    validator_count INTEGER NOT NULL,
    rpc_observation_count INTEGER NOT NULL,

    PRIMARY KEY (agent_id, batch_id)
);


-- Store calculated validator reliability scores.

CREATE TABLE IF NOT EXISTS validator_reliability_scores (
    timestamp TIMESTAMPTZ NOT NULL,
    agent_id TEXT NOT NULL,
    identity TEXT NOT NULL,

    score DOUBLE PRECISION NOT NULL,
    production_score DOUBLE PRECISION,
    vote_freshness_score DOUBLE PRECISION NOT NULL,
    root_freshness_score DOUBLE PRECISION NOT NULL,

    vote_lag_slots BIGINT NOT NULL,
    root_lag_slots BIGINT NOT NULL
);

DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_extension WHERE extname='timescaledb') THEN PERFORM create_hypertable('validator_reliability_scores','timestamp',if_not_exists=>TRUE); END IF; END $$;

CREATE INDEX IF NOT EXISTS idx_reliability_identity_time
ON validator_reliability_scores(agent_id, identity, timestamp DESC);


-- Store detected anomaly events.

CREATE TABLE IF NOT EXISTS anomaly_events (
    id BIGSERIAL PRIMARY KEY,
    occurred_at TIMESTAMPTZ NOT NULL,
    agent_id TEXT NOT NULL,

    source TEXT NOT NULL,
    entity TEXT NOT NULL,

    code TEXT NOT NULL,
    severity TEXT NOT NULL,
    message TEXT NOT NULL,

    value DOUBLE PRECISION
);

CREATE INDEX IF NOT EXISTS idx_anomaly_agent_time
ON anomaly_events(agent_id, occurred_at DESC);

CREATE INDEX IF NOT EXISTS idx_anomaly_severity_time
ON anomaly_events(severity, occurred_at DESC);