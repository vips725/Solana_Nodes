-- Agent liveness and optional Agave/Prometheus telemetry.

CREATE TABLE IF NOT EXISTS agent_status (
    agent_id TEXT PRIMARY KEY,
    region TEXT NOT NULL,
    version TEXT NOT NULL,
    first_seen_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    last_seen_at TIMESTAMPTZ NOT NULL,
    last_heartbeat_at TIMESTAMPTZ NOT NULL,
    status TEXT NOT NULL DEFAULT 'online'
);

CREATE INDEX IF NOT EXISTS idx_agent_status_last_seen
ON agent_status(last_seen_at DESC);

CREATE TABLE IF NOT EXISTS agave_metric_samples (
    observed_at TIMESTAMPTZ NOT NULL,
    agent_id TEXT NOT NULL,
    endpoint TEXT NOT NULL,
    metric_name TEXT NOT NULL,
    labels TEXT NOT NULL DEFAULT '',
    value DOUBLE PRECISION NOT NULL
);

DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_extension WHERE extname='timescaledb') THEN PERFORM create_hypertable('agave_metric_samples','observed_at',if_not_exists=>TRUE); END IF; END $$;

CREATE INDEX IF NOT EXISTS idx_agave_metric_name_time
ON agave_metric_samples(metric_name, observed_at DESC);

CREATE INDEX IF NOT EXISTS idx_agave_metric_agent_time
ON agave_metric_samples(agent_id, observed_at DESC);

ALTER TABLE agent_batches
ADD COLUMN IF NOT EXISTS agave_metric_count INTEGER NOT NULL DEFAULT 0;

CREATE TABLE IF NOT EXISTS geyser_slot_events (
    received_at TIMESTAMPTZ NOT NULL,
    agent_id TEXT NOT NULL,
    slot BIGINT NOT NULL,
    parent_slot BIGINT,
    commitment_status INTEGER NOT NULL,
    dead_error TEXT
);

DO $$ BEGIN IF EXISTS (SELECT 1 FROM pg_extension WHERE extname='timescaledb') THEN PERFORM create_hypertable('geyser_slot_events','received_at',if_not_exists=>TRUE); END IF; END $$;

CREATE INDEX IF NOT EXISTS idx_geyser_slot_agent_time
ON geyser_slot_events(agent_id, received_at DESC);
