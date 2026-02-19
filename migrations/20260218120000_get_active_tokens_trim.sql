-- Trim get_active_tokens(): avoid full scan of leader_deltas and rebalance_plans.
-- Use recent rows only so the query stays fast as tables grow.

-- Index for "last N deltas per leader" (clob_ws uses LATERAL ... ORDER BY id DESC LIMIT 500).
CREATE INDEX IF NOT EXISTS leader_deltas_leader_id_desc_idx
  ON leader_deltas(leader_id, id DESC);

-- Index for "last N plans with targets" (clob_ws uses ORDER BY created_at DESC LIMIT 2000).
CREATE INDEX IF NOT EXISTS rebalance_plans_created_targets_idx
  ON rebalance_plans(created_at DESC)
  WHERE payload ? 'targets';
