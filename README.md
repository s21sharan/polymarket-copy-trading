# Polymarket Copy Trading

Copy trading engine for Polymarket that mirrors leader positions in real-time.

## Prerequisites

- Rust 1.92+
- Docker & Docker Compose (for local Redis)
- Supabase account (for Postgres)

## Quick Start

### 1. Clone and setup

```bash
git clone <repo-url>
cd polymarket-copy-trading
```

### 2. Start Redis

```bash
# Using docker-compose (recommended)
docker-compose up -d redis

# Or using the helper script
./scripts/redis.sh start

# Verify it's running
docker-compose ps
# or
./scripts/redis.sh status
```

### 3. Setup Database

1. Create a Supabase project
2. Get connection strings from Supabase Dashboard → Project Settings → Database
3. Create `.env` file:

```bash
# Database (Supabase)
DATABASE_URL=postgresql://postgres:PASSWORD@db.xxxxx.supabase.co:6543/postgres?pgbouncer=true
DATABASE_URL_DIRECT=postgresql://postgres:PASSWORD@db.xxxxx.supabase.co:5432/postgres

# Redis (local)
REDIS_URL=redis://localhost:6379

# Optional: Logging
RUST_LOG=info
```

### 4. Run Database Migrations

```bash
# Install sqlx-cli if needed
cargo install sqlx-cli --features postgres

# Run migrations
sqlx migrate run --database-url "$DATABASE_URL_DIRECT"
```

### 5. Build and Run

```bash
# Build workspace
cargo build

# Run a service (example)
cargo run --bin api
```

## Development

### Project Structure

- `crates/` - Shared libraries (contracts, chain, clob, portfolio, risk, signing)
- `services/` - Individual services (api, chain_watcher, portfolio_engine, etc.)
- `migrations/` - Database migrations
- `schemas/` - JSON schemas for Redis streams
- `scripts/` - Helper scripts

### Redis Management

```bash
# Start Redis
docker-compose up -d redis
# or
./scripts/redis.sh start

# Stop Redis
docker-compose down redis
# or
./scripts/redis.sh stop

# Redis CLI
docker-compose exec redis redis-cli
# or
./scripts/redis.sh cli

# View logs
docker-compose logs -f redis
# or
./scripts/redis.sh logs
```

### Database Management

```bash
# Test connection
./scripts/setup_db.sh

# Create new migration
sqlx migrate add <migration_name>

# Run migrations
sqlx migrate run --database-url "$DATABASE_URL_DIRECT"

# Revert last migration
sqlx migrate revert --database-url "$DATABASE_URL_DIRECT"
```

## Docker Deployment (Production)

### Prerequisites

- Docker & Docker Compose v2+
- Polygon RPC WebSocket URL (from Alchemy, Infura, or QuickNode)
- Supabase Postgres database

### Quick Start

```bash
# 1. Copy environment template
cp .env.example .env

# 2. Edit .env with your values (see Environment Variables below)

# 3. Build all services
docker compose build

# 4. Start all services
docker compose up -d

# 5. Check status
docker compose ps

# 6. View logs
docker compose logs -f
```

### Services

| Service | Port | Description |
|---------|------|-------------|
| `redis` | 6379 | Message broker for inter-service communication |
| `api` | 3000 | REST API for frontend |
| `signer` | 3002 | Session key signing service |
| `chain_watcher` | - | Monitors Polygon for leader trades |
| `portfolio_engine` | - | Computes target positions |
| `execution_engine` | - | Risk checks and order generation |
| `order_router` | - | Signs and submits orders to CLOB |
| `clob_ws` | - | WebSocket client for order book |
| `reconciler` | - | Drift correction and recovery |

### Docker Commands

```bash
# Build all images
docker compose build

# Build specific service
docker compose build api

# Start all services
docker compose up -d

# Start specific services
docker compose up -d redis api signer

# Stop all services
docker compose down

# View all logs
docker compose logs -f

# View specific service logs
docker compose logs -f api chain_watcher

# Restart a service
docker compose restart api

# Check service status
docker compose ps

# Remove all containers and volumes (careful!)
docker compose down -v
```

### Health Checks

```bash
# Check API health
curl http://localhost:3000/health

# Check leaders endpoint
curl http://localhost:3000/leaders

# Check Redis
docker compose exec redis redis-cli ping
```

### Troubleshooting

**Services not starting:**
```bash
# Check logs for errors
docker compose logs api

# Verify environment variables
docker compose config
```

**Database connection issues:**
- Ensure `DATABASE_URL` uses port 5432 (direct connection)
- Check that your IP is allowed in Supabase

**Chain watcher not connecting:**
- Verify `POLYGON_WS_URL` is a valid WebSocket URL
- Check your Alchemy/Infura API key

## Architecture

See `PLAN.md` for detailed architecture, message contracts, and development plan.

## Environment Variables

### Required

| Variable | Description | Example |
|----------|-------------|---------|
| `DATABASE_URL` | Postgres connection (port 5432 for Docker) | `postgresql://user:pass@host:5432/db` |
| `POLYGON_WS_URL` | Polygon WebSocket for chain_watcher | `wss://polygon-mainnet.g.alchemy.com/v2/KEY` |
| `ENCRYPTION_KEY` | 32-byte hex key for session key encryption | `64 hex characters` |

### Optional

| Variable | Default | Description |
|----------|---------|-------------|
| `REDIS_URL` | `redis://localhost:6379` | Redis connection |
| `RUST_LOG` | `info` | Logging level (trace, debug, info, warn, error) |
| `POLYGON_RPC_URL` | - | Polygon HTTP RPC for catch-up queries |
| `POLYMARKET_API_URL` | `https://clob.polymarket.com` | CLOB REST API |
| `CLOB_WS_URL` | `wss://ws-subscriptions-clob.polymarket.com/ws/market` | CLOB WebSocket |
| `RECONCILE_INTERVAL_SECS` | `300` | Reconciler check interval |
| `CATCHUP_BLOCK_LOOKBACK` | `1000` | Blocks to scan on startup |

### Frontend (Deposit / Buy with card)

For the deposit modal and public `/deposit` page (scan QR → pay with card via MoonPay):

| Variable | Description |
|----------|-------------|
| `NEXT_PUBLIC_APP_URL` | Canonical app URL for QR deposit links (e.g. `https://app.example.com`) |
| `NEXT_PUBLIC_MOONPAY_PUBLIC_KEY` | MoonPay publishable key ([dashboard](https://dashboard.moonpay.com)) |
| `MOONPAY_SECRET_KEY` | MoonPay secret key (server-side; required to sign buy URLs when pre-filling wallet address) |

Without `MOONPAY_SECRET_KEY`, MoonPay may reject production buy URLs. Use sandbox keys (`pk_test_*` / `sk_test_*`) for development.

### Getting a Polygon WebSocket URL

1. **Alchemy** (recommended): https://alchemy.com
   - Create account → Create App → Select "Polygon Mainnet"
   - Copy: `wss://polygon-mainnet.g.alchemy.com/v2/YOUR_KEY`

2. **Infura**: https://infura.io
   - `wss://polygon-mainnet.infura.io/ws/v3/YOUR_KEY`

3. **QuickNode**: https://quicknode.com

## Contributing

See `PLAN.md` section 18 for parallel development guidelines.

