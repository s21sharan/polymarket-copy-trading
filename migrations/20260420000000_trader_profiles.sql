CREATE TABLE IF NOT EXISTS trader_profiles (
    id UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    proxy_wallet TEXT NOT NULL UNIQUE,
    username TEXT,
    profile_image TEXT,
    x_username TEXT,

    -- Leaderboard data
    leaderboard_rank INTEGER,
    category TEXT NOT NULL DEFAULT 'OVERALL',
    total_pnl NUMERIC NOT NULL DEFAULT 0,
    total_volume NUMERIC NOT NULL DEFAULT 0,

    -- Enriched metrics (from PolyVision or computed)
    roi NUMERIC,
    win_rate NUMERIC,
    sharpe_ratio NUMERIC,
    sortino_ratio NUMERIC,
    max_drawdown NUMERIC,
    copy_score NUMERIC,
    trade_count INTEGER,
    avg_trade_size NUMERIC,

    -- Activity tracking
    last_trade_at TIMESTAMPTZ,
    is_active BOOLEAN NOT NULL DEFAULT true,

    -- Metadata
    enriched_at TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS idx_trader_profiles_category ON trader_profiles(category);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_pnl ON trader_profiles(total_pnl DESC);
CREATE INDEX IF NOT EXISTS idx_trader_profiles_active ON trader_profiles(is_active) WHERE is_active = true;
CREATE INDEX IF NOT EXISTS idx_trader_profiles_last_trade ON trader_profiles(last_trade_at DESC NULLS LAST);
