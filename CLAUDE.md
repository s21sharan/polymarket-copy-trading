# CLAUDE.md

Guidance for Claude Code (claude.ai/code) when working with this repository.

## Quick Commands

```bash
cargo build                         # Build all crates/services
cargo build -p <name>               # Build a specific crate/service
cargo test --workspace              # Run all tests
cargo test -p <name>                # Test a specific crate
cargo check                         # Fast type-check without building
cargo fmt && cargo clippy           # Format + lint

# Docker stacks (see "Docker Stacks" below)
docker-compose up -d                # Real stack (Polymarket CLOB)
docker-compose -f docker-compose.mock.yml up -d   # Mock stack
docker-compose build <service> && docker-compose up -d <service>   # After code changes
```

---

## Architecture

Polymarket copy trading system. Mirrors a leader's on-chain positions to followers via session keys for **always-on, non-custodial offline trading**.

### Pipeline (Leader Trade → Follower Order)

```
Leader trade (on-chain)
    ↓
chain_watcher    polls Polymarket Data API every 5s → LeaderDeltaV1
    ↓ leader.delta.v1
portfolio_engine computes proportional target positions → RebalancePlanV1
    ↓ portfolio.rebalance_plan.v1
execution_engine risk checks + book cache lookup → OrderIntentV1
    ↓ execution.order_intent.v1
order_router     signs via signer → submits to CLOB REST
    ↓
Polymarket CLOB
    ↓ fills
clob_ws          WebSocket order book + fill events → execution.fill_event.v1
    ↓
order_router     fill_processor → updates positions, orders
```

### Whale Discovery Pipeline (Global)

```
Polymarket Data API /trades (global feed, ~1000 trades/30s)
    ↓
api::discover_handlers   /discover/recent-trades → filter by min_usdc
    ↓                    (also persists to whale_trades table)
Frontend Discover page   ← /discover/saved-trades for historical archive
```

### Leaderboard / Trader Discovery Pipeline

```
Polymarket Leaderboard API (/v1/leaderboard per category)
    ↓ fetch OVERALL(600) + POLITICS/SPORTS/CRYPTO/ECONOMICS/CULTURE/TECH(150 each)
leaderboard_fetcher  deduplicates by wallet, tags primary_category, filters pnl > 0
    ↓ upsert to trader_profiles
PolyVision API       /v1/score/{wallet} → copy_score, tier, red_flags, recommendation
    ↓                /v1/analyze/{wallet}?mode=quick → ROI, sortino, max_drawdown, track_record_days
leaderboard_db       update_trader_enrichment + refresh_copiers_counts from copy_relationships
    ↓
GET /leaderboard     ?category=CRYPTO&sort_by=roi&limit=50 → frontend Leaders page
```

### Workspace

**Shared Crates** (`crates/`):

| Crate | Purpose |
|-------|---------|
| `contracts` | ERC-1155 ABI, event parsing, address types |
| `chain` | Polygon RPC client, block/log fetching |
| `clob` | Polymarket CLOB client traits, message types (`WsTradeEvent::notional_value()` available but ignored by clob_ws) |
| `portfolio` | Position types, delta calc, proportional scaling |
| `risk` | Exposure caps, daily loss limits |
| `signing` | Session key types, policy validation, EIP-712 signing |

**Services** (`services/`):

| Service | Role |
|---------|------|
| `api` | Axum REST API — leaders, relationships, whale discovery, trader profiles |
| `chain_watcher` | Polls Polymarket Data API per leader, emits LeaderDeltaV1 |
| `portfolio_engine` | Consumes deltas, computes RebalancePlanV1 |
| `execution_engine` | Risk checks + book cache → OrderIntentV1 |
| `order_router` | Signs orders, submits to CLOB, handles fills, partial-fill retry |
| `signer` | HTTP service for session key signing (`/keys/:id/sign`, `/keys/:id/validate`) |
| `clob_ws` | WebSocket client: order books + user fill events |
| `reconciler` | Periodic drift correction, missed log recovery |

### Redis Streams

| Stream | Producer → Consumer | Purpose |
|--------|---------------------|---------|
| `leader.delta.v1` | chain_watcher → portfolio_engine | Leader position changes |
| `portfolio.rebalance_plan.v1` | portfolio_engine → execution_engine | Target positions |
| `execution.order_intent.v1` | execution_engine → order_router | Order requests |
| `execution.order_submit_result.v1` | order_router → (archive) | Order results |
| `execution.fill_event.v1` | clob_ws + mock_sim → order_router | Fill confirmations |
| `clob_ws.subscribe_tokens` | portfolio_engine + execution_engine → clob_ws | Request book subscription |
| `system.alert.v1` | any → DLQ | Alerts |

