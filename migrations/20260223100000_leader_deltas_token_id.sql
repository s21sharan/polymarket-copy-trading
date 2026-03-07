-- Add token_id to leader_deltas for Data API deduplication.
-- When one tx has multiple token trades, we need (tx_hash, token_id) as the unique key
-- instead of (tx_hash, log_index) since Data API doesn't provide log_index.

-- Add token_id column (nullable for existing rows from chain-based inserts)
ALTER TABLE leader_deltas ADD COLUMN IF NOT EXISTS token_id text;

-- Drop the old unique constraint
ALTER TABLE leader_deltas DROP CONSTRAINT IF EXISTS leader_deltas_tx_hash_log_index_key;

-- Add new unique constraint: (tx_hash, token_id) for Data API rows.
-- Rows with token_id NULL (legacy) are allowed to duplicate on (tx_hash, log_index)
-- but we no longer insert those. New inserts always have token_id.
CREATE UNIQUE INDEX IF NOT EXISTS leader_deltas_tx_hash_token_id_key
  ON leader_deltas (tx_hash, token_id)
  WHERE token_id IS NOT NULL;

-- For legacy rows with token_id NULL, keep (tx_hash, log_index) unique
CREATE UNIQUE INDEX IF NOT EXISTS leader_deltas_tx_hash_log_index_legacy_key
  ON leader_deltas (tx_hash, log_index)
  WHERE token_id IS NULL;

COMMENT ON COLUMN leader_deltas.token_id IS 'Token ID from first delta; used with tx_hash for Data API deduplication';
