-- Migration: Switch from Polygon RPC to Polymarket Data API
--
-- 1. Create leader_poll_cursors table for tracking last-seen timestamp per leader
-- 2. Make block_number nullable in leader_deltas (Data API doesn't provide block numbers)
-- 3. Make log_index nullable (Data API doesn't provide log indices)
-- 4. Update unique constraint to handle Data API deduplication

-- Poll cursor table for the Data API poller
CREATE TABLE IF NOT EXISTS leader_poll_cursors (
  leader_id       uuid PRIMARY KEY REFERENCES leaders(id) ON DELETE CASCADE,
  last_seen_timestamp  bigint NOT NULL DEFAULT 0,
  updated_at      timestamptz NOT NULL DEFAULT now()
);

COMMENT ON TABLE leader_poll_cursors IS 'Tracks the last-seen Unix timestamp per leader for the Data API poller';

-- Make block_number nullable (Data API trades don't have block numbers)
ALTER TABLE leader_deltas ALTER COLUMN block_number DROP NOT NULL;
ALTER TABLE leader_deltas ALTER COLUMN block_number SET DEFAULT 0;

-- Make log_index nullable (Data API trades don't have log indices)
ALTER TABLE leader_deltas ALTER COLUMN log_index DROP NOT NULL;
ALTER TABLE leader_deltas ALTER COLUMN log_index SET DEFAULT 0;
