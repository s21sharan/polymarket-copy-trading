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

## Architecture

See `PLAN.md` for detailed architecture, message contracts, and development plan.

## Environment Variables

Required:
- `DATABASE_URL` - Pooled Postgres connection (port 6543)
- `DATABASE_URL_DIRECT` - Direct Postgres connection (port 5432, for migrations)
- `REDIS_URL` - Redis connection (default: `redis://localhost:6379`)

Optional:
- `RUST_LOG` - Logging level (default: `info`)
- `POLYGON_RPC_URL` - Polygon RPC endpoint
- `CLOB_REST_URL` - Polymarket CLOB REST API URL
- `CLOB_WS_URL` - Polymarket CLOB WebSocket URL

## Contributing

See `PLAN.md` section 18 for parallel development guidelines.

