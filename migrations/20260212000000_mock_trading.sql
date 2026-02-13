-- Mock Trading Platform: database schema changes
-- Adds support for mock accounts with simulated balances and configurable fill simulation.

-- 1a. Add is_mock flag to wallets table
ALTER TABLE wallets ADD COLUMN is_mock boolean NOT NULL DEFAULT false;
CREATE INDEX wallets_is_mock_idx ON wallets (is_mock) WHERE is_mock = true;

-- 1b. Mock USDC balances (only used for mock wallets)
CREATE TABLE mock_balances (
    id bigserial PRIMARY KEY,
    wallet_id uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
    usdc_balance numeric(38, 8) NOT NULL DEFAULT 0,
    initial_balance numeric(38, 8) NOT NULL DEFAULT 0,
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE(wallet_id)
);
CREATE TRIGGER mock_balances_set_updated_at
    BEFORE UPDATE ON mock_balances
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- 1c. Singleton simulation config (admin-tunable)
CREATE TABLE mock_simulation_config (
    id int PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    base_slippage_bps int NOT NULL DEFAULT 10,
    impact_per_1000_usdc_bps int NOT NULL DEFAULT 5,
    liquidity_depth_usdc numeric(38, 8) NOT NULL DEFAULT 10000,
    min_fill_delay_ms int NOT NULL DEFAULT 200,
    max_fill_delay_ms int NOT NULL DEFAULT 2000,
    min_chunks int NOT NULL DEFAULT 1,
    max_chunks int NOT NULL DEFAULT 5,
    fee_rate_bps int NOT NULL DEFAULT 0,
    updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE TRIGGER mock_simulation_config_set_updated_at
    BEFORE UPDATE ON mock_simulation_config
    FOR EACH ROW EXECUTE FUNCTION set_updated_at();

-- Seed default config row
INSERT INTO mock_simulation_config DEFAULT VALUES;
