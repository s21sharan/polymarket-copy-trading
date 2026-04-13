# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Build Commands

```bash
# Build all crates and services
cargo build

# Build specific service
cargo build -p api
cargo build -p chain_watcher

# Run tests
cargo test

# Run tests for specific crate
cargo test -p portfolio

# Run a specific service
cargo run -p api
cargo run -p chain_watcher

# Check without building
cargo check

# Format code
cargo fmt

# Run clippy
cargo clippy
```

## Architecture Overview

This is a Polymarket copy trading system that mirrors a leader's on-chain positions to a follower's wallet. The system is designed for **always-on offline trading** using session keys for non-custodial delegation.

### Data Flow

```
Leader Position Change (on-chain)
    ↓
Chain Watcher (Data API polling → LeaderDeltaV1)
    ↓ Redis Stream
Portfolio Engine (compute target positions → RebalancePlanV1)
    ↓ Redis Stream
Execution Engine (risk checks → OrderIntentV1)
    ↓ Redis Stream
Order Router (sign via Signer → submit to CLOB REST)
    ↓
Polymarket CLOB
```

### Workspace Structure

**Shared Crates** (`crates/`):
- `contracts` — ERC-1155 ABI, event parsing, address types
- `chain` — Polygon RPC client wrapper, block/log fetching
- `clob` — Polymarket CLOB API client traits, message types (includes `WsTradeEvent` with `notional_value()`)
- `portfolio` — Position types, delta calculations, proportional scaling
- `risk` — Risk check types, exposure caps, daily loss limits
- `signing` — Session key types, policy validation, EIP-712 signing

**Services** (`services/`):
- `api` — Axum REST API: leader directory, relationship CRUD, whale discovery, trader profiles
- `chain_watcher` — Polls Polymarket Data API every 5s, emits LeaderDeltaV1 events
- `portfolio_engine` — Consumes deltas, computes RebalancePlanV1
- `execution_engine` — Runs risk checks, generates OrderIntentV1
- `order_router` — Signs orders via signer, submits to CLOB, handles fills
- `signer` — Standalone HTTP service for session key signing (endpoints: `/health`, `/keys/:id/validate`, `/keys/:id/sign`)
- `clob_ws` — WebSocket client for order book updates and fill events
- `reconciler` — Periodic drift correction and missed log recovery

### Polymarket External APIs

The system integrates with several free, public Polymarket APIs (no auth required):

| API | Base URL | Used By | Purpose |
|-----|----------|---------|---------|
| **Data API** | `data-api.polymarket.com` | chain_watcher, api | Trade history, positions, global trade feed |
| **CLOB REST** | `clob.polymarket.com` | order_router | Order submission, market data |
| **CLOB WebSocket** | `wss://ws-subscriptions-clob.polymarket.com/ws/market` | clob_ws | Real-time order book, trade events, fills |
| **Gamma API** | `gamma-api.polymarket.com` | chain_watcher | Market metadata (question, condition ID, token IDs) |

Key endpoint for whale discovery: `GET data-api.polymarket.com/trades?limit=1000&offset=N`
- Returns recent trades across ALL markets and users globally
- Fields: `proxyWallet`, `size`, `price`, `title`, `name`, `pseudonym`, `outcome`, `transactionHash`
- USDC value computed as `size * price` (no `usdcSize` field)
- Max offset: 3000 (~4000 trades reachable, spanning ~2 minutes of activity)
- Polymarket throughput: ~1000 trades per 30 seconds

### Redis Streams

Message topics for inter-service communication:
- `leader.delta.v1` — Position changes from Chain Watcher
- `portfolio.rebalance_plan.v1` — Target positions from Portfolio Engine
- `execution.order_intent.v1` — Order requests from Execution Engine
- `execution.order_submit_result.v1` — Order results from Order Router
- `execution.fill_event.v1` — Fill confirmations
- `system.alert.v1` — DLQ and alerts

### Database

Uses Supabase Postgres with sqlx. Connection ports:
- Port 5432 (session pooler) — for application code (requires `statement_cache_capacity(0)` for PgBouncer)
- Port 6543 (transaction pooler) — **do not use** (causes "prepared statement already exists" errors)

Key tables: `users`, `wallets`, `leaders`, `copy_relationships`, `session_keys`, `positions`, `orders`, `fills`, `rebalance_plans`, `leader_deltas`, `daily_risk`, `markets`, `market_tokens`

