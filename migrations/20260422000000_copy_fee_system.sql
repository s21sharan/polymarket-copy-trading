CREATE TABLE IF NOT EXISTS fee_ledger_entries (
  id BIGSERIAL PRIMARY KEY,
  relationship_id UUID NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  client_order_id UUID NOT NULL REFERENCES orders(client_order_id) ON DELETE CASCADE,
  exchange_order_id TEXT NOT NULL,
  fill_time TIMESTAMPTZ NOT NULL,
  filled_size NUMERIC(38, 8) NOT NULL,
  side side_type NOT NULL,
  fee_per_share_usdc NUMERIC(38, 8) NOT NULL,
  fee_usdc NUMERIC(38, 8) NOT NULL,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  UNIQUE (exchange_order_id, fill_time, filled_size)
);

CREATE INDEX IF NOT EXISTS fee_ledger_entries_relationship_idx
  ON fee_ledger_entries(relationship_id, created_at DESC);

CREATE TABLE IF NOT EXISTS fee_balances (
  relationship_id UUID PRIMARY KEY REFERENCES copy_relationships(id) ON DELETE CASCADE,
  accrued_usdc NUMERIC(38, 8) NOT NULL DEFAULT 0,
  collected_usdc NUMERIC(38, 8) NOT NULL DEFAULT 0,
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  last_settled_at TIMESTAMPTZ
);

CREATE TABLE IF NOT EXISTS fee_settlements (
  id BIGSERIAL PRIMARY KEY,
  relationship_id UUID NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  amount_usdc NUMERIC(38, 8) NOT NULL,
  tx_hash TEXT,
  status TEXT NOT NULL,
  error TEXT,
  retries INTEGER NOT NULL DEFAULT 0,
  created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  updated_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),
  CONSTRAINT fee_settlements_status_check
    CHECK (status IN ('PENDING', 'SUBMITTED', 'CONFIRMED', 'FAILED_RETRYABLE', 'FAILED_PERMANENT'))
);

CREATE INDEX IF NOT EXISTS fee_settlements_relationship_idx
  ON fee_settlements(relationship_id, created_at DESC);
