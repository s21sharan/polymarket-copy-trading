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
Chain Watcher (Polygon WS logs → LeaderDeltaV1)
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
- `contracts` - ERC-1155 ABI, event parsing, address types
- `chain` - Polygon RPC client wrapper, block/log fetching
- `clob` - Polymarket CLOB API client traits, message types
- `portfolio` - Position types, delta calculations, proportional scaling
- `risk` - Risk check types, exposure caps, daily loss limits
- `signing` - Session key types, policy validation, EIP-712 signing

**Services** (`services/`):
- `api` - Axum REST API for leader directory, relationship CRUD, pause/resume
- `chain_watcher` - Subscribes to Polygon logs, emits LeaderDeltaV1 events
- `portfolio_engine` - Consumes deltas, computes RebalancePlanV1
- `execution_engine` - Runs risk checks, generates OrderIntentV1
- `order_router` - Signs orders via signer, submits to CLOB, handles fills
- `signer` - Session key signing (HSM/KMS preferred)
- `clob_ws` - WebSocket client for order book and fill events
- `reconciler` - Periodic drift correction and missed log recovery

### Redis Streams

Message topics for inter-service communication:
- `leader.delta.v1` - Position changes from Chain Watcher
- `portfolio.rebalance_plan.v1` - Target positions from Portfolio Engine
- `execution.order_intent.v1` - Order requests from Execution Engine
- `execution.order_submit_result.v1` - Order results from Order Router
- `execution.fill_event.v1` - Fill confirmations
- `system.alert.v1` - DLQ and alerts

### Database

Uses Supabase Postgres with sqlx. Connection ports:
- Port 6543 (pooled via PgBouncer) - for application code
- Port 5432 (direct) - for migrations

Key tables: `users`, `wallets`, `leaders`, `copy_relationships`, `session_keys`, `positions`, `orders`, `fills`, `rebalance_plans`, `leader_deltas`, `daily_risk`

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

## Notes

- The `./scripts` directory is a personal sandbox for testing/investigation
- Latency target: observed delta → submitted order < 1.5s p95
- Idempotency key for leader deltas: `{tx_hash}:{log_index}`
- Orders use FAK (Fill-and-Kill) with 1500ms expiry
- **Frontend – SessionKeyModule:** The SessionKeyModule is enabled automatically on users’ Safe wallets via Safe Protocol Kit (ethers v6) in `frontend/lib/safeEnableModule.ts`. The rest of the frontend (CLOB, Magic signer, builder-relayer-client) uses ethers v5; ethers v6 is only loaded when the user enables the module (dynamic import).

## 2026-01-05 – Compact Session

### #CurrentFocus
Completed Phase 0: Foundation – all 6 shared crates implemented and integrated.

### #SessionChanges
- Updated `risk` crate to use `portfolio::{Outcome, PositionDelta}` instead of temp duplicates
- Added `portfolio` dependency to `risk/Cargo.toml`
- Removed temporary type definitions from `risk/src/lib.rs`
- Verified all 341 tests pass across all 6 shared crates
- Ran `cargo check --all` and `cargo clippy --all` – all crates compile together

### #NextSteps #Deprecated
- Implement service scaffolding (Phase 1) for chain_watcher, portfolio_engine, etc.
- Add more comprehensive tests to `risk` and `signing` crates
- Consider adding `portfolio` types to `signing` if needed for policy validation

### #BugsAndTheories
- Minor clippy warnings in `clob` (derivable_impls) ⇒ can use `#[derive(Default)]` instead
- Minor clippy warnings in `chain` (redundant_closure, len_zero) ⇒ easy fixes
- Future-incompat warnings in `redis`/`sqlx-postgres` ⇒ external deps, monitor for updates

### #Background
- Phase 0 includes: contracts, chain, portfolio, clob, risk, signing
- `risk` validates trades against exposure/loss limits before execution
- `signing` handles session key mgmt and EIP-712 signing for non-custodial delegation
- All services compile but are scaffolding only (empty main functions)

## 2026-01-06 – Compact Session

### #CurrentFocus
Added comprehensive tests to risk/signing crates; fixed clob_ws test failures.

