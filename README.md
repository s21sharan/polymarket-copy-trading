# Polyvest: Copy Trading for Polymarket

Polyvest mirrors the positions of top Polymarket traders ("leaders") into followers' wallets automatically. Followers keep custody of their funds. Each follower's funds sit in their own Safe proxy wallet, and orders are signed by a scoped, expiring **session key**, so copies keep running while the user is offline and can be revoked at any time.

The backend is a pipeline of Rust services connected by Redis Streams. The web app is built with Next.js.

- **Web app (landing page, sign-in, dashboard):** [`frontend/`](frontend), deployed on Vercel
- **Backend services:** [`services/`](services) and [`crates/`](crates)
- **Smart contracts:** [`contracts/`](contracts)

---

## Table of contents

1. [Features](#features)
2. [Tech stack](#tech-stack)
3. [Architecture](#architecture)
4. [Copy-trade pipeline](#copy-trade-pipeline)
5. [Trader discovery](#trader-discovery)
6. [Non-custodial signing (session keys)](#non-custodial-signing-session-keys)
7. [Reliability and idempotency](#reliability-and-idempotency)
8. [Repository layout](#repository-layout)
9. [Data model](#data-model)
10. [API reference](#api-reference)
11. [Getting started](#getting-started)
12. [Configuration](#configuration)
13. [Running with Docker](#running-with-docker)
14. [Mock trading stack](#mock-trading-stack)
15. [Frontend](#frontend)
16. [Deploying the frontend to Vercel](#deploying-the-frontend-to-vercel)
17. [Testing](#testing)
18. [Troubleshooting](#troubleshooting)

---

## Features

- **Automatic copy trading.** Leader trades are detected, scaled to each follower's bankroll and submitted to the Polymarket CLOB as signed orders.
- **Proportional sizing.** Followers copy the leader's *allocation*, not the leader's dollar amounts.
- **Per-relationship risk rules.** Per-market exposure cap, total exposure cap, daily loss limit, minimum book liquidity and a price-deviation guard.
- **Non-custodial.** Funds live in the user's Safe. A Solidity `SessionKeyModule` limits what a session key can do and until when.
- **Trader discovery.** A leaderboard of ~950 profitable traders across 7 categories, enriched with ROI, Sortino, max drawdown, a copy score and red flags. A live "whale" feed shows large trades across all of Polymarket.
- **Crash-safe pipeline.** Idempotent deltas, DB rollback on failed publishes, retry-safe order state, partial-fill retries and a reconciler that corrects drift.
- **Mock mode.** A full parallel stack that simulates fills (with slippage) for testing without real money.
- **Copy fees.** A per-fill fee ledger with accrued and collected balances per relationship.

## Tech stack

| Layer | Technology |
|---|---|
| Backend services | Rust 2024 edition (1.92+), Tokio, Axum, sqlx, alloy / ethers-rs, reqwest |
| Messaging | Redis 7 Streams with consumer groups |
| Database | Postgres on Supabase (session pooler, port 5432) |
| Chain | Polygon PoS, Safe smart accounts, EIP-712 order signing, ERC-1155 CTF outcome tokens, USDC.e |
| Contracts | Solidity `SessionKeyModule` (Safe module), Hardhat |
| Exchange | Polymarket CLOB REST + WebSocket, Data API, Gamma API |
| Enrichment | PolyVision scoring API |
| Frontend | Next.js 16, React 19, TypeScript, Tailwind CSS 4, TanStack Query, Magic SDK, Safe Protocol Kit, MoonPay on-ramp |
| Infra | Docker / Docker Compose (real and mock stacks), Vercel (frontend) |

## Architecture

```mermaid
flowchart LR
    subgraph Polymarket
        DATA[Data API]
        GAMMA[Gamma API]
        CLOB[CLOB REST]
        WS[CLOB WebSocket]
    end

    subgraph Rust services
        CW[chain_watcher]
        PE[portfolio_engine]
        EE[execution_engine]
        OR[order_router]
        SG[signer]
        CWS[clob_ws]
        RC[reconciler]
        API[api]
    end

    R[(Redis Streams)]
    PG[(Postgres / Supabase)]
    FE[Next.js frontend]

    DATA -->|leader trades, 5s poll| CW
    GAMMA -->|market metadata| CW
    CW -->|leader.delta.v1| R
    R -->|deltas| PE
    PE -->|portfolio.rebalance_plan.v1| R
    R -->|plans| EE
    WS -->|order books| CWS
    CWS -->|book cache| EE
    EE -->|execution.order_intent.v1| R
    R -->|intents| OR
    OR -->|sign| SG
    OR -->|submit FAK orders| CLOB
    DATA -->|fills via fill_poller| OR
    RC -->|drift correction| PG
    CW --> PG
    PE --> PG
    EE --> PG
    OR --> PG
    API --> PG
    FE <--> API
```

Each stage is its own process and reads from a Redis Stream as part of a consumer group. A service can crash or restart and pick up where it stopped. Postgres is the source of truth for users, relationships, positions, orders and fills.

### Services

| Service | Role |
|---|---|
| `api` | Axum REST API: users, wallets, leaders, copy relationships, session keys, discovery, leaderboard, portfolio history, admin/mock tools |
| `chain_watcher` | Polls the Polymarket Data API per leader every 5s, emits `LeaderDeltaV1`, keeps `markets` / `market_tokens` up to date (question text, `neg_risk`, maker fee) |
| `portfolio_engine` | Consumes deltas, computes proportional target positions per follower, emits `RebalancePlanV1` |
| `execution_engine` | Risk checks plus order-book cache lookups, tick rounding and slippage, emits `OrderIntentV1` |
| `order_router` | Builds EIP-712 orders per market, signs through `signer`, submits to the CLOB, processes fills, retries partial fills, polls fills |
| `signer` | HTTP service that decrypts session keys and signs (`/keys/:id/sign`, `/keys/:id/validate`) |
| `clob_ws` | WebSocket client for the CLOB market channel: keeps order books current and subscribes to new tokens on request |
| `reconciler` | Periodic drift correction and recovery of missed events |
| `magic_signer` | Node.js helper for signing with Magic embedded wallets |

### Shared crates

| Crate | Purpose |
|---|---|
| `contracts` | ERC-1155 ABI, event parsing, address types |
| `chain` | Polygon RPC client, block/log fetching |
| `clob` | Polymarket CLOB client traits and message types |
| `portfolio` | Position types, delta calculation, proportional scaling |
| `risk` | Exposure caps, daily loss limits |
| `signing` | Session key types, policy validation, EIP-712 signing |

### Redis Streams

| Stream | Producer → Consumer | Payload |
|---|---|---|
| `leader.delta.v1` | chain_watcher → portfolio_engine | Leader position changes |
| `portfolio.rebalance_plan.v1` | portfolio_engine → execution_engine | Target positions per follower |
| `execution.order_intent.v1` | execution_engine → order_router | Order requests |
| `execution.order_submit_result.v1` | order_router → archive | Submission results |
| `execution.fill_event.v1` | clob_ws / fill_poller / mock simulator → order_router | Fill confirmations |
| `clob_ws.subscribe_tokens` | portfolio_engine, execution_engine → clob_ws | Book subscription requests |
| `system.alert.v1` | any → DLQ | Alerts |

Message schemas live in [`schemas/redis_streams.json`](schemas/redis_streams.json).

## Copy-trade pipeline

```
Leader trade (on-chain)
    ↓
chain_watcher      polls Data API every 5s           → leader.delta.v1
    ↓
portfolio_engine   proportional target positions     → portfolio.rebalance_plan.v1
    ↓
execution_engine   risk checks + order-book cache    → execution.order_intent.v1
    ↓
order_router       sign via signer → CLOB REST (FAK)
    ↓
Polymarket CLOB → fills → fill_poller / clob_ws → execution.fill_event.v1 → positions, orders, fees
```

**Latency target:** delta observed → order submitted in under 1.5s at p95.

### Proportional sizing (`portfolio_engine`)

```
scale              = follower_allocation / leader_reference_bankroll
target_position[i] = scale * leader_position[i]
desired_delta[i]   = target_position[i] - current_follower_position[i]
```

### Risk checks (`execution_engine`)

An intent is emitted only if all of these pass:

- The relationship is `ACTIVE`.
- The session key is valid and not expired (skipped for `is_mock` wallets).
- Per-market exposure stays under `max_per_market_usdc`.
- Total exposure stays under `max_total_exposure_usdc`.
- Daily realized PnL is above `-max_daily_loss_usdc`.
- The book has enough liquidity on the relevant side (`min_liquidity_usdc`).
- After tick rounding, the limit price is within `MAX_PRICE_DEVIATION_FROM_MID` (default 20%) of mid.

Targets are sorted by estimated cost (smallest first) so small orders aren't starved by large backlog positions.

### Order construction (`order_router`)

- Orders are **FAK** (fill-and-kill) with a 1500ms client-side expiry. `expiration = 0` in the EIP-712 message.
- Prices snap to 0.01 ticks: ceiling for BUY, floor for SELL.
- `takerAmount` is a multiple of 10,000 (1e6 / 100 ticks) and `makerAmount` is derived with exact integer math, so the price ratio is always on-tick.
- `neg_risk` markets are signed against the NegRisk CTF Exchange, other markets against the regular CTF Exchange. `feeRateBps` comes from `markets.maker_fee_base_points`.

| Contract | Address |
|---|---|
| CTF Exchange | `0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E` |
| NegRisk CTF Exchange | `0xC5d563A36AE78145C45a50134d48A1215220f80a` |
| NegRisk Adapter | `0xd91E80cF2E7be2e162c6513ceD06f1dD0dA35296` |

### Fill handling

`fill_poller` polls `data-api.polymarket.com/trades?user=<session_key>` every 5s, dedupes by `(tx_hash, asset)` in a Redis set, attributes each fill to open orders FIFO and publishes `FillEventV1`. `fill_processor` then updates `fills`, `orders`, `positions` and the fee ledger. Partially filled orders are marked `EXPIRED` *before* a retry intent is published, so a crash can't produce duplicate retries.

## Trader discovery

```
Polymarket /v1/leaderboard (OVERALL ×600 + POLITICS/SPORTS/CRYPTO/ECONOMICS/CULTURE/TECH ×150)
    ↓  dedupe by wallet, tag primary_category, keep pnl > 0
trader_profiles
    ↓  PolyVision /v1/score/{wallet}            → copy_score, tier, red_flags
    ↓  PolyVision /v1/analyze/{wallet} (score≥5) → ROI, Sortino, max drawdown, track record
GET /leaderboard?category=CRYPTO&sort_by=roi&limit=50
```

`POST /leaderboard/sync` runs this as a background job. PolyVision's trial tier allows about 10 req/min, so the fetcher runs with concurrency 1, a 3s delay and retries on 429. A full enrichment of ~950 traders takes about 48 minutes.

The **whale feed** (`/discover/recent-trades`) reads Polymarket's global `/trades` endpoint (about a 2-minute rolling window), filters by USDC size and archives matches to `whale_trades` so `/discover/saved-trades` can go further back.

## Non-custodial signing (session keys)

1. The user signs in with Magic and gets a Safe smart wallet on Polygon.
2. The frontend enables the `SessionKeyModule` on the Safe (Safe Protocol Kit).
3. `POST /session-keys` creates a session key. Its private key is encrypted at rest with `ENCRYPTION_KEY`. The module stores a policy hash, expiry and revoked flag per `(safe, key)`.
4. `POST /session-keys/approve` approves USDC.e to the CTF Exchange, NegRisk Exchange and NegRisk Adapter, and calls `setApprovalForAll` on the CTF ERC-1155 contract for the same three.
5. A gas tank (`GAS_TANK_PRIVATE_KEY`) sends 0.1 POL to each new session key so it can pay for those transactions. Gas is estimated with a 25% buffer.
6. From then on, `order_router` asks `signer` to sign orders with that key. The user can withdraw funds with `POST /session-keys/withdraw` and revoke the key at any time.

Contract sources and deployment scripts are in [`contracts/`](contracts) (see [`contracts/GET_STARTED.md`](contracts/GET_STARTED.md)).

## Reliability and idempotency

| Failure | How it's handled |
|---|---|
| Same leader trade fetched twice | `leader_deltas` is UNIQUE on `(tx_hash, token_id)`, so re-fetching is a no-op |
| DB write succeeds, Redis publish fails | The DB row is rolled back so redelivery retries cleanly (chain_watcher, portfolio_engine) |
| Transient Redis failure | chain_watcher advances its cursor right after the DB write, so it doesn't stall |
| Plan produced no intents because books were missing | `PlanUnprocessed` error, so the plan is retried rather than ACKed |
| Stale order book | Token is re-pushed to `clob_ws.subscribe_tokens` to force a fresh snapshot |
| Clock skew between hosts | Books up to 500ms "in the future" are accepted |
| Crash between insert and signing | On a duplicate key, `order_router` checks `orders.status` and re-signs if still `CREATED` |
| Bad session key or malformed market | Permanent errors (invalid order, signing errors, CLOB 4xx, Postgres FK violation `23503`) are ACKed instead of blocking the queue. Only network/DB/Redis/5xx errors retry |
| Partial fill | Original order is marked `EXPIRED` first, then one retry is published (`MAX_RETRIES_PER_WINDOW = 1`) |
| Drift between DB and chain | `reconciler` runs every `RECONCILE_INTERVAL_SECS` (default 300s) |

## Repository layout

```
.
├── crates/            Shared Rust libraries (contracts, chain, clob, portfolio, risk, signing)
├── services/          Rust services + magic_signer (Node)
├── migrations/        sqlx migrations for Postgres
├── schemas/           Redis stream message schemas
├── contracts/         Solidity SessionKeyModule + Hardhat deploy scripts
├── frontend/          Next.js web app
├── docs/              Debugging notes and design docs
├── docker-compose.yml        Real trading stack
├── docker-compose.mock.yml   Mock trading stack
├── Dockerfile         Multi-binary build for all Rust services
└── PLAN.md            Original design document
```

## Data model

Main tables (see [`migrations/`](migrations) and [`schema.dbml`](schema.dbml)):

| Table | Holds |
|---|---|
| `users`, `wallets` | Accounts and their Safe / EOA addresses |
| `leaders`, `leader_deltas` | Tracked leaders and every position change seen |
| `copy_relationships` | Follower → leader link with allocation and risk limits |
| `session_keys` | Encrypted session keys, policy snapshot, CLOB credentials |
| `rebalance_plans` | Plans produced by portfolio_engine |
| `orders`, `fills`, `positions` | Order lifecycle and resulting holdings |
| `daily_risk` | Daily PnL used by the loss limit |
| `markets`, `market_tokens` | Market metadata incl. `neg_risk` and `maker_fee_base_points` |
| `fee_ledger_entries`, `fee_balances`, `fee_settlements` | Copy-fee accounting |
| `whale_trades` | Archived large trades from the global feed |
| `trader_profiles` | Leaderboard and PolyVision enrichment |

## API reference

All routes are served by `services/api` (port 3001 by default).

**Health**
- `GET /health`

**Users and wallets**
- `GET /wallets/exists`
- `POST /magic-sessions`

**Leaders**
- `GET /leaders` · `POST /leaders/by-address`
- `GET /leaders/:id/deltas`
- `GET /leaders/:id/quality` (high-frequency-trader detection)

**Leaderboard**
- `GET /leaderboard?category=&sort_by=&min_pnl=&limit=&offset=`
  - `category`: `OVERALL`, `POLITICS`, `SPORTS`, `CRYPTO`, `ECONOMICS`, `CULTURE`, `TECH`
  - `sort_by`: `pnl` (default), `roi`, `win_rate`, `sharpe`, `copy_score`, `copiers`, `trade_count`
- `POST /leaderboard/sync`

**Discovery**
- `GET /discover/recent-trades?min_usdc=&limit=`
- `GET /discover/saved-trades?min_usdc=&since_timestamp=&trader_address=&limit=`
- `GET /discover/trader/:address/profile`

**Copy relationships**
- `POST /copy` · `GET /copy?follower_wallet=` · `PATCH /copy/:id` · `DELETE /copy/:id`
- `POST /copy/:id/activate` · `POST /copy/:id/pause` · `GET /copy/:id/status`

**Session keys**
- `POST /session-keys` · `POST /session-keys/approve` · `POST /session-keys/withdraw`
- `POST /session-keys/:id/repair-policy`

**Portfolio**
- `GET /portfolio/:id` · `GET /portfolio/:id/history` (equity curve)

**Admin / testing**
- `/admin/mock-accounts/...`, `/admin/mock-config`, `/admin/leaders`
- `POST /test/order` injects an order intent directly into Redis, skipping the leader flow

## Getting started

### Prerequisites

- Rust 1.92+ (`rustup update`)
- Docker and Docker Compose v2
- Node.js 20+ (frontend, contracts)
- A Supabase project (Postgres)
- A Polygon RPC endpoint (Alchemy, Infura or QuickNode)
- For live trading: Polymarket Builder API credentials, a Magic app, and optionally PolyVision and MoonPay keys

### 1. Clone

```bash
git clone https://github.com/s21sharan/polymarket-copy-trading.git
cd polymarket-copy-trading
```

### 2. Configure environment

```bash
cp .env.example .env
cp frontend/.env.local.example frontend/.env.local
```

Fill in the values. See [Configuration](#configuration).

### 3. Set up the database

Use the Supabase **session pooler on port 5432**. The transaction pooler (6543) breaks sqlx prepared statements. All services also set `statement_cache_capacity(0)` for PgBouncer.

```bash
cargo install sqlx-cli --no-default-features --features postgres
sqlx migrate run --database-url "$DATABASE_URL"
```

### 4. Deploy the session-key module (once)

```bash
cd contracts
npm install
npm run compile
npm run deploy:polygon      # or deploy:polygon-testnet
```

Put the deployed address in `SESSION_KEY_MODULE_ADDRESS` (backend) and `NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS` (frontend).

### 5. Run the backend

With Docker (recommended):

```bash
docker-compose up -d
docker-compose ps
curl http://localhost:3001/health
```

Or natively, with Redis from Docker:

```bash
docker-compose up -d redis
cargo build
cargo run --bin api
cargo run --bin chain_watcher
# ...one terminal per service
```

### 6. Run the frontend

```bash
cd frontend
npm install
npm run dev
```

Set `NEXT_PUBLIC_API_URL` in `frontend/.env.local` to the API (`http://localhost:3001` for the real stack, `http://localhost:3002` for mock).

## Configuration

### Backend (`.env`)

| Variable | Required | Default | Description |
|---|---|---|---|
| `DATABASE_URL` | yes | | Supabase Postgres, session pooler port 5432 |
| `REDIS_URL` | | `redis://localhost:6379` | Redis connection |
| `ENCRYPTION_KEY` | yes | | 32-byte hex key that encrypts session keys at rest |
| `SESSION_KEY_MODULE_ADDRESS` | yes | | Deployed `SessionKeyModule` (not the Safe address) |
| `SMART_WALLET_CONTRACT_ADDRESS` | | | Smart wallet implementation address |
| `POLYGON_RPC_URL` | yes | `https://polygon-rpc.com` | HTTP RPC |
| `POLYGON_WS_URL` | | | WebSocket RPC |
| `GAS_TANK_PRIVATE_KEY` | for live | | Funds new session keys with 0.1 POL. Keep ~1 POL on it |
| `POLYMARKET_API_URL` / `CLOB_REST_URL` | | `https://clob.polymarket.com` | CLOB REST |
| `CLOB_WS_URL` | | `wss://ws-subscriptions-clob.polymarket.com/ws/market` | CLOB WebSocket |
| `POLYMARKET_DATA_API_URL` | | `https://data-api.polymarket.com` | Data API |
| `POLYMARKET_BUILDER_API_KEY` / `_SECRET` / `_PASSPHRASE` | for live | | Builder credentials for order attribution |
| `POLYVISION_API_KEY` | | | Leaderboard enrichment |
| `POLL_INTERVAL_SECS` | | `5` | chain_watcher poll interval |
| `INITIAL_LOOKBACK_SECS` | | `3600` (compose: `86400`) | Catch-up window when no cursor is saved |
| `BOOK_STALE_MS` | | `1200` (compose: `3600000`) | Max order-book age. Raise it for low-volume markets |
| `MAX_PRICE_DEVIATION_FROM_MID` | | `0.20` | Skip intents priced too far from mid |
| `RECONCILE_INTERVAL_SECS` | | `300` | Reconciler cadence |
| `MOCK_TRADING_ENABLED` | | `false` | Simulate fills instead of submitting |
| `API_HOST` / `API_PORT` | | `0.0.0.0` / `3001` | API bind address |
| `RUST_LOG` | | `info` | Log level |

### Frontend (`frontend/.env.local`)

| Variable | Description |
|---|---|
| `NEXT_PUBLIC_API_URL` | Backend API URL |
| `NEXT_PUBLIC_MOCK_API_URL` | Mock stack API URL for admin pages |
| `NEXT_PUBLIC_POLYGON_RPC_URL` | Polygon RPC |
| `NEXT_PUBLIC_MAGIC_API_KEY` | Magic publishable key |
| `NEXT_PUBLIC_SESSION_KEY_MODULE_ADDRESS` | Deployed module address |
| `NEXT_PUBLIC_APP_URL` | Canonical app URL (deposit QR links) |
| `NEXT_PUBLIC_MOONPAY_PUBLIC_KEY` / `MOONPAY_SECRET_KEY` | Card on-ramp |
| `POLYMARKET_BUILDER_API_KEY` / `_SECRET` / `_PASSPHRASE` | Safe deployment and order attribution |

## Running with Docker

There are two separate stacks. **Never mix them**: they use different Redis instances and ports.

| Stack | Compose file | API port | Redis port | Mode |
|---|---|---|---|---|
| Real | `docker-compose.yml` | 3001 | 6379 | Submits to the Polymarket CLOB |
| Mock | `docker-compose.mock.yml` | 3002 | 6380 | Simulated fills |

```bash
docker-compose up -d                               # start real stack
docker-compose logs -f order_router                # follow a service
docker-compose build <service> && docker-compose up -d <service>   # after code changes
docker-compose down
```

Images don't rebuild on their own. Rebuild a service after changing its code.

## Mock trading stack

```bash
docker-compose -f docker-compose.mock.yml up -d
```

- The execution engine is the same binary. Relationships on `is_mock` wallets skip the session-key check.
- `order_router` with `MOCK_TRADING_ENABLED=true` starts `mock_fill_simulator`, which fills each order in 1–5 chunks over 200–2000ms with simulated slippage.
- The fill processor is the same code in both stacks.
- Manage mock accounts in the frontend under **Admin → Mock** (point `NEXT_PUBLIC_MOCK_API_URL` at port 3002).

See [`docs/MOCK_COPY_TRADING.md`](docs/MOCK_COPY_TRADING.md).

## Frontend

Next.js app in [`frontend/`](frontend):

| Route | Page |
|---|---|
| `/` | Marketing / sign-in |
| `/onboard`, `/start` | Onboarding: Magic login, Safe creation, module enable, deposit |
| `/dashboard` | Portfolio overview with equity curve |
| `/dashboard/leaders` | Leaderboard with category filters and sorting |
| `/dashboard/discover` | Whale feed and trader profiles |
| `/dashboard/trade` | Start a copy relationship and manage existing ones |
| `/dashboard/deposit` | Deposit USDC.e (wallet or MoonPay) |
| `/dashboard/settings` | Account and session-key settings |
| `/admin/mock` | Mock account tools |

`frontend/lib/api.ts` and `frontend/styles/globals.css` are imported by many components. Add to them; don't rewrite them.

## Deploying the frontend to Vercel

The Next.js app in `frontend/` deploys to Vercel. The Rust services and Redis need a host that runs long-lived Docker containers (Railway, Fly.io, a VPS), so they are not on Vercel.

1. Import the GitHub repo in Vercel and set **Root Directory** to `frontend`. Or from the CLI: `cd frontend && npx vercel --prod`.
2. Add the environment variables from [Frontend](#frontend-frontendenvlocal), with `NEXT_PUBLIC_API_URL` pointing at the hosted `api` service.
3. Add `DATABASE_URL` (Supabase **session pooler**, port 5432) for the signup counter.

The build runs `next build --webpack` because `next.config.mjs` has a custom webpack config. Type checking is currently skipped in production builds (`typescript.ignoreBuildErrors`) because of existing type errors; run `npx tsc --noEmit` in `frontend/` to see them.

### Signup counter

The hero badge on the landing page ("LIVE · N TRADERS SIGNED UP") shows `USER_COUNT_BASE` (1,523, the user count at launch) plus the rows in `users` created after `USER_COUNT_SINCE` (default `2026-11-30T00:00:00Z`). Each new account adds one.

- `frontend/app/api/user-count/route.ts` returns `{ count, live, reason? }`. `reason` is `no_database_url` or `query_failed` when the database can't be read.
- `frontend/hooks/useUserCount.ts` polls it every 20 seconds.
- `DATABASE_URL` is only read on the server. Supabase's direct host (`db.<ref>.supabase.co`) is IPv6-only and unreachable from Vercel, so use the pooler string. For least privilege, use a Postgres role that can only `SELECT` from `users`.

## Testing

```bash
cargo test --workspace         # all Rust tests
cargo test -p risk             # one crate
cargo fmt && cargo clippy      # format + lint
```

- Tests that change environment variables are serialized with a `static ENV_MUTEX`.
- `clob_ws` Redis tests are `#[ignore]` because they expect Redis on 6379.
- `POST /test/order` pushes a single order intent through the router for an end-to-end check without a leader trade.

## Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `prepared statement already exists` | You're on the transaction pooler (6543). Use port 5432. |
| `intents_published = 0` and no skip counters | Book is stale, or intent generation failed with a DEBUG-only log. Set `BOOK_STALE_MS=3600000` and `RUST_LOG=debug` on execution_engine. |
| `invalid signature` from CLOB | Market is `neg_risk` but was signed against the regular exchange. Check `markets.neg_risk`. |
| `invalid fee rate` | `markets.maker_fee_base_points` is missing or stale. |
| `breaks minimum tick size rule` | Price not on a 0.01 tick. Check `round_to_tick`. |
| `allowance: 0` on SELL / negRisk BUY | Re-run `POST /session-keys/approve` (ERC-1155 + NegRisk Adapter approvals). |
| Nothing copies for small bankrolls | `min_liquidity_usdc` defaults to $500. Lower it in the DB to match the allocation. |
| Session-key tx fails right after funding | Alchemy replication lag. Retry once after a short wait. |
| Leaderboard sync is slow / 429s | PolyVision trial rate limit (~10 req/min). Expected. |

More notes are in [`docs/`](docs).
