# Mock Copy Trading – Why Follower Trades Might Not Copy the Leader

This doc explains how mock follower copy trading works and the most likely reasons trades don’t show up.

## Pipeline (mock and real)

1. **Leader trades on-chain** → CTF Exchange events on Polygon.
2. **Chain watcher** → Subscribes to logs for leaders in DB, writes `leader_deltas`, publishes to Redis `leader.delta.v1`.
3. **Portfolio engine** → Consumes deltas, loads ACTIVE relationships for that leader (including mock), computes target positions, publishes to Redis `portfolio.rebalance_plan.v1` and pushes token IDs to `clob_ws.subscribe_tokens`.
4. **CLOB WS** → Subscribes to order books for those tokens, fills Redis book cache.
5. **Execution engine** → Consumes plans, for each target: gets book from cache, runs risk checks, publishes to Redis `execution.order_intent.v1`.
6. **Order router** → Consumes intents; if `MOCK_TRADING_ENABLED=true` and relationship is mock, simulates order and publishes mock fills (no real CLOB).

Reconciler **does not** drive mock followers: it only runs for non-mock relationships (`is_mock = false`). So mock followers **only** get plans from **portfolio_engine** when **chain_watcher** has emitted a leader delta for their leader.

## Why mock follower might not copy

### 1. No leader deltas (most common)

- The leader you’re copying hasn’t had any **on-chain** position change since the chain watcher last processed blocks.
- Or the leader isn’t in the chain watcher’s leader cache (wrong leader ID, or leaders table not populated).
- Or RPC/WebSocket issues (Alchemy disconnects, catch-up behind).

**Check:** DB `leader_deltas` for that `leader_id`; Redis stream `leader.delta.v1` length. Chain watcher logs: “Refreshed leader cache”, “Retrieved last processed block”, catch-up progress.

### 2. Book cache empty when execution engine runs

Execution engine needs order books (from clob_ws) to price and size orders. Books are filled when clob_ws subscribes to tokens. Token IDs are pushed to `clob_ws.subscribe_tokens` when portfolio_engine publishes a plan, but:

- If **get_active_tokens** in clob_ws is very slow (e.g. 20+ seconds), the refresh loop blocks and the subscribe_tokens consumer can be delayed.
- Then execution_engine can run the plan **before** books for those tokens exist → it skips all targets (“Book not in cache after brief wait”) → **0 order intents** → order_router never sees anything.

**Check:** execution_engine logs: “Plan processed” with `targets_with_book`, `missing_book`, `risk_rejected`, `intents_published`. If `targets_with_book = 0` and `missing_book > 0`, books weren’t ready in time.

**Mitigation:** Order of ops: execution_engine pushes the plan’s token_ids to `clob_ws.subscribe_tokens` as soon as it receives a plan (so clob_ws subscribes before we look for books), then polls for books with short retries (0, 50, 150, 300 ms). No fixed delay. Speed up `get_active_tokens` (pruning, limits, or indexes) so clob_ws isn’t blocked during refresh.

### 3. Risk check rejecting (session key, exposure, daily loss)

Execution engine runs risk checks (relationship ACTIVE, session key valid, exposure and daily loss limits). For mock we now treat **session key as valid** for mock relationships so DB/signer quirks don’t reject. Remaining rejections: exposure over limit, daily loss over limit, or relationship not ACTIVE.

**Check:** execution_engine logs: “Risk check rejected, skipping target” with `reason`. “Plan processed” with `risk_rejected > 0`.

### 4. Order router not in mock mode

Mock stack must run with **MOCK_TRADING_ENABLED=true** (e.g. `docker-compose.mock.yml` sets it). If not set, order_router will try real signing/CLOB and can fail for mock accounts.

**Check:** order_router env has `MOCK_TRADING_ENABLED=true`. Logs: “Processing MOCK order intent (skipping signing and CLOB)” when a mock intent is processed.

## Quick verification

1. **Confirm leader and relationship**
   - Leader exists in `leaders` and is being watched (chain_watcher “Refreshed leader cache count=…”).
   - Copy relationship exists, `status = 'ACTIVE'`, follower wallet `is_mock = true`.

2. **Confirm deltas and plans**
   - After a leader trade, check `leader_deltas` for new rows for that leader.
   - Check Redis: `XLEN leader.delta.v1`, `XLEN portfolio.rebalance_plan.v1`, `XLEN execution.order_intent.v1`.

3. **Confirm execution_engine output**
   - Log line “Plan processed” with `intents_published > 0`. If 0, look at `targets_with_book` vs `missing_book` and `risk_rejected`.

4. **Confirm order_router**
   - Log “Processing MOCK order intent” and “Published mock fill chunk” (or similar) for mock intents.

## Summary

Most often mock doesn’t copy because: **(1)** no new leader deltas (leader didn’t trade or chain watcher not seeing them), or **(2)** execution_engine sees no books (clob_ws slow or subscribe_tokens delayed) and skips every target. Check execution_engine “Plan processed” and chain_watcher/Redis to see which case you’re in.
