-- Ensure all market_tokens have decimals = 6 (Polymarket/USDC standard).
-- Execution engine computes exposure as balance_raw / 10^decimals * price; if decimals was 0,
-- exposure was inflated and risk checks rejected all orders.
UPDATE market_tokens
SET decimals = 6
WHERE decimals = 0 OR decimals IS NULL;
