# Logs & Pipeline Inspection Summary

**Date:** 2026-02-18 (after mock stack restart ~1 min)

## 1. Service status (all up)

| Service           | Status   | Notes                          |
|-------------------|----------|---------------------------------|
| chain_watcher     | Up       | Processing leader deltas        |
| portfolio_engine  | Up       | Consumer loop running           |
| execution_engine  | Up       | Consumer loop running           |
| order_router      | Up       | Intent + fill consumers running |
| clob_ws           | Up       | WS connected, 155 tokens sub'd  |
| reconciler        | Up       | Scheduler running               |
| api               | Up (healthy) | -                            |
| redis-mock        | Up (healthy) | -                            |

---

## 2. Redis stream state

| Stream                      | Length | Pending (consumer)        | Lag |
|----------------------------|--------|---------------------------|-----|
| leader.delta.v1            | 512    | 2 (portfolio_engine_cg)   | 0   |
| portfolio.rebalance_plan.v1| 670    | 1 (execution_engine_cg)   | 0   |
| execution.order_intent.v1  | 106    | 0 (order_router_cg)       | -   |
| execution.fill_event.v1    | 132    | 0 (order_router_cg)       | -   |

- **Lag 0** on delta and plan streams: consumers are caught up; no messages waiting.
- **2 pending** on leader.delta.v1: two delta messages were read by portfolio_engine but not ACKed (e.g. from a previous run).
- **1 pending** on portfolio.rebalance_plan.v1: one plan read by execution_engine but not ACKed.

---

## 3. Log findings by service

### chain_watcher
- Started, connected to Polygon RPC (Alchemy), leader cache = 2.
- Ran catch-up (blocks 83161624–83161667).
- **Processed leader delta** x4 for leader `5a2f1c90-5869-410f-8cdb-61649d33423a` (two tokens, multiple events).
- No ERROR/WARN in last 300 lines.

### portfolio_engine
- Started, consumer groups ready, consumer loop started.
- **No "Published rebalance plan"** in last 300 lines (only startup logs).
- So since this restart it has either: (a) not received new deltas (caught up, lag 0), or (b) received and skipped (e.g. no active relationships, duplicate plan, or no targets). Most likely (a): no new deltas after the 4 from catch-up were already consumed in a previous run.

### execution_engine
- Started, consumer groups ready, consumer loop started.
- **No "Plan processed" or "Published order intent"** in last 300 lines.
- Same conclusion: either no new plans since restart, or plans were already consumed earlier.

### order_router
- Started, both consumers (order intents + fill events) running.
- **No "Processing MOCK order intent", "Order processed successfully", or "Fill event processed successfully"** in last 1000 lines.
- Pending = 0 on both streams, so no backlog; just no new intents/fills since restart.

### clob_ws
- Connected to CLOB WebSocket and DB.
- **Slow query:** `get_active_tokens` took **~18.8 s** (alert threshold 1 s).
- Subscribed to **155 tokens** (from leader_deltas + follower positions + open orders).
- Server sent `NO NEW ASSETS` (warning, ignored).
- **Action:** The slow `get_active_tokens` query should be optimized (indexes / query shape); see migrations for `get_active_tokens` and consider limiting or batching the leader_deltas branch.

### reconciler
- Started, startup resync ran.
- **Drift check: "active relationships count=0"** — by design the reconciler only considers **non-mock** relationships (`w.is_mock = false`). In a mock-only stack this is expected; no drift checks run for mock followers.

---

## 4. Pipeline flow (current picture)

1. **chain_watcher** is emitting leader deltas (leader `5a2f1c90-...`).
2. **portfolio_engine** has read 514 deltas (lag 0); no new deltas are waiting, so no new plans are being published in this window.
3. **execution_engine** has read 670 plans (lag 0); no new plans in this window.
4. **order_router** has 0 pending intents and 0 pending fill events; no new activity in logs.
5. **clob_ws** is subscribed to 155 tokens but is slowed by the 18.7 s `get_active_tokens` run on connect/refresh.

So **since this restart** the pipeline is effectively idle: no new deltas after the catch-up batch (those were already past the consumer’s last-delivered-id). New activity will appear when the leader trades again and new deltas are written to `leader.delta.v1`.

---

## 5. Issues to address

| Issue | Where | Recommendation |
|-------|--------|----------------|
| **Slow get_active_tokens (~18.7 s)** | clob_ws | Optimize query / indexes; consider limiting leader_deltas (e.g. recent N) or batching; ensure performance migrations are applied. |
| **2 pending deltas, 1 pending plan** | Redis CG | Optional: claim and re-process or ACK to clear; or leave for next run. Not blocking if lag is 0. |
| **No "Published rebalance plan" in logs** | portfolio_engine | Expected if no new deltas since restart. Enable `RUST_LOG=portfolio_engine=debug` to confirm "No active relationships" / "Found active relationships" / "Plan already exists" when new deltas arrive. |

---

## 6. Quick checks when leader trades again

1. **chain_watcher:** `Processed leader delta` with the leader id you follow.
2. **portfolio_engine:** `Published rebalance plan` (or debug: "Found active relationships", "No targets after scaling", etc.).
3. **execution_engine:** `Plan processed` with `targets_with_book`, `intents_published`; then `Published order intent`.
4. **order_router:** `Processing MOCK order intent` then `Fill event processed successfully` (and optionally `Updated mock USDC balance`).
5. **DB:** Run `scripts/inspect_mock_positions.sh` (with `DATABASE_URL` set) to see mock follower positions and recent orders.

---

## 7. Inspect mock DB state (manual)

With `DATABASE_URL` set (e.g. from `.env`):

```bash
./scripts/inspect_mock_positions.sh
```

This prints: ACTIVE mock copy relationships, follower positions (mock wallets, balance > 0), recent orders for mock relationships, and leader ids that have deltas.
