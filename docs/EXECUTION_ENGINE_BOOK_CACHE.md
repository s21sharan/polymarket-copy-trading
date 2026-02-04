# Execution Engine "Book cache not found" Logs

## What you're seeing

After you **activate** a copy relationship, the pipeline runs:

1. **Chain watcher** – Sees the leader’s on-chain position changes and writes **leader deltas** to Redis.
2. **Portfolio engine** – Reads those deltas, computes target positions for the follower, and publishes a **rebalance plan** (e.g. “target_count=40” = 40 markets to align with the leader).
3. **Execution engine** – Reads each rebalance plan and, for every target token, tries to:
   - Load **order book** data (best bid/ask, liquidity) from Redis (“book cache”),
   - Run risk checks,
   - Generate and publish **order intents** so the order router can place orders.

The logs you see mean:

| Log | Meaning |
|-----|--------|
| `chain_watcher: Processed leader delta ... token_id=... amount=...` | Leader’s position change was ingested. |
| `portfolio_engine: Computed rebalance plan ... target_count=40` | Follower’s target positions were computed (40 markets). |
| `portfolio_engine: Published rebalance plan` | That plan was written to Redis for the execution engine. |
| `execution_engine: Book cache not found, skipping target token_id=...` | For that token, there was **no order book data** in Redis, so the execution engine **skipped** that target (it cannot safely place an order without bid/ask and liquidity). |

So: **the system is working end-to-end (deltas → plan → execution attempt), but no orders are sent because the execution engine has no book data for those tokens.**

## Why "Book cache not found"?

Order book data comes from the **clob_ws** service. It:

- Connects to Polymarket’s CLOB WebSocket.
- **Subscribes** to a list of token IDs for the “market” channel.
- Receives book updates and writes them to Redis under keys like `book:{token_id}`.

Today, that list of token IDs is **not** the set of tokens the leader is trading. It’s computed by `get_active_tokens()` in clob_ws, which currently uses:

- Tokens that appear in **follower** positions (balance > 0) for active relationships, and  
- Tokens that appear in **open orders** (ACCEPTED / PARTIALLY_FILLED) for active relationships.

When you first activate a relationship:

- The **follower** has no positions and no open orders.
- The **leader** has many positions (e.g. 40 markets).
- So the rebalance plan has 40 target token IDs, but clob_ws has subscribed to **none** of them (or only a few). No book updates → no Redis cache for those tokens → execution engine skips every target with “Book cache not found”.

## What needs to change

For the execution engine to place orders on the leader’s markets, **clob_ws must subscribe to those markets’ token IDs**. So the “active tokens” list should include tokens that **leaders** in active copy relationships are trading (e.g. from `leader_deltas` or leader positions), not only follower positions and open orders. Once that’s done and clob_ws has had a moment to receive book updates and fill Redis, the execution engine will find the book cache and can generate order intents (subject to risk checks and the rest of the pipeline).

See the implementation in `services/clob_ws/src/main.rs` (`get_active_tokens`) and the execution engine consumer that skips when the book is missing in `services/execution_engine/src/consumer.rs`.

## Fix applied

`get_active_tokens()` was updated to include **tokens from leader deltas** for active copy relationships (from `leader_deltas.payload->'deltas'`), so clob_ws subscribes to the same markets the leader is trading. Follower positions and open orders are still included (with corrected joins).

**Note:** clob_ws fetches the token list when it (re)connects to the WebSocket. After you activate a relationship, if clob_ws was already running, it won’t see the new leader tokens until it reconnects (e.g. restart `clob_ws` or wait for a reconnect). Then it will subscribe to the leader’s tokens, receive book updates, and the execution engine should stop skipping those targets (subject to risk checks and the rest of the pipeline).
