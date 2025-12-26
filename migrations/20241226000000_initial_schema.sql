-- Polymarket Copy Trading Initial Schema
-- Run against Supabase Postgres (direct connection, port 5432)

-- ===================
-- EXTENSIONS
-- ===================

CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS citext;

-- ===================
-- ENUMS
-- ===================

DO $$ BEGIN
  CREATE TYPE relationship_status AS ENUM ('ACTIVE','PAUSED','STOPPED');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE order_status AS ENUM
    ('CREATED','SIGNED','SUBMITTED','ACCEPTED','REJECTED','PARTIALLY_FILLED','FILLED','CANCELED','FAILED','EXPIRED');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE plan_reason AS ENUM ('leader_delta','drift_correction','manual_rebalance','startup_resync');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE side_type AS ENUM ('BUY','SELL');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE outcome_type AS ENUM ('YES','NO','OTHER');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

-- ===================
-- USERS & WALLETS
-- ===================

CREATE TABLE IF NOT EXISTS users (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email             citext UNIQUE,
  created_at        timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS wallets (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id           uuid REFERENCES users(id) ON DELETE CASCADE,
  chain             text NOT NULL DEFAULT 'polygon',
  wallet_address    text NOT NULL,
  wallet_kind       text NOT NULL,
  created_at        timestamptz NOT NULL DEFAULT now(),
  UNIQUE(chain, wallet_address)
);

CREATE INDEX IF NOT EXISTS wallets_user_id_idx ON wallets(user_id);

-- ===================
-- LEADERS
-- ===================

CREATE TABLE IF NOT EXISTS leaders (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  display_name        text,
  leader_wallet_id    uuid REFERENCES wallets(id) ON DELETE SET NULL,
  leader_proxy_addr   text NOT NULL,
  source              text NOT NULL DEFAULT 'onchain',
  is_active           boolean NOT NULL DEFAULT true,
  created_at          timestamptz NOT NULL DEFAULT now(),
  UNIQUE(leader_proxy_addr)
);

CREATE INDEX IF NOT EXISTS leaders_active_idx ON leaders(is_active);

-- ===================
-- COPY RELATIONSHIPS
-- ===================

CREATE TABLE IF NOT EXISTS copy_relationships (
  id                        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_user_id          uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  follower_wallet_id        uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  leader_id                 uuid NOT NULL REFERENCES leaders(id) ON DELETE CASCADE,
  status                    relationship_status NOT NULL DEFAULT 'PAUSED',

  -- Allocation settings
  allocation_usdc           numeric(38, 8) NOT NULL,
  leader_reference_usdc     numeric(38, 8),
  scale_mode                text NOT NULL DEFAULT 'proportional',

  -- Risk caps
  max_per_market_usdc       numeric(38, 8) NOT NULL,
  max_total_exposure_usdc   numeric(38, 8) NOT NULL,
  max_daily_loss_usdc       numeric(38, 8) NOT NULL,
  max_slippage_bps          int NOT NULL DEFAULT 75,
  min_liquidity_usdc        numeric(38, 8) NOT NULL DEFAULT 500,

  -- Session key reference
  session_key_id            uuid,
  session_key_required      boolean NOT NULL DEFAULT true,

  created_at                timestamptz NOT NULL DEFAULT now(),
  updated_at                timestamptz NOT NULL DEFAULT now(),

  UNIQUE(follower_wallet_id, leader_id)
);

CREATE INDEX IF NOT EXISTS copy_relationships_status_idx ON copy_relationships(status);
CREATE INDEX IF NOT EXISTS copy_relationships_leader_idx ON copy_relationships(leader_id);

-- ===================
-- SESSION KEYS
-- ===================

CREATE TABLE IF NOT EXISTS session_keys (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_wallet_id  uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  public_key          text NOT NULL,
  key_handle          text NOT NULL,
  valid_from          timestamptz NOT NULL DEFAULT now(),
  valid_until         timestamptz NOT NULL,
  revoked_at          timestamptz,
  policy_hash         text NOT NULL,
  created_at          timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS session_keys_wallet_idx ON session_keys(follower_wallet_id);
CREATE INDEX IF NOT EXISTS session_keys_valid_idx ON session_keys(valid_until, revoked_at);

-- ===================
-- MARKETS & TOKENS
-- ===================

CREATE TABLE IF NOT EXISTS markets (
  id                 text PRIMARY KEY,
  question           text,
  is_active          boolean NOT NULL DEFAULT true,
  created_at         timestamptz NOT NULL DEFAULT now(),
  updated_at         timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS market_tokens (
  token_id           text PRIMARY KEY,
  market_id          text NOT NULL REFERENCES markets(id) ON DELETE CASCADE,
  outcome            outcome_type NOT NULL DEFAULT 'OTHER',
  decimals           int NOT NULL DEFAULT 6
);

CREATE INDEX IF NOT EXISTS market_tokens_market_idx ON market_tokens(market_id);

-- ===================
-- POSITIONS
-- ===================

CREATE TABLE IF NOT EXISTS positions (
  id                 bigserial PRIMARY KEY,
  owner_wallet_addr  text NOT NULL,
  token_id           text NOT NULL REFERENCES market_tokens(token_id) ON DELETE CASCADE,
  balance            numeric(38, 8) NOT NULL,
  last_block         bigint,
  updated_at         timestamptz NOT NULL DEFAULT now(),
  UNIQUE(owner_wallet_addr, token_id)
);

CREATE INDEX IF NOT EXISTS positions_owner_idx ON positions(owner_wallet_addr);

-- ===================
-- LEADER DELTAS
-- ===================

CREATE TABLE IF NOT EXISTS leader_deltas (
  id                bigserial PRIMARY KEY,
  leader_id         uuid NOT NULL REFERENCES leaders(id) ON DELETE CASCADE,
  block_number      bigint NOT NULL,
  tx_hash           text NOT NULL,
  log_index         int NOT NULL,
  payload           jsonb NOT NULL,
  observed_at       timestamptz NOT NULL DEFAULT now(),
  UNIQUE(tx_hash, log_index)
);

CREATE INDEX IF NOT EXISTS leader_deltas_leader_block_idx ON leader_deltas(leader_id, block_number);

-- ===================
-- REBALANCE PLANS
-- ===================

CREATE TABLE IF NOT EXISTS rebalance_plans (
  id                 uuid PRIMARY KEY,
  relationship_id    uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  reason             plan_reason NOT NULL,
  created_at         timestamptz NOT NULL DEFAULT now(),
  payload            jsonb NOT NULL
);

CREATE INDEX IF NOT EXISTS rebalance_plans_rel_created_idx ON rebalance_plans(relationship_id, created_at DESC);

-- ===================
-- ORDERS
-- ===================

CREATE TABLE IF NOT EXISTS orders (
  id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  client_order_id      uuid NOT NULL,
  relationship_id      uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  plan_id              uuid REFERENCES rebalance_plans(id) ON DELETE SET NULL,
  token_id             text NOT NULL REFERENCES market_tokens(token_id) ON DELETE RESTRICT,
  market_id            text NOT NULL REFERENCES markets(id) ON DELETE RESTRICT,
  side                 side_type NOT NULL,
  size                 numeric(38, 8) NOT NULL,
  limit_price          numeric(38, 8) NOT NULL,
  order_type           text NOT NULL DEFAULT 'FAK',
  max_slippage_bps     int NOT NULL,
  expires_at           timestamptz NOT NULL,

  -- Status tracking
  status               order_status NOT NULL DEFAULT 'CREATED',
  exchange_order_id    text,
  last_error           text,

  created_at           timestamptz NOT NULL DEFAULT now(),
  updated_at           timestamptz NOT NULL DEFAULT now(),
  UNIQUE(client_order_id)
);

CREATE INDEX IF NOT EXISTS orders_rel_status_idx ON orders(relationship_id, status);
CREATE INDEX IF NOT EXISTS orders_exchange_idx ON orders(exchange_order_id);

-- ===================
-- FILLS
-- ===================

CREATE TABLE IF NOT EXISTS fills (
  id                   bigserial PRIMARY KEY,
  exchange_order_id    text NOT NULL,
  client_order_id      uuid,
  token_id             text NOT NULL REFERENCES market_tokens(token_id) ON DELETE RESTRICT,
  side                 side_type NOT NULL,
  filled_size          numeric(38, 8) NOT NULL,
  avg_price            numeric(38, 8) NOT NULL,
  fee_paid             numeric(38, 8) NOT NULL DEFAULT 0,
  fill_time            timestamptz NOT NULL,
  raw_payload          jsonb,
  UNIQUE(exchange_order_id, fill_time, filled_size)
);

CREATE INDEX IF NOT EXISTS fills_client_order_idx ON fills(client_order_id);
CREATE INDEX IF NOT EXISTS fills_token_time_idx ON fills(token_id, fill_time DESC);

-- ===================
-- DAILY RISK
-- ===================

CREATE TABLE IF NOT EXISTS daily_risk (
  id                   bigserial PRIMARY KEY,
  relationship_id      uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  day                  date NOT NULL,
  realized_pnl_usdc    numeric(38, 8) NOT NULL DEFAULT 0,
  fees_usdc            numeric(38, 8) NOT NULL DEFAULT 0,
  notional_traded_usdc numeric(38, 8) NOT NULL DEFAULT 0,
  updated_at           timestamptz NOT NULL DEFAULT now(),
  UNIQUE(relationship_id, day)
);

CREATE INDEX IF NOT EXISTS daily_risk_day_idx ON daily_risk(day);

-- ===================
-- TRIGGERS: updated_at
-- ===================

CREATE OR REPLACE FUNCTION set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
  NEW.updated_at = now();
  RETURN NEW;
END;
$$ LANGUAGE plpgsql;

DO $$ BEGIN
  CREATE TRIGGER copy_relationships_set_updated_at
  BEFORE UPDATE ON copy_relationships
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER orders_set_updated_at
  BEFORE UPDATE ON orders
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER markets_set_updated_at
  BEFORE UPDATE ON markets
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER daily_risk_set_updated_at
  BEFORE UPDATE ON daily_risk
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER positions_set_updated_at
  BEFORE UPDATE ON positions
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
