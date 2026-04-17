-- Adds maker fee + neg_risk exchange routing metadata to markets.
--
-- Polymarket markets fall into two categories that affect how orders are built:
--   * neg_risk=true markets are matched on the NegRisk CTF Exchange contract
--     (0xC5d563A36AE78145C45a50134d48A1215220f80a) — the EIP-712 typed-data
--     `verifyingContract` must reflect that, or the CLOB responds
--     "invalid signature".
--   * maker_fee_base_points is the per-market maker fee; sending the wrong
--     value (e.g. the default 0 when the market charges 1000bps/10%) causes
--     "invalid fee rate" errors.
--
-- Defaults match the most common Polymarket market (regular exchange, 0 fee)
-- so existing rows remain valid until chain_watcher repopulates them.

ALTER TABLE markets
    ADD COLUMN IF NOT EXISTS neg_risk BOOLEAN NOT NULL DEFAULT FALSE,
    ADD COLUMN IF NOT EXISTS maker_fee_base_points INTEGER NOT NULL DEFAULT 0;