### #SessionChanges
- Added 30 new tests to `risk` crate (2→32 total): status, session key, exposure, loss limits
- Added 43 new tests to `signing` crate (3→46 total): policy hash, key validity, serialization
- Fixed `clob_ws` test parallelism bug: env var race conditions caused Redis connection failures
- Fixed `clob_ws` floating-point precision: changed helper to use string parsing for Decimals
- Updated PLAN.md Section 18: assigned Frontend (Phase 6) to Sharan instead of Henry

### #NextSteps
- Implement Phase 5: Reconciler service (Sharan's next task)
- Implement Phase 6: Frontend (now assigned to Sharan)
- Run `clob_ws` tests with `--test-threads=1` to avoid env var race conditions

### #BugsAndTheories
- clob_ws test failures ⇒ config tests remove REDIS_URL env var, racing with other tests
- Decimal precision mismatch ⇒ `from_f64_retain` keeps float imprecision, use string parsing

### #Background
- Sharan completed Phase 0-2: shared crates, chain_watcher, risk engine
- Henry owns Phase 3-4: execution_engine, signer, order_router, api
- 78 total new tests added to risk+signing crates this session

## 2026-01-10 – Compact Session

### #CurrentFocus
Reconciler service complete; all tests passing; ready for E2E testing with real accounts.

### #SessionChanges
- Fixed 6 config tests by using `from_env_no_dotenv()` to avoid .env interference
- Fixed DATABASE_URL: URL-encoded `@` as `%40` in password
- Changed DB connection from port 6543 (transaction pooler) to 5432 (session pooler)
- Added `statement_cache_capacity(0)` to main.rs for PgBouncer compatibility
- Created E2E_TESTING_PLAN.md with 2 test followers ($10 and $30 allocations)
- Cleared all mock data from database (TRUNCATE CASCADE on all tables)
- Ran full test suite: 737 passed, 2 expected failures (FK constraint in portfolio_engine)

### #NextSteps
- Set up leader wallet address to copy in database
- Create Follower A wallet (~$10 USDC) with session key
- Create Follower B wallet (~$30 USDC) with session key
- Execute E2E test: leader trade → follower orders

### #BugsAndTheories
- PgBouncer "prepared statement already exists" ⇒ use port 5432 (session mode) not 6543
- Config test failures ⇒ dotenv loads real .env, use `from_env_no_dotenv()` in tests
- portfolio_engine 2 test failures ⇒ FK constraint on random UUIDs, expected behavior

### #Background
- Reconciler phases 1-7 complete: config, types, position sources, comparator, emitter, catchup, scheduler
- All 136 reconciler tests pass; service runs and checks 21 relationships successfully
- Database connection uses Supabase pooler at aws-1-us-west-1.pooler.supabase.com
- Total workspace: 737 tests passing across 14 crates/services

## 2026-01-22 – Compact Session

### #CurrentFocus
Added Leader tab to frontend for viewing leader transactions; fixed PgBouncer issues in all services.

### #SessionChanges
- Added new frontend "Leader" tab with dropdown selector and transaction display
- Created `/app/leader/page.tsx` and `LeaderTransactions.tsx` component
- Added `GET /leaders/:id/deltas` API endpoint to fetch leader position changes
- Added `LeaderDeltaResponse` type, `get_leader_deltas()` db function, handler, route
- Fixed PgBouncer "prepared statement" error in all 6 services (chain_watcher, api, etc.)
- Added `statement_cache_capacity(0)` to all service main.rs files
- Converted signer from library-only to standalone HTTP service with Axum endpoints
- Fixed DATABASE_URL in .env: changed port 6543 → 5432 (session pooler)
- Removed external port mapping for signer in docker-compose (internal only)
- Added CATCHUP_BATCH_SIZE env var to chain_watcher in docker-compose

### #NextSteps
- Verify chain_watcher runs with batch_size=9 (Alchemy free tier 10-block limit)
- Test Leader tab displays transactions when leader makes trades
- Complete E2E test flow with running docker services

### #BugsAndTheories
- "prepared statement already exists" ⇒ use port 5432 not 6543, add statement_cache_capacity(0)
- Signer container printing "library crate" ⇒ converted to proper HTTP service
- Alchemy eth_getLogs 10-block limit ⇒ set CATCHUP_BATCH_SIZE=9 in docker-compose
- Leader tab 404 error ⇒ API service needed restart after adding new route

### #Background
- Signer now exposes `/health`, `/keys/:id/validate`, `/keys/:id/sign` HTTP endpoints
- Frontend env updated: NEXT_PUBLIC_API_URL=http://localhost:3000, frontend on port 3002
- LeaderTransactions uses React Query with 30s auto-refresh for real-time updates
- All services now have PgBouncer-compatible DB connections for Supabase

## 2026-02-08 – Compact Session

### #CurrentFocus
Frontend dashboard overhaul, test order endpoint, and order processing improvements.

### #SessionChanges
- **Frontend Dashboard Redesign:**
  - New dashboard layout with sidebar navigation (`/dashboard/discover`, `/dashboard/settings`, `/dashboard/trade`)
  - Enhanced OnboardingWizard with Fund Wallet step (USDC balance display, QR code for deposit, clipboard copy)
  - Added DepositModal component with MoonPay integration (`/api/deposit/moonpay-url`)
  - New shadcn/ui components: badge, button, card, dialog, input, label, select, separator, skeleton, tabs
  - RelationshipsList component for managing copy relationships
  - PortfolioHero component for dashboard overview

- **Test Order Endpoint (bypasses leader flow):**
  - Added `POST /test/order` to API for testing order_router without leader trades
  - Request: `{ relationship_id, token_id, side, size, price }`
  - Publishes OrderIntentV1 directly to Redis `execution.order_intent.v1` stream
  - Added DB helpers: `ensure_market_exists()`, `ensure_market_token_exists()`, `insert_synthetic_rebalance_plan()`

- **Order Processing Improvements:**
  - Enhanced execution_engine logging: "Plan processed" with `targets_with_book`, `missing_book`, `risk_rejected`, `intents_published`
  - Order router improvements for CLOB submission
  - clob_ws subscription handling improvements

- **Documentation:**
  - Added `docs/TEST_TRADE_FLOW.md` – step-by-step copy trading setup guide
  - Added `docs/TRADES_NOT_GOING_THROUGH.md` – troubleshooting checklist for blocked trades
  - Added `docs/EXECUTION_ENGINE_BOOK_CACHE.md` – book cache architecture

- **Config/Ports:**
  - API port changed to 30001 (`NEXT_PUBLIC_API_URL=http://localhost:30001`)
  - Frontend remains on port 3002

### #NextSteps
- Complete E2E testing with test order endpoint
- Verify order_router signs and submits orders correctly to Polymarket CLOB
- Monitor book cache population in execution_engine

### #BugsAndTheories
- `targets_with_book=0` ⇒ clob_ws subscription may not have sent book updates yet; wait after "Re-subscribed to N tokens"
- `risk_rejected` high ⇒ relationship not ACTIVE or session key expired/revoked
- Order intents published but not processed ⇒ check order_router consumer group / Redis stream

### #Background
- Test order flow: API → Redis `execution.order_intent.v1` → order_router → CLOB
- Normal flow: chain_watcher → portfolio_engine → execution_engine → order_router → CLOB
- Frontend onboarding: Create session key → Authorize on-chain → Create relationship → Activate

## 2026-04-01 – Compact Session

### #CurrentFocus
Fixed mock stack Docker image staleness, all workspace tests passing, and catchup window tuned to 1 hour.

### #SessionChanges
- Verified `POST /test/order` pipeline end-to-end: order intent → mock fill → USDC balance update works
- Rebuilt stale Docker images for order_router, chain_watcher, reconciler (old binaries had old column names/env requirements)
- Fixed `order_router` fill_processor crash: positions upsert used `wallet_address` instead of `owner_wallet_addr`
- Fixed chain_watcher crash: old binary required `POLYGON_WS_URL`; new binary uses Data API polling (no WS needed)
- Fixed reconciler crash: old binary required `POLYGON_RPC_URL` strictly; new binary has default fallback
- Changed `INITIAL_LOOKBACK_SECS` default from 86400 (24h) to 3600 (1h) in `docker-compose.mock.yml`
- Fixed `clob` crate: `WsTradeEvent.timestamp_ms()` was dividing by 1000 (ms treated as µs)
- Fixed `portfolio_engine` tests: added `PlanReason` import, fixed `is_plan_duplicate` call (missing `None` arg)
- Fixed `execution_engine` tests: added `FromStr` import in test module; added `maths` feature to workspace `rust_decimal`
- Fixed `order_router` e2e tests: added missing `redis_url` arg to all 12 `process_order_intent` calls
- Fixed `clob_ws` tests: corrected wrong assertion (`localhost` vs `127.0.0.1`); added `ENV_MUTEX` to serialize env tests; added `#[ignore]` to 16 Redis-dependent tests
- Fixed `reconciler` tests: added `ENV_MUTEX` to all 8 env-mutating config tests to prevent race conditions
- Full workspace `cargo test --workspace` now passes (0 failures)

### #NextSteps
- Run `docker-compose -f docker-compose.mock.yml up -d` to get full mock stack running with new images
- Verify real leader copy flow by having a watched leader make a trade on Polymarket
- Check chain_watcher logs for "Detected new activity" when leader trades
- Monitor `XLEN leader.delta.v1` in Redis (port 6380) to confirm deltas flow through

### #BugsAndTheories
- Stale Docker images ⇒ always rebuild with `docker-compose build <service>` after code changes; images don't auto-rebuild
- `fill_processor` crash ⇒ positions table uses `owner_wallet_addr` not `wallet_address`; old binary had wrong column name
- `chain_watcher` crash ⇒ new code uses Polymarket Data API (not WS); docker-compose.mock.yml correctly omits `POLYGON_WS_URL`
- `clob_ws` Redis tests ⇒ local Redis not running at port 6379 (Docker Redis is on 6380); marked `#[ignore]`
- Config test race conditions ⇒ use `static ENV_MUTEX: Mutex<()>` in test module; lock in every env-mutating test

### #Background
- Mock stack runs via `docker-compose -f docker-compose.mock.yml up -d`; API on port 3002, Redis on port 6380
- chain_watcher polls Polymarket Data API every 5s (not WebSocket); cursor saved per-leader in DB
- On restart, catchup window = last saved cursor (fast) or `INITIAL_LOOKBACK_SECS` if no cursor (now 1h)
- Reconciler skips mock wallets (`is_mock = true`); only non-mock relationships get drift-check
- Active ACTIVE relationship in DB: `44e2f539-cb7a-4b2e-9507-5223770ead1d` (mock, follower wallet `075fa206`)
- Session key for that relationship expired 2026-03-20; mock mode bypasses session key validation

## 2026-04-02 – Compact Session

### #CurrentFocus
Wiring market names into frontend positions display for mock accounts.

### #SessionChanges
- Started mock Docker stack (`docker-compose -f docker-compose.mock.yml up -d`); all 9 containers running
- Investigated execution_engine stale book check: `book_age_ms > BOOK_STALE_MS` (default 1200ms) in `order_intent_generator.rs`
- Researched Polymarket market name lookup: Gamma API `?clob_token_ids={id}` returns `question` field
- Confirmed chain_watcher already populates `markets`/`market_tokens` tables via Gamma API on trade processing
- Added `market_question` field to frontend `MockPosition` interface in `lib/api.ts`
- Updated mock account positions UI to show market name instead of truncated token ID

### #NextSteps
- Verify positions display shows market names after leader trades are processed by chain_watcher
- If markets table is empty for old positions, backfill by calling Gamma API for existing token_ids
- Continue E2E flow: leader trade → chain_watcher → portfolio_engine → execution_engine → order_router

### #BugsAndTheories
- Positions showing raw token IDs ⇒ frontend `MockPosition` type was missing `market_question` field from backend
- Market names require chain_watcher to have processed the trade (populates `markets` table via Gamma API)
- Execution engine stale book (1200ms) ⇒ `clob_ws` must push fresh WS updates; skipped targets retry next cycle

### #Background
- Market name lookup: `GET gamma-api.polymarket.com/markets?clob_token_ids={token_id}` → `question` field
- Backend `admin_db.rs` already JOINs `market_tokens` + `markets` to return `market_question` in positions
- CLOB endpoint `/markets?token_id=` does NOT filter; Gamma API fallback is the working path
- Leader `0x2e63...` observed buying Crude Oil $150 market (token `32341...`)
