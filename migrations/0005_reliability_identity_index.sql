CREATE INDEX IF NOT EXISTS idx_reliability_identity_ts
ON validator_reliability_scores(identity, timestamp DESC);