### Database

Supabase Postgres via sqlx. **Use port 5432 (session pooler) + `statement_cache_capacity(0)` for PgBouncer compat.** Port 6543 (txn pooler) causes "prepared statement already exists" errors.

Key tables: `users`, `wallets`, `leaders`, `copy_relationships`, `session_keys`, `positions`, `orders`, `fills`, `rebalance_plans`, `leader_deltas`, `daily_risk`, `markets` (includes `neg_risk` + `maker_fee_base_points` — used by order_router to build valid EIP-712 orders), `market_tokens`, `whale_trades`, `trader_profiles`.

---

## Polymarket External APIs

Free Polymarket APIs (no auth):

| API | Base URL | Used By | Purpose |
|-----|----------|---------|---------|
| Data API | `data-api.polymarket.com` | chain_watcher, api | Trade history, positions, global trades, leaderboard |
| CLOB REST | `clob.polymarket.com` | order_router | Order submission |
| CLOB WebSocket | `wss://ws-subscriptions-clob.polymarket.com/ws/market` | clob_ws | Order book, trades, fills |
| Gamma API | `gamma-api.polymarket.com` | chain_watcher | Market metadata (question, condition ID) |

Authenticated third-party:

| API | Base URL | Used By | Purpose |
|-----|----------|---------|---------|
| PolyVision | `api.polyvisionx.com` | leaderboard_fetcher | Trader scoring, enrichment (score, tier, red_flags, ROI, sharpe) |

**PolyVision auth**: Bearer token via `POLYVISION_API_KEY` env var. Trial tier (~10 req/min rate limit, 6h cache). Key endpoints: `/v1/score/{wallet}` (compact), `/v1/analyze/{wallet}?mode=quick` (full). `/v1/analyze` only called for traders with score >= 5 to conserve quota.

**Global trades endpoint** (used by discover): `GET data-api.polymarket.com/trades?limit=1000&offset=N`
- Max offset 3000 → ~4000 trades reachable (~2 min rolling window)
- USDC value = `size * price` (no `usdcSize` field); filter client-side
- Returns: `proxyWallet`, `size`, `price`, `title`, `name`, `pseudonym`, `outcome`, `transactionHash`

---

## API Routes (services/api)

**Discover / Whales:**
- `GET /discover/recent-trades?min_usdc=N&limit=N` — Live feed; also persists to `whale_trades`
- `GET /discover/saved-trades?min_usdc=N&since_timestamp=N&trader_address=X&limit=N` — DB archive (beyond 2-min window)
- `GET /discover/trader/:address/profile` — PnL, win rate, positions, trade history

**Leaders:**
- `GET /leaders`
- `POST /leaders/by-address`
- `GET /leaders/:id/deltas`
- `GET /leaders/:id/quality` — HFT detection

**Leaderboard (trader discovery):**
- `GET /leaderboard?category=CRYPTO&sort_by=roi&min_pnl=1000&limit=50&offset=0` — Paginated, filtered, sorted trader profiles
  - `category`: OVERALL (all), POLITICS, SPORTS, CRYPTO, ECONOMICS, CULTURE, TECH
  - `sort_by`: pnl, roi, win_rate, sharpe, copy_score, copiers, trade_count (default: pnl)
- `POST /leaderboard/sync` — Background job: fetch Polymarket leaderboard across all categories, enrich via PolyVision, store in `trader_profiles`

**Copy relationships:**
- `POST /copy` | `GET /copy?follower_wallet=X` | `PATCH /copy/:id` | `DELETE /copy/:id`
- `POST /copy/:id/activate` | `POST /copy/:id/pause` | `GET /copy/:id/status`

**Session keys:**
- `POST /session-keys` | `POST /session-keys/approve` | `POST /session-keys/withdraw`

**Testing:**
- `POST /test/order` — Inject order intent directly into Redis (bypasses leader flow)

---

## Docker Stacks

Two separate compose files — **never mix** (they use different Redis, different ports).

