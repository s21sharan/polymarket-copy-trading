-- Performance: speed up clob_ws get_active_tokens() which unions leader_deltas,
-- rebalance_plans (payload->'targets'), positions, and orders.
-- leader_deltas already has UNIQUE(tx_hash, log_index) for is_already_processed().

-- GIN index on rebalance_plans.payload for jsonb ? 'targets' and jsonb_array_elements.
CREATE INDEX IF NOT EXISTS rebalance_plans_payload_gin_idx ON rebalance_plans USING GIN (payload);

-- Optional: index to support "active tokens" positions subquery (positions + wallets + copy_relationships).
-- positions_owner_idx and copy_relationships_status_idx already exist; ensure we can filter by status.
-- (copy_relationships_status_idx exists; no change needed.)
