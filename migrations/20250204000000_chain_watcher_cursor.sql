-- Chain Watcher catch-up cursor for RPCs that don't support full history.
-- When catch-up fails with "history pruned", we advance this cursor so we don't retry on restart.

CREATE TABLE IF NOT EXISTS chain_watcher_cursor (
  id           int PRIMARY KEY DEFAULT 1,
  block_number bigint NOT NULL DEFAULT 0,
  updated_at   timestamptz NOT NULL DEFAULT now()
);

INSERT INTO chain_watcher_cursor (id, block_number)
VALUES (1, 0)
ON CONFLICT (id) DO NOTHING;

COMMENT ON TABLE chain_watcher_cursor IS 'Stores last block we gave up catching up to when RPC has pruned history; last_processed_block = max(MAX(leader_deltas.block_number), block_number here)';
