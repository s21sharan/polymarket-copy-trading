-- Speed up clob_ws get_active_tokens() query (~15s -> sub-second).
-- The query UNIONs token_ids from: leader_deltas (payload->deltas), rebalance_plans (payload->targets),
-- positions (via wallets + copy_relationships), orders (open only).

-- 1) Active leaders: partial index so "cr.leader_id = ld.leader_id AND cr.status = 'ACTIVE'" uses index.
CREATE INDEX IF NOT EXISTS copy_relationships_leader_active_idx
  ON copy_relationships(leader_id)
  WHERE status = 'ACTIVE';

-- 2) Active followers: for positions branch we join cr.follower_wallet_id = w.id AND cr.status = 'ACTIVE'.
CREATE INDEX IF NOT EXISTS copy_relationships_follower_active_idx
  ON copy_relationships(follower_wallet_id)
  WHERE status = 'ACTIVE';

-- 3) Positions join uses LOWER(TRIM(owner_wallet_addr)) = LOWER(TRIM(w.wallet_address)); expression index.
-- Partial (balance > 0) keeps index small and matches the query filter.
CREATE INDEX IF NOT EXISTS positions_owner_lower_trim_idx
  ON positions (LOWER(TRIM(owner_wallet_addr)))
  WHERE balance > 0;

-- 4) Wallets: match positions by normalized address.
CREATE INDEX IF NOT EXISTS wallets_address_lower_trim_idx
  ON wallets (LOWER(TRIM(wallet_address)));

-- 5) Open orders: small partial index so orders branch only scans ACCEPTED/PARTIALLY_FILLED.
CREATE INDEX IF NOT EXISTS orders_open_token_idx
  ON orders(relationship_id, token_id)
  WHERE status IN ('ACCEPTED', 'PARTIALLY_FILLED');

-- 6) rebalance_plans: GIN already exists for payload ? 'targets'. Add small partial index for plans with targets.
CREATE INDEX IF NOT EXISTS rebalance_plans_has_targets_idx
  ON rebalance_plans(relationship_id)
  WHERE payload ? 'targets';
