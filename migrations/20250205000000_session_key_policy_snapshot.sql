-- Store the exact policy JSON used to compute policy_hash when creating a session key.
-- The signer uses this for verification instead of recomputing from current relationship,
-- so policy hash matches even if relationship risk limits are updated later.
ALTER TABLE session_keys
ADD COLUMN IF NOT EXISTS policy_snapshot jsonb DEFAULT NULL;

COMMENT ON COLUMN session_keys.policy_snapshot IS 'JSON of SessionKeyPolicy at key creation; used by signer to verify policy_hash. NULL = legacy key (signer uses current relationship).';
