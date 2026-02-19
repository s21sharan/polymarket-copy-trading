# Book cache debug: why "missing_book" stays high

If execution_engine keeps logging `missing_book=135` (or similar) even after clob_ws has been up for many minutes, the startup delay alone will not fix it. Possible causes:

## 1. Redis key mismatch

Execution_engine looks up `book:{token_id}` (plan’s target token_id). Clob_ws writes `book:{asset_id}` (Polymarket WS). They must match.

- Both sides now **trim** token_id/asset_id when building the key (whitespace normalized).
- If one side ever produced a different string (e.g. number formatting), keys would differ.

**Check:** In Redis, list keys and compare with a plan token_id:

```bash
# Count book keys
redis-cli KEYS 'book:*' | wc -l

# Sample a key (no "book:" prefix in output if you use SCAN; with KEYS you see full key)
redis-cli KEYS 'book:*' | head -3

# Compare with a token_id from a plan (e.g. from execution_engine log or DB rebalance_plans)
# Key in Redis should be exactly: book:<that token_id>
```

If you see keys like `book:1.14e77` or different from the plan’s token_id string, we have a format mismatch and need canonical token_id handling on both sides.

## 2. Books never written (not subscribed or no updates)

Clob_ws only writes a key when it receives a book (or price_change) update for that asset_id. So either:

- We’re not subscribed to those tokens, or
- Polymarket isn’t sending updates for them.

**Check:** If `redis-cli KEYS 'book:*'` returns 0 or very few keys after 10 minutes, then either:

- `get_active_tokens` is slow and we subscribed late; or
- On-demand subscribe is only adding a few tokens (“added=1” means most plan tokens were already in the list, so we only sent 1 new subscribe); or
- Polymarket isn’t sending book/price_change for those assets.

**On-demand “added=1”:** When execution_engine pushes 135 token_ids, clob_ws filters to tokens not already in `subscribed_tokens`. If 134 of 135 were already in the initial 292 from `get_active_tokens`, we only call `subscribe_market` for 1 new token. So we *are* subscribed to all 135 (134 from startup, 1 new). If Redis still has no books for them, the problem is likely key format or Polymarket not sending.

## 3. Same Redis?

Confirm execution_engine and clob_ws use the same Redis (same `REDIS_URL`). Different instances would explain “we write books but execution_engine never sees them.”

---

**Summary:** A startup delay helps the *first* plan get a few more books in time. It does **not** fix “still missing 135 after 10 minutes.” For that, verify: (1) Redis has many `book:*` keys, (2) one of those keys matches a plan token_id (after trim), (3) both services use the same Redis.
