-- Migration: Whale trade archive
--
-- Stores whale trades captured from the Polymarket Data API `/trades`
-- endpoint so we can query history beyond the ~2-minute API window,
-- track filter context, and audit what was captured when.

CREATE TABLE IF NOT EXISTS whale_trades (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),

    -- Trade identifiers (from Polymarket)
    tx_hash         text,
    trader_address  text NOT NULL,
    trader_name     text,
    asset           text,            -- CLOB token ID
    condition_id    text,

    -- Trade details
    side            text,            -- BUY | SELL
    size            numeric,
    price           numeric,
    usdc_value      numeric NOT NULL, -- size * price (captured at write time)
    outcome         text,
    outcome_index   int,

    -- Market metadata
    market_question text,
    market_slug     text,
    market_icon     text,
    event_slug      text,

    -- Timestamps
    trade_timestamp bigint      NOT NULL,
    captured_at     timestamptz NOT NULL DEFAULT now(),

    -- Capture context — what filter the trade matched when saved
    min_usdc_filter numeric NOT NULL,
    source          text    NOT NULL DEFAULT 'data_api_polling',

    -- Dedupe: same tx + same trader + same asset = same trade
    UNIQUE (tx_hash, trader_address, asset)
);

CREATE INDEX IF NOT EXISTS idx_whale_trades_timestamp
    ON whale_trades (trade_timestamp DESC);

CREATE INDEX IF NOT EXISTS idx_whale_trades_trader
    ON whale_trades (trader_address);

CREATE INDEX IF NOT EXISTS idx_whale_trades_usdc_value
    ON whale_trades (usdc_value DESC);

CREATE INDEX IF NOT EXISTS idx_whale_trades_captured_at
    ON whale_trades (captured_at DESC);

COMMENT ON TABLE whale_trades IS
    'Archive of whale trades captured from the Polymarket Data API /trades endpoint, with the filter threshold that captured each trade.';
COMMENT ON COLUMN whale_trades.min_usdc_filter IS
    'Filter threshold (min USDC) at capture time — lets us know what filter matched this trade.';
COMMENT ON COLUMN whale_trades.source IS
    'Where the trade was captured from (e.g. data_api_polling, clob_ws_trade).';