### Key Algorithms

**Proportional Scaling** (Portfolio Engine):
```
scale = follower_allocation / leader_reference_bankroll
target_position[i] = scale * leader_position[i]
desired_delta[i] = target_position[i] - current_follower_position[i]
```

**Risk Checks** (Execution Engine):
- Relationship must be ACTIVE
- Session key must be valid and not expired
- Per-market exposure < max_per_market_usdc
- Total exposure < max_total_exposure_usdc
- Daily realized PnL > -max_daily_loss_usdc

### API Routes (services/api)

**Public:**
- `GET /health` — Health check
- `GET /leaders` — List active leaders
- `POST /leaders/by-address` — Get or create leader by wallet address
- `GET /leaders/:id/deltas` — Leader position change history
- `GET /leaders/:id/quality` — High-frequency trading detection report

**Discover (whale detection):**
- `GET /discover/recent-trades?min_usdc=N&limit=N` — Global whale trades across all of Polymarket
- `GET /discover/trader/:address/profile` — Trader profile with PnL, win rate, positions, trade history

**Copy Relationships:**
- `POST /copy` — Create relationship
- `GET /copy?follower_wallet=X` — List relationships
- `POST /copy/:id/activate` — Activate relationship
- `POST /copy/:id/pause` — Pause relationship
- `GET /copy/:id/status` — Relationship status with recent plans/orders
- `PATCH /copy/:id` — Update relationship settings
- `DELETE /copy/:id?follower_wallet=X` — Delete relationship

**Session Keys:**
- `POST /session-keys` — Create session key
- `POST /session-keys/approve` — Approve CTF exchange spending
- `POST /session-keys/withdraw` — Withdraw USDC from session key

**Testing:**
- `POST /test/order` — Place test order (bypasses leader flow, publishes directly to Redis)

### Docker / Mock Stack

```bash
# Start all 9 containers (API, Redis, chain_watcher, portfolio_engine, execution_engine, order_router, signer, clob_ws, reconciler)
docker-compose -f docker-compose.mock.yml up -d

# Rebuild a specific service after code changes (images don't auto-rebuild!)
docker-compose -f docker-compose.mock.yml build api
docker-compose -f docker-compose.mock.yml up -d api
```

**Ports:**
- API: 3002 (mock stack) or 30001 (local dev)
- Redis: 6380 (Docker) — local Redis on 6379 is not used
- Frontend: 3002 (Next.js)

## Notes

- The `./scripts` directory is a personal sandbox for testing/investigation
- Latency target: observed delta → submitted order < 1.5s p95
- Idempotency key for leader deltas: `{tx_hash}:{log_index}`
- Orders use FAK (Fill-and-Kill) with 1500ms expiry
- chain_watcher polls Polymarket Data API (not WebSocket); cursor saved per-leader in DB
- On restart, catchup window = last saved cursor (fast) or `INITIAL_LOOKBACK_SECS` if no cursor (default 1h)
- `clob_ws` receives ALL public `WsTradeEvent` on subscribed markets but currently **ignores them** (handler.rs:56-60) — future real-time whale detection will process these
- `WsTradeEvent` already has `notional_value()` method (`price * size`) built for whale filtering
- **Frontend – SessionKeyModule:** The SessionKeyModule is enabled automatically on users' Safe wallets via Safe Protocol Kit (ethers v6) in `frontend/lib/safeEnableModule.ts`. The rest of the frontend (CLOB, Magic signer, builder-relayer-client) uses ethers v5; ethers v6 is only loaded when the user enables the module (dynamic import).

## Known Issues & Workarounds

- **PgBouncer compatibility:** All services must use `statement_cache_capacity(0)` and port 5432 (session pooler). Port 6543 causes "prepared statement already exists" errors.
- **Stale Docker images:** After code changes, always run `docker-compose build <service>` before `up -d`. Old binaries may have wrong column names or missing env var support.
- **Data API whale detection limits:** `/trades` endpoint max offset is 3000, covering only ~2 minutes of activity. No server-side size filtering — must fetch all and filter client-side.
- **Config test race conditions:** Tests that modify env vars use `static ENV_MUTEX: Mutex<()>` to prevent parallel test interference.
- **clob_ws Redis tests:** Marked `#[ignore]` because local Redis runs on port 6380 (Docker), not default 6379.

---

## Session History