| Stack | Compose file | API port | Redis port | Mode |
|-------|--------------|----------|------------|------|
| Real | `docker-compose.yml` | 3001 | 6379 | Submits to Polymarket CLOB |
| Mock | `docker-compose.mock.yml` | 3002 | 6380 | `MOCK_TRADING_ENABLED=true`, simulates fills |

```bash
# Start
docker-compose up -d                                # real
docker-compose -f docker-compose.mock.yml up -d     # mock

# Rebuild after code changes (images don't auto-rebuild!)
docker-compose build <service> && docker-compose up -d <service>

# Frontend points to API via NEXT_PUBLIC_API_URL in frontend/.env.local
```

**Mock vs real code differences:**
- Execution engine: identical binary. Mock relationships bypass session-key validity check via DB `is_mock` flag.
- Order router: `MOCK_TRADING_ENABLED=true` spawns `mock_fill_simulator` (chunks 1–5 fills over 200–2000ms with simulated slippage). Real stack signs + submits to CLOB, retries partial fills on expiry.
- Fill processor: same code for both.

---

## Key Algorithms

**Proportional scaling** (portfolio_engine):
```
scale = follower_allocation / leader_reference_bankroll
target_position[i] = scale * leader_position[i]
desired_delta[i]   = target_position[i] - current_follower_position[i]
```

**Risk checks** (execution_engine):
- Relationship must be ACTIVE
- Session key valid + not expired (bypassed for `is_mock` wallets)
- Per-market exposure < `max_per_market_usdc`
- Total exposure < `max_total_exposure_usdc`
- Daily realized PnL > `-max_daily_loss_usdc`
- Book must have non-zero liquidity on relevant side

---

## Pipeline Resilience Patterns

Recurring gotchas and how the pipeline handles them:

