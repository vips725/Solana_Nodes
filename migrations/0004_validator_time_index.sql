CREATE INDEX IF NOT EXISTS idx_validator_time ON validator_observations(timestamp DESC);
CREATE INDEX IF NOT EXISTS idx_reliability_time ON validator_reliability_scores(timestamp DESC);
