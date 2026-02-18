# Troubleshooting: Trades Not Going Through

After clob_ws subscribes to tokens ("Refreshing subscription: 49 tokens"), use the logs below to see where the pipeline stops.

## 1. Run these log commands

```bash
# Execution engine: book cache + risk + order intents
docker compose logs execution_engine --tail=100

# Order router: receives intents, signs, submits to CLOB
docker compose logs order_router --tail=100

# Optional: signer (session key signing)
docker compose logs signer --tail=50
```

## 2. What to look for

### execution_engine

- **`Plan processed`** (new) – One line per rebalance plan with:
  - `targets_with_book` – How many targets had order book data.
  - `missing_book` – How many were skipped for "Book cache not found".
  - `resolved_skipped` – Skipped (WS resolved or very low liquidity < 20 USDC).
  - `liquidity_skipped` – Skipped because book liquidity was below the relationship's `min_liquidity_usdc` (not counted as risk reject).
  - `risk_rejected` – How many failed risk check (limits, session key, daily loss, etc.).
  - `intents_published` – How many order intents were sent to Redis.

  If **`intents_published` is 0**:
  - `missing_book` high → clob_ws may not have sent book updates yet, or subscription failed. Check clob_ws for "Re-subscribed to market channel for N tokens".
  - `liquidity_skipped` high → Books exist but liquidity < min_liquidity_usdc (e.g. expired or thin markets). Lower `min_liquidity_usdc` for testing or treat as expected skip.
  - `risk_rejected` high → Check relationship status (ACTIVE), session key validity, exposure/limit settings.

- **`Published order intent`** – Each line is one order intent sent to the order_router stream. If you see these, the next step is order_router.

### order_router

- **`Processing order intent`** – Order router received an intent and started processing.
- **`Order processed successfully`** – Order was signed and submitted to the CLOB (check `status` in the log).
- **`Failed to process order intent`** – Error (e.g. missing Magic session, signer error, CLOB reject). Read the `error` in the same line.

If you **never see** "Processing order intent":
- execution_engine is not publishing intents (see above), or
- order_router is not reading the stream (Redis/consumer group issue).

### signer

- Errors here mean session key decryption or signing failed (e.g. wrong `ENCRYPTION_KEY`, or key not found).

## 3. Common blockers

| Symptom | Likely cause |
|--------|---------------|
| `targets_with_book` = 0, `missing_book` = 40 | Book cache empty. Wait a bit after clob_ws "Re-subscribed to 49 tokens"; Polymarket may need a few seconds to send book updates. If it stays 0, check Redis and clob_ws subscription. |
| `liquidity_skipped` high | Book liquidity below relationship's `min_liquidity_usdc` (default 500). Common for expired or thin markets. These are skips, not risk rejections. |
| `risk_rejected` high | Relationship not ACTIVE, session key expired/revoked, or exposure/daily loss limits hit. Check DB and relationship/session key config. |
| `intents_published` > 0 but no "Processing order intent" | order_router not consuming stream. Check `execution.order_intent.v1` in Redis and order_router consumer group / startup errors. |
| "Processing order intent" then "Failed to process" | Read the error: Magic credentials, signer (ENCRYPTION_KEY, session key), or CLOB API (POLY_* / Magic API keys). |
| "Order processed successfully" with status Rejected | CLOB rejected the order (log includes error from CLOB). |

## 4. Quick checklist

- [ ] clob_ws: "Re-subscribed to market channel for N tokens" with N > 0.
- [ ] execution_engine: "Plan processed" with `targets_with_book` > 0 and `intents_published` > 0.
- [ ] order_router: "Processing order intent" then "Order processed successfully".
- [ ] .env: `ENCRYPTION_KEY` set (for signer); POLY_* or Magic API keys set if order_router uses them for CLOB.