- **Idempotent deltas**: `leader_deltas` has UNIQUE on `(tx_hash, token_id)` (Data API) or `(tx_hash, log_index)` (legacy). Re-fetch is safe.
- **DB + Redis write atomicity**: Neither service persists to DB *and* publishes to Redis atomically. Fix pattern: on Redis publish failure, **roll back the DB row** so redelivery retries cleanly (no duplicate output downstream, no silent data loss). Applied in `chain_watcher::watcher` and `portfolio_engine::consumer`.
- **Cursor advance**: chain_watcher advances `latest_ts` immediately after DB persist (not after all downstream ops). Transient Redis failures don't stick the cursor.
- **Zero-intent plans**: execution_engine returns `PlanUnprocessed` error when no intents emitted AND books were missing — plan is retried instead of ACKed. If all skips were legitimate (resolved / low-liquidity / risk-rejected), plan is ACKed normally.
- **Stale book refresh**: On `BookStale` error, execution_engine pushes token to `clob_ws.subscribe_tokens` to force a fresh WS update (low-volume markets won't push spontaneously).
- **Clock skew tolerance**: Books up to 500ms "in the future" are accepted (NTP / Docker host clock drift).
- **Order state on duplicate key**: order_router queries `orders.status` before treating duplicate as idempotent success. If status = `CREATED`, retries signing; if processed, returns the existing state. Prevents orders stuck in CREATED after mid-flight signing failures.
- **Partial fill retry ordering**: Original order is marked `EXPIRED` **before** the retry intent is published to Redis. Prevents duplicate retry intents if the service crashes between the two ops.
- **Permanent-error ACK in order_router** (`main.rs: is_permanent_order_error`): `InvalidOrder`, `MissingField`, any `Signing` error (corrupt/expired/revoked key), and CLOB 4xx responses are ACK'd instead of retried. Only network/DB/Redis/5xx are retried. Without this, one corrupt session key or malformed market would block the entire intent queue.
- **Tick-size rounding in execution_engine** (`order_intent_generator.rs: round_to_tick`): limit prices snap to 0.01 ticks — ceil for BUY, floor for SELL — to stay marketable. Polymarket's CLOB rejects off-tick prices with "breaks minimum tick size rule".
- **Market-aware order building** (`order_router::typed_data_builder::MarketOrderParams`): order_router looks up `neg_risk` + `maker_fee_base_points` from `markets` before signing. `neg_risk=true` swaps `verifyingContract` to NegRisk CTF Exchange (wrong contract → "invalid signature"). Fee must match `markets.maker_fee_base_points` or CLOB returns "invalid fee rate".
- **Gas estimation for session-key on-chain txs** (`api::onchain_tx::send_tx_full`): always calls `eth_estimateGas` and applies a 25% buffer (caller's passed `gas_limit` acts as floor). Hardcoded 60k was fine for native transfers but reverted on USDC.e approves (proxy contract delegatecall adds overhead).

---

## Notes / Conventions

- `./scripts` is a personal sandbox — not part of the build.
- Latency target: observed delta → submitted order < 1.5s p95.
- Orders use **FAK** (Fill-and-Kill), 1500ms expiry; `expiration=0` in the EIP-712 message (GTC shape) because Polymarket treats client-side expiry separately.
- chain_watcher catchup window: last saved cursor, or `INITIAL_LOOKBACK_SECS` (default 1h) if no cursor.
- `clob_ws` receives ALL public `WsTradeEvent`s but currently ignores them (`handler.rs:56-60`). `notional_value()` exists for future real-time whale stream.
- **Frontend SessionKeyModule**: Enabled via Safe Protocol Kit (ethers v6) in `frontend/lib/safeEnableModule.ts`. Rest of frontend uses ethers v5; v6 is dynamic-imported only when module is enabled.
- **Gas tank**: `GAS_TANK_PRIVATE_KEY` funds new session keys with 0.1 POL on first use (`api::onchain_tx::ensure_gas`). Keep ~1 POL on the derived address; each new session key costs one drip.
- **Polymarket exchange contracts**: regular CTF Exchange `0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E`; NegRisk CTF Exchange `0xC5d563A36AE78145C45a50134d48A1215220f80a`. Both are pre-approved by session keys during `/session-keys/approve`.
- **Frontend shared files**: `frontend/lib/api.ts` is imported by 10+ components. NEVER rewrite it — only append new exports at the end. Same applies to `frontend/styles/globals.css`. Use `git checkout main -- <file>` to restore if accidentally overwritten.

## Known Gotchas

- **Stale Docker images don't auto-rebuild.** Always `docker-compose build <service>` after code changes.
- **Polymarket Data API `/trades`** has no server-side size filter; max offset 3000 (~2-min window).
- **Config tests** that modify env vars use a `static ENV_MUTEX: Mutex<()>` to serialize.
- **clob_ws Redis tests** marked `#[ignore]` — they expect Redis on 6379 but mock runs it on 6380.
- **`BOOK_STALE_MS` default is 1200ms** in code — too tight for low-volume markets. Real stack sets `BOOK_STALE_MS=3600000` (1h) in `docker-compose.yml`; mock does the same. Without it, books fail the staleness check silently (log is DEBUG) and `intents_published=0` with no skip counter explaining why.
- **Silent execution_engine skips**: If `targets_with_book > 0` but `intents_published = 0` and all skip counters (resolved/liquidity/risk) are zero, the cause is a `BookStale` or `generate_order_intent` error that only logs at DEBUG. Bump `RUST_LOG=debug` on execution_engine to see.
- **Copy relationship defaults too strict for small allocations**: `min_liquidity_usdc` defaults to $500 via `services/api/src/handlers.rs:244`, but `PATCH /copy/:id` doesn't expose this field — if you need to change it, go via DB. Scale it to allocation size (e.g. $10 for a $9 bankroll).
- **RPC replication race on Alchemy**: after `wait_for_tx` returns success, a subsequent `eth_sendRawTransaction` can be routed to a slightly-lagging Alchemy backend node that sees the prior tx as not-yet-applied. Retrying once after a short sleep resolves it.
- **Polymarket leaderboard `rank` is a string**: The `/v1/leaderboard` API returns `"rank": "1"` (string), not `"rank": 1` (int). Custom serde deserializer in `leaderboard_fetcher.rs` handles this.
- **PolyVision rate limits**: Trial tier allows ~10 req/min. `leaderboard_fetcher` uses concurrency=1, 3s delay, retry on 429. Enriching 948 traders takes ~48 min.
- **`frontend/lib/api.ts` is shared by many components**: Never fully rewrite this file — `RelationshipSetup`, `RelationshipsList`, `SessionKeyManager`, `OrderHistory`, etc. all import from it. Only append new types/functions at the end.

---

## Session History

Older entries are terse — the code is the source of truth; this is just index / "why".

- **2026-01-05** — Phase 0: 6 shared crates (`contracts`, `chain`, `portfolio`, `clob`, `risk`, `signing`). 341 tests.
- **2026-01-06** — +78 tests (risk:30, signing:43). Fixed clob_ws env race + float-precision bug (Decimals via string parse).
- **2026-01-10** — Reconciler phases 1–7 (136 tests). DB pooler: port 5432 + URL-encoded password.
- **2026-01-22** — Frontend Leader tab. `statement_cache_capacity(0)` across all services. Signer → standalone HTTP. `CATCHUP_BATCH_SIZE=9` for Alchemy free tier.
- **2026-02-08** — Dashboard/onboarding/DepositModal. `POST /test/order` bypasses leader flow.
- **2026-04-01** — Mock stack green. Fixed fill_processor column, chain_watcher WS URL, reconciler fallback. `cargo test --workspace` clean.
- **2026-04-02** — chain_watcher populates `markets`/`market_tokens` via Gamma API. Frontend shows `market_question` not token IDs.
- **2026-04-13** — Whale discovery via Polymarket global `/trades` endpoint. Discover page + `TraderProfileModal`.
- **2026-04-15** — Pipeline audit (8 silent-drop bugs): `PlanUnprocessed` for zero-intent plans, rollback DB on Redis publish fail, cursor advance on persist, duplicate-key order status recheck, stale-book refresh push, 500ms clock-skew tolerance, zero-liquidity reject, EXPIRED-before-retry ordering. Added `whale_trades` table + `/discover/saved-trades`.

### 2026-04-17 — End-to-End Trade Flow Debug + CLOB Compatibility

Debugged live Polymarket trade flow end-to-end for the first time and found/fixed a cascade of CLOB-compat bugs. **Code changes:**

- **Gas estimation for session-key txs** (`services/api/src/onchain_tx.rs`): `send_tx_full` now calls `eth_estimateGas` + 25% buffer (caller's `gas_limit` is floor). Hardcoded 60k gas was reverting on USDC.e `approve()` because the proxy's delegatecall to `0xdd9185...` exhausted the inner frame. Affects `approve_exchanges` and future contract calls.
- **Permanent-error ACK in order_router** (`services/order_router/src/main.rs`): extracted `is_permanent_order_error()` — ACKs `InvalidOrder`, `MissingField`, any `Signing` error, and CLOB 4xx. Before this, a single corrupt session key (relationship `b82f5d98`) looped forever on decryption failure and blocked all other users' intents.
- **Tick-size rounding** (`services/execution_engine/src/order_intent_generator.rs`): new `round_to_tick(price, 0.01, side)` — ceil for BUY, floor for SELL — applied after slippage. Fixes "breaks minimum tick size rule: 0.01" CLOB rejection.
- **`BOOK_STALE_MS=3600000`** (`docker-compose.yml`): real stack now matches mock. The 1200ms code default caused silent skips on low-volume markets (only DEBUG log).
- **Per-market exchange + fee** (migration `20260417000000_market_fees_neg_risk.sql`, `chain_watcher::polymarket_api`, `order_router::typed_data_builder::MarketOrderParams`): `markets` table gained `neg_risk BOOLEAN` + `maker_fee_base_points INTEGER`. chain_watcher fetches both from CLOB `/markets/{id}` (falls back to Gamma for `negRisk`, re-hits CLOB for fee). order_router loads via `get_market_meta_by_token()` and passes into `build_typed_data_for_order`, which picks `NEG_RISK_EXCHANGE_ADDRESS` as `verifyingContract` when `neg_risk=true` and embeds the real fee in `feeRateBps`. Fixes "invalid signature" on neg_risk markets and "invalid fee rate" on fee-bearing markets (e.g. WTI @ 1000bps).
- **Backfill**: 241 existing `markets` rows updated with live CLOB metadata.
- **Full ERC-1155 CTF approvals** (`services/api/src/onchain_tx.rs`): `approve_exchanges()` now also calls `setApprovalForAll` on the CTF contract (`0x4d97...`) for all three settlement contracts (CTF Exchange, NegRisk Exchange, NegRisk Adapter). Without the token-side approval, SELL orders were rejected by CLOB with "allowance: 0" referring to the outcome token amount.
- **NegRisk Adapter approval** (`services/api/src/onchain_tx.rs`): new constant `NEG_RISK_ADAPTER = 0xd91E80cF2E7be2e162c6513ceD06f1dD0dA35296`. Added to USDC.e approval loop. Polymarket's NegRisk exchange routes settlement through this adapter — without USDC.e approval to it, BUY orders on negRisk markets fail with "allowance: 0 -> spender: 0xd91E80...".
- **Tick-safe `calculate_amounts`** (`services/order_router/src/typed_data_builder.rs`): `takerAmount` snapped to multiples of `10_000` (= 1e6 / 100 ticks) and `makerAmount` derived via exact integer math (`price_in_ticks * taker / 100`). Previous truncation of `size * price * 1e6` gave off-tick ratios (e.g. 0.20999998 from 30.82546 × 0.21). Regression tests added.
- **DB FK-violation permanent classification** (`services/order_router/src/main.rs`): Postgres error `23503` (foreign_key_violation) added to `is_permanent_order_error()`. Orphan `plan_id` references from rolled-back portfolio_engine plans caused infinite retry loops.
- **Fill poller** (`services/order_router/src/fill_poller.rs`): new module — polls Polymarket Data API `/trades?user=<session_key>` every 5s, dedupes by `(tx_hash, asset)` via Redis set, attributes fills to open orders (FIFO by created_at), publishes `FillEventV1` to `execution.fill_event.v1` stream. Needed because `clob_ws` only connects to `/ws/market` (public books), not the authenticated `/ws/user` channel — so fill events never landed on the stream. Without this, `partial_fill_retry` treated every filled FAK order as "unfilled" and re-submitted up to `MAX_RETRIES_PER_WINDOW` times (5× over-copy).
- **Partial-fill retry safety cap** (`services/order_router/src/partial_fill_retry.rs`): `MAX_RETRIES_PER_WINDOW` reduced from 5 to 1 until `/ws/user` auth is implemented. Prevents over-copying when fill detection has latency.
- **Priority sort in execution_engine** (`services/execution_engine/src/consumer.rs`): targets sorted ascending by estimated USDC cost (`abs(delta) * mid_price`) before intent emission. Smaller orders go first so they don't get starved by large backlog positions reserving CLOB balance.
- **Price deviation skip** (`services/execution_engine/src/order_intent_generator.rs`): after tick-rounding, if `|limit / mid - 1|` exceeds `MAX_PRICE_DEVIATION_FROM_MID` (default 20%, env-configurable), the intent is skipped with `PriceDeviationTooLarge` error. Prevents orders at stale prices from reserving CLOB balance without filling.

**Ops discoveries** (not code changes but worth knowing):
- Alchemy RPC replication lag can cause `eth_sendRawTransaction` to see balance=0 immediately after a confirmed funding tx; a small retry/sleep after `wait_for_tx` sidesteps it. Not patched — workaround in the docs.
- `min_liquidity_usdc` default of $500 is too strict for small bankrolls; scale it to allocation. `PATCH /copy/:id` doesn't expose the field yet (`services/api/src/types.rs:97`), so DB-direct update for now.
- Frontend `useFundSessionKey.ts` re-checks Safe balance on authorize retry without considering whether the session key is already funded — produces misleading "Insufficient USDC.e in Safe" when recovering from a partial-state failure.
- `clob_ws` user-channel gap: `/ws/user` (authenticated, per-session-key) is not implemented. `fill_poller` compensates via Data API polling (~5s latency). Proper `/ws/user` integration would give sub-second fill detection and allow raising `MAX_RETRIES_PER_WINDOW` back to 5.

### 2026-04-20 — Leaderboard & Trader Discovery Pipeline

Scraped 948 profitable traders across 7 Polymarket categories, enriched via PolyVision `/v1/score` + `/v1/analyze`, stored in `trader_profiles` with `primary_category` tagging. Frontend Leaders page with category filter pills, sort dropdown (PnL/ROI/Win Rate/Sharpe/Copy Score/Copiers), tier badges, red flags. New modules: `leaderboard_fetcher.rs`, `leaderboard_db.rs`, `leaderboard_handlers.rs`. Migration: `20260420000001_trader_profiles_enrich.sql`. `POST /leaderboard/sync` triggers background enrichment. Key fix: Polymarket returns `rank` as string — custom serde deserializer. PolyVision trial tier ~10 req/min — concurrency=1, 3s delay.

## graphify

This project has a graphify knowledge graph at graphify-out/.

Rules:
- Before answering architecture or codebase questions, read graphify-out/GRAPH_REPORT.md for god nodes and community structure
- If graphify-out/wiki/index.md exists, navigate it instead of reading raw files
- After modifying code files in this session, run `graphify update .` to keep the graph current (AST-only, no API cost)