### 2026-01-05 — Phase 0: Foundation Crates

Completed all 6 shared crates (`contracts`, `chain`, `portfolio`, `clob`, `risk`, `signing`). Unified `risk` crate to use `portfolio::{Outcome, PositionDelta}` instead of temporary duplicates. All 341 tests passing, all crates compile together.

### 2026-01-06 — Risk/Signing Tests & clob_ws Fixes

Added 78 new tests across `risk` (30) and `signing` (43) crates. Fixed `clob_ws` test parallelism bug (env var race conditions) and floating-point precision issue (use string parsing for Decimals). Assigned Frontend (Phase 6) to Sharan.

### 2026-01-10 — Reconciler Complete & E2E Prep

Reconciler service phases 1-7 complete (136 tests passing). Fixed DB connection issues (PgBouncer compatibility, URL-encoded password). Total workspace: 737 tests across 14 crates/services. Created E2E testing plan with 2 test followers ($10 and $30 allocations).

### 2026-01-22 — Leader Tab & PgBouncer Fixes

Added frontend "Leader" tab with transaction display. Created `GET /leaders/:id/deltas` endpoint. Fixed PgBouncer errors in all 6 services. Converted signer from library-only to standalone HTTP service. Set `CATCHUP_BATCH_SIZE=9` for Alchemy free tier.

### 2026-02-08 — Dashboard Overhaul & Test Order Endpoint

Major frontend redesign: sidebar navigation, onboarding wizard with fund wallet step, DepositModal with MoonPay, RelationshipsList, PortfolioHero. Added `POST /test/order` endpoint for testing order_router without leader trades. API port changed to 30001. Added 3 docs (TEST_TRADE_FLOW, TRADES_NOT_GOING_THROUGH, EXECUTION_ENGINE_BOOK_CACHE).

### 2026-04-01 — Mock Stack Fixes & All Tests Passing

Verified full test order pipeline end-to-end. Rebuilt stale Docker images. Fixed `order_router` fill_processor crash (wrong column name), chain_watcher crash (old binary required WebSocket URL), reconciler crash (missing fallback). Fixed tests across 5 services (env mutex, missing imports, assertion corrections). Full workspace `cargo test --workspace` passes with 0 failures.

### 2026-04-02 — Market Names in Positions Display

Wired market names into frontend positions display. Confirmed chain_watcher populates `markets`/`market_tokens` tables via Gamma API (`?clob_token_ids={id}` → `question` field). Updated `MockPosition` interface to include `market_question`.

### 2026-04-13 — Whale Trade Discovery & API Research

**Whale Discovery Platform:** Built global whale trade detection using Polymarket Data API `/trades` endpoint (scans ALL markets, not just tracked leaders). Created `polymarket_client.rs` with `GlobalTradeRecord` and `get_global_trades()`. Added `discover_handlers.rs` with two endpoints: `GET /discover/recent-trades` (filters 4000 trades across 4 pages by min USDC) and `GET /discover/trader/:address/profile` (full stats with PnL, win rate, positions). Frontend: redesigned Discover page with whale feed, min USDC / side filters, 30s auto-refresh, inline trader stats. `TraderProfileModal` with stats grid, positions/trades tabs, and "Copy This Trader" → Trade tab navigation. 34 passing tests.

**Strategy Platform API Research:** Researched 30+ external APIs across 5 categories for future bot trading strategies:
- **Sports:** The Odds API ($20/mo), API-Football ($10/mo), ESPN (free), Sportradar ($500+/mo), SportsData.io, OddsJam
- **Crypto:** CoinGecko (free), Glassnode ($29/mo), CryptoCompare ($20/mo), Kaiko, Arkham Intelligence
- **News/Politics:** GDELT (free), NewsAPI, Newscatcher, Event Registry, FiveThirtyEight (free), PredictIt (free)
- **Weather:** NOAA (free), Open-Meteo (free), Tomorrow.io ($25/mo), OpenWeatherMap, AccuWeather
- **Economic:** FRED (free), BLS (free), Trading Economics ($495/mo), Polygon.io ($79/mo), Kalshi (free)
- Recommended starter stack: ~$190/mo total across all categories

**Next steps:** Implement real-time whale detection via `clob_ws` (process ignored `WsTradeEvent`, emit to `whale.trades.v1` Redis stream). Add server-side trader profile caching (~5 min TTL). Build strategy platform with external API integrations.
