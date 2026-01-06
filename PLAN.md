# Polymarket Copy Trading MVP (1 Leader → 1 Follower) — Detailed Engineering Spec

This document is a **single source of truth** for the MVP: **one leader per follower**, **always-on offline trading**, **bounded-risk non-custodial delegation**, and an architecture that allows **parallel development**.

If anything here conflicts with an implementation, update this doc first.

---

## 0) Glossary (read this first)

- **Leader**: the wallet address whose positions we mirror.
- **Follower**: the user who wants to mirror the leader.
- **Leader proxy wallet**: the on-chain wallet that actually holds positions (often a Safe/proxy).
- **Follower proxy wallet**: same for follower; holds USDC and ERC-1155 positions.
- **Market token / outcome token**: the ERC-1155 token representing an outcome in a market.
- **CLOB**: central limit order book API (WS for data; REST for order placement).
- **Session key**: a *separate* keypair authorized by the follower’s smart wallet with **strict limits** (expiry + allowlist + caps).
- **Plan**: computed target deltas for follower (desired positions).
- **Intent**: a concrete order request (side/size/price/tif) generated from plan.
- **Idempotency**: processing the same event twice does not create duplicates (no double orders).

---

## 1) MVP promise + constraints

### Product promise
- “Turn copy trading on and it **keeps copying even if your laptop is closed**.”

### Hard constraints (cannot be avoided)
- **Offline automation requires a signer that can sign without the user present.**
- We cannot “avoid REST entirely”: WebSockets push updates; order placement is still HTTP submit.
- “Non-custodial” in this MVP means:
  - server does **not** hold user’s master key / seed phrase
  - server signs only with a **permissioned session key**
  - worst-case damage is **bounded by enforced caps** and **revocable**

### What we will copy (MVP)
- We copy the **leader’s on-chain position changes** (portfolio mirroring), not “API trades”.
- Only **1 leader per follower relationship**.

---

## 2) Architecture overview

```mermaid
flowchart LR
  subgraph UI[Frontend]
    A[Discover Leader]
    B[Copy Setup]
    C[Live Status]
  end

  subgraph API["API Service - Axum"]
    API1[Auth + Users]
    API2[Leader Directory]
    API3[Copy Relationship API]
    API4[Settings + Risk Caps]
    API5["Pause/Kill Switch"]
  end

  subgraph Core[Core Trading Plane]
    W1["Chain Watcher\nPolygon logs"]
    PE["Portfolio Engine\nTarget positions"]
    RE["Risk Engine\nCaps + guards"]
    EE["Execution Engine\nPrice + order intents"]
    OR["Order Router\nidempotent submit"]
    SG["Signer\nsession-key signing"]
    WS["CLOB WS Client\nbook + fills"]
    RC["Reconciler\ndrift + resync"]
  end

  subgraph Data[Data Layer]
    PG[(Postgres)]
    RD[(Redis\nCache + Streams)]
  end

  subgraph Ext[External]
    RPC[Polygon RPC WS/HTTP]
    CLOB[Polymarket CLOB\nWS + REST]
  end

  UI --> API
  API --> PG
  API --> RD

  W1 <--> RPC
  W1 --> RD
  W1 --> PG

  WS <--> CLOB
  WS --> RD

  RD --> PE
  PG --> PE
  PE --> RE
  RE --> EE
  EE --> RD
  RD --> OR
  OR --> SG
  OR --> CLOB

  RC --> PG
  RC --> RD
  RC --> RPC
  RC --> CLOB
```

---

## 3) “Offline + non-custodial” session key model (what it means concretely)

### Core idea
Instead of giving the server the follower’s master key, the follower’s **smart wallet** authorizes a **session key** that:

- expires automatically (e.g., 7 days)
- can only sign operations relevant to trading (NOT arbitrary transfers)
- is constrained by caps:
  - max per market
  - max total exposure
  - max daily loss
  - max slippage (in execution engine)
- is revocable (user can disable it)

### What must be true for this to be *actually* safe
**At least one enforcement layer must be independent of the server.**

Minimum acceptable enforcement in MVP:
1) **Server-side enforcement** (Risk Engine)
2) **Wallet/account enforcement** (Session Key policy)

If wallet-level enforcement is not possible in v0, ship with **very low caps + very short expiry** and treat it as a temporary risk.

---

## 4) Module boundaries (parallelizable)

### Project structure
All code lives in `polymarket-copy-trading/` (current directory):
- **Shared crates**: `crates/{contracts,chain,clob,portfolio,risk,signing}/`
- **Services**: `services/{api,chain_watcher,portfolio_engine,execution_engine,order_router,signer,clob_ws,reconciler}/`
- **Migrations**: `migrations/`
- **Workspace root**: `Cargo.toml` at project root

### Services
- `api` (Axum): leader directory, relationship/caps CRUD, status, pause/resume
- `chain_watcher`: Polygon logs → `LeaderDeltaV1`
- `portfolio_engine`: deltas → `RebalancePlanV1`
- `execution_engine`: plans → `OrderIntentV1`
- `order_router`: intents → sign → submit → status
- `signer`: session-key signing (HSM/KMS preferred)
- `clob_ws`: WS book + fills → cache/events
- `reconciler`: drift correction + missed log recovery

### Shared crates
- `contracts`, `portfolio`, `risk`, `chain`, `clob`, `signing`

---

## 5) Shared crate interface specifications

> **Purpose**: Define clear interfaces for each shared crate so developers can work in parallel without blocking each other.

### 5.1 `contracts` crate

**Purpose**: ERC-1155 contract types, event parsing, and address utilities.

**Public API:**
```rust
// Address types
pub type Address = alloy::primitives::Address;
pub type TokenId = String; // Polymarket token ID format

// ERC-1155 Transfer event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferEvent {
    pub operator: Address,
    pub from: Address,
    pub to: Address,
    pub token_id: TokenId,
    pub value: U256, // Amount transferred
}

// Event parsing
pub fn parse_transfer_event(log: &Log) -> Result<TransferEvent, ContractError>;

// Utilities
pub fn is_erc1155_transfer(log: &Log) -> bool;
pub fn normalize_address(addr: &str) -> Result<Address, ContractError>;
```

**Dependencies**: `alloy`, `serde`

---

### 5.2 `chain` crate

**Purpose**: Polygon RPC client wrapper, block/log fetching, WebSocket subscriptions.

**Public API:**
```rust
// RPC client trait
#[async_trait]
pub trait RpcClient: Send + Sync {
    async fn get_block_number(&self) -> Result<u64, ChainError>;
    async fn get_logs(&self, filter: LogFilter) -> Result<Vec<Log>, ChainError>;
    async fn subscribe_logs(&self, filter: LogFilter) -> Result<LogStream, ChainError>;
}

// Log filter
#[derive(Debug, Clone)]
pub struct LogFilter {
    pub from_block: Option<u64>,
    pub to_block: Option<u64>,
    pub address: Option<Address>,
    pub topics: Vec<Option<H256>>,
}

// Log stream (async iterator)
pub type LogStream = Box<dyn Stream<Item = Result<Log, ChainError>> + Send + Unpin>;

// Factory
pub fn create_rpc_client(url: &str) -> Result<impl RpcClient, ChainError>;
```

**Dependencies**: `tokio`, `alloy`, `futures` (for Stream)

---

### 5.3 `clob` crate

**Purpose**: CLOB API message types and client traits.

**Public API:**
```rust
// Message types (from Section 8)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderIntentV1 { /* ... */ }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedOrderV1 { /* ... */ }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderSubmitResultV1 { /* ... */ }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillEventV1 { /* ... */ }

// Book data
#[derive(Debug, Clone)]
pub struct BookLevel {
    pub price: Decimal,
    pub size: Decimal,
}

#[derive(Debug, Clone)]
pub struct BookSnapshot {
    pub token_id: String,
    pub best_bid: Option<BookLevel>,
    pub best_ask: Option<BookLevel>,
    pub timestamp_ms: i64,
}

// CLOB client trait (for REST API)
#[async_trait]
pub trait ClobRestClient: Send + Sync {
    async fn submit_order(&self, order: &SignedOrderV1) -> Result<OrderSubmitResultV1, ClobError>;
}

// CLOB WS client trait (for WebSocket)
#[async_trait]
pub trait ClobWsClient: Send + Sync {
    async fn subscribe_book(&self, token_id: &str) -> Result<BookStream, ClobError>;
    async fn subscribe_fills(&self) -> Result<FillStream, ClobError>;
}

pub type BookStream = Box<dyn Stream<Item = Result<BookSnapshot, ClobError>> + Send + Unpin>;
pub type FillStream = Box<dyn Stream<Item = Result<FillEventV1, ClobError>> + Send + Unpin>;
```

**Dependencies**: `serde`, `async-trait`, `futures` (for Stream), `rust_decimal` (for Decimal)

---

### 5.4 `portfolio` crate

**Purpose**: Position types, delta calculations, proportional scaling.

**Public API:**
```rust
// Position
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    pub owner_wallet: Address,
    pub token_id: String,
    pub balance: Decimal,
    pub last_block: Option<u64>,
}

// Delta
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDelta {
    pub token_id: String,
    pub market_id: String,
    pub outcome: Outcome,
    pub amount_delta: Decimal,
}

// Proportional scaling inputs
#[derive(Debug, Clone)]
pub struct ScalingInputs {
    pub follower_allocation_usdc: Decimal,
    pub leader_reference_usdc: Decimal,
    pub leader_positions: Vec<Position>,
    pub follower_positions: Vec<Position>,
    pub min_trade_size: Decimal,
}

// Proportional scaling result
#[derive(Debug, Clone)]
pub struct ScalingResult {
    pub scale: Decimal,
    pub target_deltas: Vec<PositionDelta>,
}

// Main function
pub fn compute_proportional_scaling(inputs: ScalingInputs) -> Result<ScalingResult, PortfolioError>;

// Outcome enum
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum Outcome {
    Yes,
    No,
    Other,
}
```

**Dependencies**: `serde`, `rust_decimal` (for Decimal), `alloy` (for Address)

---

### 5.5 `risk` crate

**Purpose**: Risk check types and validation logic.

**Public API:**
```rust
// Risk check context
#[derive(Debug, Clone)]
pub struct RiskCheckContext {
    pub relationship_id: Uuid,
    pub relationship_status: RelationshipStatus,
    pub session_key_valid: bool,
    pub current_exposure_per_market: HashMap<String, Decimal>,
    pub current_total_exposure: Decimal,
    pub daily_realized_pnl: Decimal,
    pub market_liquidity: Decimal,
}

// Risk limits
#[derive(Debug, Clone)]
pub struct RiskLimits {
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub min_liquidity_usdc: Decimal,
}

// Risk check result
#[derive(Debug, Clone)]
pub enum RiskCheckResult {
    Approved,
    Rejected { reason: String },
}

// Main function
pub fn check_risk(
    context: &RiskCheckContext,
    limits: &RiskLimits,
    proposed_delta: &PositionDelta,
) -> Result<RiskCheckResult, RiskError>;

// Status enum
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum RelationshipStatus {
    Active,
    Paused,
    Stopped,
}
```

**Dependencies**: `serde`, `rust_decimal`, `uuid`, `std::collections::HashMap`

---

### 5.6 `signing` crate

**Purpose**: Session key types, policy validation, signing traits.

**Public API:**
```rust
// Session key
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionKey {
    pub id: Uuid,
    pub follower_wallet_id: Uuid,
    pub public_key: String,
    pub key_handle: String,
    pub valid_from: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
    pub policy_hash: String,
}

// Session key policy
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionKeyPolicy {
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub allowed_operations: Vec<String>,
    pub expiry_days: u32,
}

// Policy validation
pub fn validate_policy_hash(policy: &SessionKeyPolicy, hash: &str) -> Result<bool, SigningError>;
pub fn compute_policy_hash(policy: &SessionKeyPolicy) -> String;

// Signing trait
#[async_trait]
pub trait Signer: Send + Sync {
    async fn sign_typed_data(
        &self,
        key_id: &Uuid,
        typed_data: &TypedData,
    ) -> Result<Signature, SigningError>;
    
    async fn validate_key(&self, key_id: &Uuid) -> Result<SessionKey, SigningError>;
}

// Typed data (EIP-712)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypedData {
    pub domain: serde_json::Value,
    pub types: serde_json::Value,
    pub message: serde_json::Value,
}

// Signature
pub type Signature = String; // Hex-encoded signature
```

**Dependencies**: `serde`, `async-trait`, `uuid`, `chrono`, `rust_decimal`, `alloy` (for EIP-712)

---

### 5.7 Implementation notes

**Common patterns:**
- All crates use `Result<T, E>` for error handling
- Error types should implement `std::error::Error` and use `thiserror`
- Use `Decimal` from `rust_decimal` for financial calculations (never `f64`)
- Use `Uuid` for IDs
- Use `Address` from `alloy` for Ethereum addresses
- All async traits use `async-trait` macro

**Error types:**
Each crate should define its own error type:
```rust
#[derive(Debug, thiserror::Error)]
pub enum ContractError {
    #[error("Invalid address: {0}")]
    InvalidAddress(String),
    // ...
}
```

**Serialization:**
- All message types implement `Serialize` and `Deserialize`
- Use `serde_json` for JSON serialization
- Use snake_case for JSON field names

---

## 6) Detailed data flow

### 5.1 Normal fast path
1. Leader changes position (ERC-1155 transfer)
2. Chain Watcher receives log (WS) and emits `LeaderDeltaV1`
3. Portfolio Engine computes target follower deltas and emits `RebalancePlanV1`
4. Execution Engine generates concrete order intents `OrderIntentV1`
5. Order Router signs (via Signer) and submits via REST
6. CLOB WS emits fills; router writes fills + final status

### 5.2 Recovery paths
- chain watcher reconnect → catch-up blocks → replay deltas (idempotent)
- WS book stale → block trading for that market + alert
- REST throttle/failure → retry with backoff; no duplicates (client_order_id unique)
- drift accumulates → reconciler emits correction plan

---

## 7) Contracts + stream semantics

### Redis Streams topics
1. `leader.delta.v1`
2. `portfolio.rebalance_plan.v1`
3. `execution.order_intent.v1`
4. `execution.order_submit_result.v1`
5. `execution.fill_event.v1`
6. `system.alert.v1`

### Rules
- Each service uses its own consumer group
- Retries via PEL reclaim
- After N failures → DLQ (`system.alert.v1`) + persist error in DB

---

## 8) Message contracts

### LeaderDeltaV1
Idempotency key: `{tx_hash}:{log_index}`

```json
{
  "schema": "LeaderDeltaV1",
  "leader_id": "uuid",
  "leader_proxy_wallet": "0x...",
  "block_number": 12345678,
  "tx_hash": "0x...",
  "log_index": 42,
  "deltas": [
    { "token_id":"pm_token_987", "market_id":"mkt_555", "outcome":"YES", "amount_delta":"12.5000" }
  ],
  "observed_at_ms": 1730000000000
}
```

### RebalancePlanV1
```json
{
  "schema": "RebalancePlanV1",
  "relationship_id": "uuid",
  "leader_id": "uuid",
  "follower_id": "uuid",
  "scale": "0.37",
  "targets": [
    {
      "token_id":"pm_token_987",
      "market_id":"mkt_555",
      "target_position":"4.6250",
      "current_position":"3.1000",
      "desired_delta":"1.5250"
    }
  ],
  "reason": "leader_delta",
  "plan_id": "uuid",
  "created_at_ms": 1730000001000
}
```

### OrderIntentV1
```json
{
  "schema":"OrderIntentV1",
  "plan_id":"uuid",
  "relationship_id":"uuid",
  "client_order_id":"uuid",
  "market_id":"mkt_555",
  "token_id":"pm_token_987",
  "side":"BUY",
  "size":"1.5000",
  "order_type":"FAK",
  "limit_price":"0.62",
  "max_slippage_bps":75,
  "expires_at_ms":1730000002500
}
```

### SignedOrderV1
```json
{
  "schema":"SignedOrderV1",
  "client_order_id":"uuid",
  "follower_proxy_wallet":"0x...",
  "typed_data": { "domain": {}, "types": {}, "message": {} },
  "signature":"0x...",
  "signing_key_id":"uuid",
  "signed_at_ms":1730000002000
}
```

### OrderSubmitResultV1
```json
{
  "schema":"OrderSubmitResultV1",
  "client_order_id":"uuid",
  "status":"ACCEPTED",
  "exchange_order_id":"pm_ord_123",
  "submitted_at_ms":1730000002100,
  "error":null
}
```

### FillEventV1
```json
{
  "schema":"FillEventV1",
  "exchange_order_id":"pm_ord_123",
  "client_order_id":"uuid",
  "token_id":"pm_token_987",
  "side":"BUY",
  "filled_size":"1.2000",
  "avg_price":"0.621",
  "fee_paid":"0.0031",
  "fill_time_ms":1730000002400
}
```

---

## 9) Algorithms (clear, step-by-step)

### 8.1 Proportional scaling (Portfolio Engine)
Inputs:
- follower allocation USDC: `A_f`
- leader reference bankroll USDC: `A_l_ref` (config or estimate)
- leader position `P_l[i]` (token units)
- follower position `P_f[i]`

Compute:
- `scale = A_f / max(A_l_ref, epsilon)`
- `target_position[i] = scale * P_l[i]`
- `desired_delta[i] = target_position[i] - P_f[i]`

Clamp:
- if `desired_delta[i] < -P_f[i]` then set to `-P_f[i]` (never sell more than you have)

Drop:
- if `abs(desired_delta[i]) < min_trade_size` ignore it.

### 8.2 Delta → OrderIntent (Execution Engine)
For each token:
- if delta > 0: BUY size=delta
- if delta < 0: SELL size=abs(delta)

Price:
- BUY: start at best_ask; apply slippage: `limit = best_ask * (1 + bps/10000)`
- SELL: `limit = best_bid * (1 - bps/10000)`

Safety:
- if book age > 1200ms → block and alert
- expires: now + 1500ms (FAK)

### 8.3 Risk checks (Risk Engine)
Reject if:
- relationship not ACTIVE
- session key invalid/expired
- per-market exposure would exceed `max_per_market_usdc`
- total exposure would exceed `max_total_exposure_usdc`
- daily realized PnL below `-max_daily_loss_usdc`
- liquidity below `min_liquidity_usdc`

---

## 10) Service implementations (what each team codes)

### API (Axum)
Endpoints (MVP):
- `GET /leaders`
- `POST /copy` (create relationship)
- `POST /copy/{id}/activate`
- `POST /copy/{id}/pause`
- `GET /copy/{id}/status`
- `POST /session-keys` (create & return public key + id)

Activation rule:
- cannot activate unless session key exists + valid.

### Chain Watcher
- WS subscribe to ERC-1155 Transfer events involving leader proxy
- dedupe by `{tx_hash, log_index}`
- upsert positions cache

### Portfolio Engine
- consumes `LeaderDeltaV1`
- computes `RebalancePlanV1`
- stores plan in DB (payload) and emits

### CLOB WS client
- maintains best bid/ask cache in Redis
- emits fills into stream or hands off to router via shared cache

### Execution Engine
- consumes plan, runs risk, emits intents

### Order Router
- inserts orders row keyed by `client_order_id`
- calls signer, then submits REST
- updates status; processes fills

Order state machine:
```mermaid
stateDiagram-v2
  [*] --> CREATED
  CREATED --> SIGNED
  CREATED --> FAILED
  SIGNED --> SUBMITTED
  SUBMITTED --> ACCEPTED
  SUBMITTED --> REJECTED
  ACCEPTED --> PARTIALLY_FILLED
  ACCEPTED --> FILLED
  ACCEPTED --> CANCELED
  ACCEPTED --> EXPIRED
  REJECTED --> [*]
  FILLED --> [*]
  FAILED --> [*]
  EXPIRED --> [*]
  CANCELED --> [*]
```

### Signer
- validates key window + revocation
- validates policy_hash matches relationship
- signs typed data

### Reconciler
- periodic sync to correct drift
- startup resync

---

## 11) Database hosting

### Postgres: Supabase (direct Postgres connections)

**Provider:** Supabase Postgres  
**Connection method:** Direct Postgres protocol (standard `postgresql://` connection strings)  
**Rust driver:** `sqlx` (with compile-time SQL checking, built-in connection pooling, and migration support)

**Connection strings:**
- **Application (pooled):** Use port `6543` with `pgbouncer=true` parameter
  - `postgresql://user:pass@db.xxx.supabase.co:6543/postgres?pgbouncer=true`
  - Handles connection pooling via PgBouncer
  - Recommended for all Rust services
- **Migrations/admin (direct):** Use port `5432`
  - `postgresql://user:pass@db.xxx.supabase.co:5432/postgres`
  - Full Postgres features, use for migrations and admin tasks

**sqlx setup:**
- Features: `runtime-tokio-native-tls`, `postgres`, `uuid`, `chrono`, `json`
- Built-in connection pooling via `PgPool`
- Compile-time SQL checking (catches errors at build time)
- Built-in migrations via `sqlx migrate`
- Type-safe queries with automatic type mapping

**Important notes:**
- All services connect via standard Postgres protocol (not REST API)
- Use pooled connection (6543) for application code
- Use direct connection (5432) for migrations
- Extensions: `pgcrypto` and `citext` are available
- Connection pooling: sqlx's `PgPool` + Supabase PgBouncer (transaction mode)
- If prepared statement issues arise with pooled connections, add `?prepare=false` to connection string or use `query()` instead of `query_as!()` macros

**Migration strategy:**
- Vendor-agnostic: uses standard Postgres features only
- Easy to migrate: change `DATABASE_URL` env var + pg_dump/restore
- No Supabase-specific features used (no Auth, Realtime, Storage)

---

## 12) Postgres schema (DDL)

> Copy/paste runnable. Uses numeric for precision and unique constraints for idempotency.

### Extensions
```sql
CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS citext;
```

### Enums
```sql
DO $$ BEGIN
  CREATE TYPE relationship_status AS ENUM ('ACTIVE','PAUSED','STOPPED');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE order_status AS ENUM
    ('CREATED','SIGNED','SUBMITTED','ACCEPTED','REJECTED','PARTIALLY_FILLED','FILLED','CANCELED','FAILED','EXPIRED');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE plan_reason AS ENUM ('leader_delta','drift_correction','manual_rebalance','startup_resync');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE side_type AS ENUM ('BUY','SELL');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TYPE outcome_type AS ENUM ('YES','NO','OTHER');
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
```

### Users & wallets
```sql
CREATE TABLE IF NOT EXISTS users (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email             citext UNIQUE,
  created_at        timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS wallets (
  id                uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id           uuid REFERENCES users(id) ON DELETE CASCADE,
  chain             text NOT NULL DEFAULT 'polygon',
  wallet_address    text NOT NULL,
  wallet_kind       text NOT NULL,
  created_at        timestamptz NOT NULL DEFAULT now(),
  UNIQUE(chain, wallet_address)
);
CREATE INDEX IF NOT EXISTS wallets_user_id_idx ON wallets(user_id);
```

### Leaders
```sql
CREATE TABLE IF NOT EXISTS leaders (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  display_name        text,
  leader_wallet_id    uuid REFERENCES wallets(id) ON DELETE SET NULL,
  leader_proxy_addr   text NOT NULL,
  source              text NOT NULL DEFAULT 'onchain',
  is_active           boolean NOT NULL DEFAULT true,
  created_at          timestamptz NOT NULL DEFAULT now(),
  UNIQUE(leader_proxy_addr)
);
CREATE INDEX IF NOT EXISTS leaders_active_idx ON leaders(is_active);
```

### Copy relationships
```sql
CREATE TABLE IF NOT EXISTS copy_relationships (
  id                        uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_user_id          uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  follower_wallet_id        uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  leader_id                 uuid NOT NULL REFERENCES leaders(id) ON DELETE CASCADE,
  status                    relationship_status NOT NULL DEFAULT 'PAUSED',

  allocation_usdc           numeric(38, 8) NOT NULL,
  leader_reference_usdc     numeric(38, 8),
  scale_mode                text NOT NULL DEFAULT 'proportional',

  max_per_market_usdc       numeric(38, 8) NOT NULL,
  max_total_exposure_usdc   numeric(38, 8) NOT NULL,
  max_daily_loss_usdc       numeric(38, 8) NOT NULL,
  max_slippage_bps          int NOT NULL DEFAULT 75,
  min_liquidity_usdc        numeric(38, 8) NOT NULL DEFAULT 500,

  session_key_id            uuid,
  session_key_required      boolean NOT NULL DEFAULT true,

  created_at                timestamptz NOT NULL DEFAULT now(),
  updated_at                timestamptz NOT NULL DEFAULT now(),

  UNIQUE(follower_wallet_id, leader_id)
);
CREATE INDEX IF NOT EXISTS copy_relationships_status_idx ON copy_relationships(status);
CREATE INDEX IF NOT EXISTS copy_relationships_leader_idx ON copy_relationships(leader_id);
```

### Session keys
```sql
CREATE TABLE IF NOT EXISTS session_keys (
  id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  follower_wallet_id  uuid NOT NULL REFERENCES wallets(id) ON DELETE CASCADE,
  public_key          text NOT NULL,
  key_handle          text NOT NULL,
  valid_from          timestamptz NOT NULL DEFAULT now(),
  valid_until         timestamptz NOT NULL,
  revoked_at          timestamptz,
  policy_hash         text NOT NULL,
  created_at          timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS session_keys_wallet_idx ON session_keys(follower_wallet_id);
CREATE INDEX IF NOT EXISTS session_keys_valid_idx ON session_keys(valid_until, revoked_at);
```

### Markets & tokens
```sql
CREATE TABLE IF NOT EXISTS markets (
  id                 text PRIMARY KEY,
  question           text,
  is_active          boolean NOT NULL DEFAULT true,
  created_at         timestamptz NOT NULL DEFAULT now(),
  updated_at         timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE IF NOT EXISTS market_tokens (
  token_id           text PRIMARY KEY,
  market_id          text NOT NULL REFERENCES markets(id) ON DELETE CASCADE,
  outcome            outcome_type NOT NULL DEFAULT 'OTHER',
  decimals           int NOT NULL DEFAULT 6
);
CREATE INDEX IF NOT EXISTS market_tokens_market_idx ON market_tokens(market_id);
```

### Positions
```sql
CREATE TABLE IF NOT EXISTS positions (
  id                 bigserial PRIMARY KEY,
  owner_wallet_addr  text NOT NULL,
  token_id           text NOT NULL REFERENCES market_tokens(token_id) ON DELETE CASCADE,
  balance            numeric(38, 8) NOT NULL,
  last_block         bigint,
  updated_at         timestamptz NOT NULL DEFAULT now(),
  UNIQUE(owner_wallet_addr, token_id)
);
CREATE INDEX IF NOT EXISTS positions_owner_idx ON positions(owner_wallet_addr);
```

### Leader deltas
```sql
CREATE TABLE IF NOT EXISTS leader_deltas (
  id                bigserial PRIMARY KEY,
  leader_id         uuid NOT NULL REFERENCES leaders(id) ON DELETE CASCADE,
  block_number      bigint NOT NULL,
  tx_hash           text NOT NULL,
  log_index         int NOT NULL,
  payload           jsonb NOT NULL,
  observed_at       timestamptz NOT NULL DEFAULT now(),
  UNIQUE(tx_hash, log_index)
);
CREATE INDEX IF NOT EXISTS leader_deltas_leader_block_idx ON leader_deltas(leader_id, block_number);
```

### Plans
```sql
CREATE TABLE IF NOT EXISTS rebalance_plans (
  id                 uuid PRIMARY KEY,
  relationship_id    uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  reason             plan_reason NOT NULL,
  created_at         timestamptz NOT NULL DEFAULT now(),
  payload            jsonb NOT NULL
);
CREATE INDEX IF NOT EXISTS rebalance_plans_rel_created_idx ON rebalance_plans(relationship_id, created_at DESC);
```

### Orders
```sql
CREATE TABLE IF NOT EXISTS orders (
  id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  client_order_id      uuid NOT NULL,
  relationship_id      uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  plan_id              uuid REFERENCES rebalance_plans(id) ON DELETE SET NULL,
  token_id             text NOT NULL REFERENCES market_tokens(token_id) ON DELETE RESTRICT,
  market_id            text NOT NULL REFERENCES markets(id) ON DELETE RESTRICT,
  side                 side_type NOT NULL,
  size                 numeric(38, 8) NOT NULL,
  limit_price          numeric(38, 8) NOT NULL,
  order_type           text NOT NULL DEFAULT 'FAK',
  max_slippage_bps     int NOT NULL,
  expires_at           timestamptz NOT NULL,

  status               order_status NOT NULL DEFAULT 'CREATED',
  exchange_order_id    text,
  last_error           text,

  created_at           timestamptz NOT NULL DEFAULT now(),
  updated_at           timestamptz NOT NULL DEFAULT now(),
  UNIQUE(client_order_id)
);
CREATE INDEX IF NOT EXISTS orders_rel_status_idx ON orders(relationship_id, status);
CREATE INDEX IF NOT EXISTS orders_exchange_idx ON orders(exchange_order_id);
```

### Fills
```sql
CREATE TABLE IF NOT EXISTS fills (
  id                   bigserial PRIMARY KEY,
  exchange_order_id    text NOT NULL,
  client_order_id      uuid,
  token_id             text NOT NULL REFERENCES market_tokens(token_id) ON DELETE RESTRICT,
  side                 side_type NOT NULL,
  filled_size          numeric(38, 8) NOT NULL,
  avg_price            numeric(38, 8) NOT NULL,
  fee_paid             numeric(38, 8) NOT NULL DEFAULT 0,
  fill_time            timestamptz NOT NULL,
  raw_payload          jsonb,
  UNIQUE(exchange_order_id, fill_time, filled_size)
);
CREATE INDEX IF NOT EXISTS fills_client_order_idx ON fills(client_order_id);
CREATE INDEX IF NOT EXISTS fills_token_time_idx ON fills(token_id, fill_time DESC);
```

### Daily risk
```sql
CREATE TABLE IF NOT EXISTS daily_risk (
  id                   bigserial PRIMARY KEY,
  relationship_id      uuid NOT NULL REFERENCES copy_relationships(id) ON DELETE CASCADE,
  day                  date NOT NULL,
  realized_pnl_usdc    numeric(38, 8) NOT NULL DEFAULT 0,
  fees_usdc            numeric(38, 8) NOT NULL DEFAULT 0,
  notional_traded_usdc numeric(38, 8) NOT NULL DEFAULT 0,
  updated_at           timestamptz NOT NULL DEFAULT now(),
  UNIQUE(relationship_id, day)
);
CREATE INDEX IF NOT EXISTS daily_risk_day_idx ON daily_risk(day);
```

### updated_at triggers
```sql
CREATE OR REPLACE FUNCTION set_updated_at()
RETURNS TRIGGER AS $$
BEGIN
  NEW.updated_at = now();
  RETURN NEW;
END; $$ LANGUAGE plpgsql;

DO $$ BEGIN
  CREATE TRIGGER copy_relationships_set_updated_at
  BEFORE UPDATE ON copy_relationships
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER orders_set_updated_at
  BEFORE UPDATE ON orders
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;

DO $$ BEGIN
  CREATE TRIGGER markets_set_updated_at
  BEFORE UPDATE ON markets
  FOR EACH ROW EXECUTE FUNCTION set_updated_at();
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
```

---

## 13) Sequence diagrams

### 13.1 Setup flow (one-time)

```mermaid
sequenceDiagram
  autonumber
  participant UI as Frontend
  participant API as API Service
  participant SG as Signer Service
  participant W as Follower Wallet/Smart Wallet
  participant PG as Postgres

  UI->>API: POST /copy (caps + allocation + leader)
  API->>PG: insert relationship (PAUSED)

  UI->>API: POST /session-keys (request)
  API->>SG: create_key_handle()
  SG-->>API: key_handle + public_key
  API->>PG: insert session_keys(valid_until, policy_hash)
  API-->>UI: session_key_id + public_key + policy

  UI->>W: User enables session key policy (one-time approval)
  W-->>UI: enablement proof

  UI->>API: POST /copy/{id}/activate (proof)
  API->>PG: set ACTIVE
  API-->>UI: ACTIVE
```

### 13.2 Order flow (per leader trade)

```mermaid
sequenceDiagram
  autonumber
  participant L as Leader Wallet
  participant RPC as Polygon RPC
  participant CW as Chain Watcher
  participant RD as Redis Streams
  participant PE as Portfolio Engine
  participant EE as Execution Engine
  participant OR as Order Router
  participant SG as Signer
  participant CLOB as Polymarket CLOB
  participant PG as Postgres

  Note over L,CLOB: Leader makes a trade on Polymarket

  L->>RPC: ERC-1155 Transfer (position change)
  RPC-->>CW: WebSocket log event

  Note over CW: Parse TransferEvent, build LeaderDeltaV1

  CW->>PG: INSERT leader_deltas (tx_hash, log_index)
  CW->>RD: XADD leader.delta.v1 {LeaderDeltaV1}

  Note over PE: Consume delta, compute rebalance plan

  RD-->>PE: XREADGROUP leader.delta.v1
  PE->>PG: SELECT follower positions, relationship
  PE->>PE: Compute scaled target positions
  PE->>PG: INSERT rebalance_plans
  PE->>RD: XADD portfolio.rebalance_plan.v1 {RebalancePlanV1}
  PE->>RD: XACK leader.delta.v1

  Note over EE: Consume plan, run risk checks, generate intent

  RD-->>EE: XREADGROUP portfolio.rebalance_plan.v1
  EE->>RD: GET book:cache:{token_id} (best bid/ask)
  EE->>PG: SELECT risk limits, daily_risk
  EE->>EE: Risk checks (caps, exposure, daily loss)

  alt Risk check passed
    EE->>RD: XADD execution.order_intent.v1 {OrderIntentV1}
  else Risk check failed
    EE->>RD: XADD system.alert.v1 {rejected reason}
  end
  EE->>RD: XACK portfolio.rebalance_plan.v1

  Note over OR: Consume intent, sign, submit order

  RD-->>OR: XREADGROUP execution.order_intent.v1
  OR->>PG: INSERT orders (status=CREATED)
  OR->>SG: sign_typed_data(session_key_id, order)
  SG->>PG: SELECT session_keys (validate not expired/revoked)
  SG-->>OR: SignedOrderV1 (signature)
  OR->>PG: UPDATE orders SET status=SIGNED
  OR->>CLOB: POST /order (SignedOrderV1)

  alt Order accepted
    CLOB-->>OR: 200 OK {exchange_order_id}
    OR->>PG: UPDATE orders SET status=ACCEPTED
    OR->>RD: XADD execution.order_submit_result.v1 {ACCEPTED}
  else Order rejected
    CLOB-->>OR: 4xx Error
    OR->>PG: UPDATE orders SET status=REJECTED
    OR->>RD: XADD execution.order_submit_result.v1 {REJECTED}
  end
  OR->>RD: XACK execution.order_intent.v1

  Note over CLOB,OR: Order fills (async via WebSocket)

  CLOB-->>OR: WebSocket fill event
  OR->>PG: INSERT fills
  OR->>PG: UPDATE orders SET status=FILLED
  OR->>PG: UPDATE positions (follower balance)
  OR->>RD: XADD execution.fill_event.v1 {FillEventV1}
```

---

## 14) Latency targets
- observed delta → submitted order: **< 1.5s p95** (market dependent)

---

## 15) Quick mental model
- Chain Watcher: **what changed**
- Portfolio Engine: **what follower should hold**
- Execution Engine: **how to trade**
- Order Router: **exactly-once placement**
- Signer: **offline signing without master-key custody**

---

## 16) Tech stack decision

### Decision: **Rust-first backend, TypeScript for frontend**

**Backend (Rust):**
- All trading-critical services: `chain_watcher`, `portfolio_engine`, `execution_engine`, `order_router`, `signer`, `clob_ws`, `reconciler`
- API service (`api`): Axum-based REST API
- Shared crates: `contracts`, `portfolio`, `risk`, `chain`, `clob`, `signing`

**Rationale:**
1. **Performance**: Sub-second latency targets require low-latency execution. Rust's zero-cost abstractions and predictable performance are critical for trading systems.
2. **Safety**: Memory safety without GC pauses is essential for financial systems handling real money.
3. **Ecosystem**: Strong async runtime (Tokio), excellent WebSocket support, mature Postgres drivers, and crypto libraries (ethers-rs, alloy).
4. **Consistency**: Single language reduces context switching, simplifies deployment, and makes code review easier.
5. **Type safety**: Rust's type system catches errors at compile time, critical for financial logic.

**Frontend (TypeScript/React):**
- Web UI for leader discovery, copy setup, status monitoring
- Can be built independently and deployed separately

**What we're NOT using:**
- Node.js backend services (would introduce GC pauses and lower performance)
- Python (too slow for real-time trading, GIL issues)
- Go (good but Rust's type system and ecosystem better for this use case)

**Exception:**
- If we need rapid prototyping of non-critical features (e.g., admin dashboards, analytics), we can add a lightweight Node.js service later. But core trading path stays Rust.

---

## 17) Build order (sequential dependencies)

### Phase 0: Foundation
**Must complete before anything else:**

0. **Project structure** (workspace setup)
   - Create Rust workspace in current directory (`polymarket-copy-trading/`)
   - Shared crates: `crates/{contracts,chain,clob,portfolio,risk,signing}`
   - Services: `services/{api,chain_watcher,portfolio_engine,execution_engine,order_router,signer,clob_ws,reconciler}`
   - Workspace `Cargo.toml` at root

1. **Database schema** (Postgres DDL from section 12)
   - Run migrations, verify constraints
   - Set up connection pooling config
   - Use `DATABASE_URL_DIRECT` (port 5432) for migrations

2. **Shared crates** (foundation for all services)
   - `contracts`: ERC-1155 ABI, event parsing, address types
   - `chain`: RPC client wrapper, block/log fetching utilities
   - `clob`: CLOB API client traits, message types
   - `portfolio`: position types, delta calculations
   - `risk`: risk check types and validation logic
   - `signing`: session key types, policy validation

3. **Redis setup**
   - Local development: `docker-compose up -d redis`
   - Connection: `redis://localhost:6379` (set `REDIS_URL` in `.env`)
   - Streams configuration (see `schemas/redis_streams.json`)
   - Consumer group setup (see `schemas/redis_streams.json`)
   - Message serialization (serde_json)
   - Production: Use Upstash Redis or Redis Cloud

**Deliverable**: All services can import shared types; no circular deps.

---

### Phase 1: Data ingestion
**Goal**: Get leader position data flowing into the system.

1. **Chain Watcher** (Sharan)
   - Polygon RPC WebSocket subscription
   - ERC-1155 Transfer event parsing
   - Deduplication by `{tx_hash, log_index}`
   - Emit `LeaderDeltaV1` to Redis stream
   - Persist to `leader_deltas` table
   - Position cache updates in Redis

2. **CLOB WS Client** (Henry)
   - WebSocket connection to Polymarket CLOB
   - Book updates → Redis cache (best bid/ask per token)
   - Fill events → stream or cache
   - Reconnection logic + catch-up

**Deliverable**: Can observe leader trades and market data in real-time.

**Testing**: Mock leader trades, verify deltas appear in stream and DB.

---

### Phase 2: Planning & risk
**Goal**: Compute what follower should do.

1. **Portfolio Engine** (Henry)
   - Consume `LeaderDeltaV1` from stream
   - Fetch current follower positions (from cache or DB)
   - Compute `RebalancePlanV1` (proportional scaling algorithm)
   - Emit plan to stream
   - Persist to `rebalance_plans` table

2. **Risk Engine** (Sharan) (integrated into Execution Engine)
   - Relationship status checks
   - Session key validation
   - Exposure caps (per-market, total)
   - Daily loss limits
   - Liquidity checks

**Deliverable**: System can generate rebalance plans from leader deltas.

**Testing**: Create test relationship, inject leader delta, verify plan generated.

---

### Phase 3: Execution
**Goal**: Place orders on Polymarket.

1. **Execution Engine**
   - Consume `RebalancePlanV1`
   - Run risk checks
   - Generate `OrderIntentV1` (price from book cache, slippage limits)
   - Emit to stream

2. **Signer**
   - Session key lookup and validation
   - Policy hash verification
   - Typed data signing (EIP-712)
   - Key storage (HSM/KMS or encrypted file for MVP)

3. **Order Router**
   - Consume `OrderIntentV1`
   - Generate `client_order_id` (UUID)
   - Call signer → get `SignedOrderV1`
   - Submit to CLOB REST API
   - Handle responses → `OrderSubmitResultV1`
   - Update `orders` table
   - Process fills from CLOB WS → `FillEventV1` → update positions

**Deliverable**: End-to-end: leader trade → follower order placed.

**Testing**: Full integration test with testnet/mock CLOB.

---

### Phase 4: API & activation
**Goal**: Users can set up and activate copy trading.

1. **API Service** (Axum)
   - `GET /leaders` (directory)
   - `POST /copy` (create relationship, PAUSED)
   - `POST /session-keys` (create session key, return policy)
   - `POST /copy/{id}/activate` (verify session key enabled, set ACTIVE)
   - `POST /copy/{id}/pause` (set PAUSED)
   - `GET /copy/{id}/status` (relationship + recent plans + orders)

**Deliverable**: Frontend can create relationships and activate them.

**Testing**: Full setup flow via API, verify activation enables trading.

---

### Phase 5: Reliability
**Goal**: Handle failures and drift.

1. **Reconciler**
   - Periodic position sync (every 5-10 minutes)
   - Compare on-chain positions vs. our records
   - Generate drift correction plans
   - Startup resync (catch up on missed events)

2. **Error handling & monitoring**
   - DLQ processing for failed messages
   - Alerting on critical failures
   - Metrics (latency, order success rate, drift)

**Deliverable**: System recovers from failures and corrects drift automatically.

---

### Phase 6: Frontend (can start in parallel after Phase 4)
1. Leader discovery UI
2. Copy setup flow
3. Status dashboard
4. Pause/resume controls

---

## 18) Parallel development plan (Henry + Sharan)

### Strategy: **Split by data flow layers**

This minimizes blocking dependencies while maintaining clear integration points.

---

### **Developer 1 (Sharan): Data & Planning Layer**

**Ownership:**
- Phase 0: Shared crates (`contracts`, `chain`, `portfolio`, `clob` message types)
- Phase 1: Chain Watcher
- Phase 2: Risk Engine (integrated into Execution Engine)
- Phase 5: Reconciler

**Key deliverables:**
- `LeaderDeltaV1` events flowing into Redis stream
- Risk checking logic ready for Execution Engine integration
- Position cache in Redis

**Integration points:**
- Must agree on Redis stream message formats (section 7) with Developer 2
- Must agree on shared crate APIs (section 5) with Developer 2
- Database schema (section 12) is shared but Developer 1 writes to `leader_deltas`, `positions`

**Can work independently once:**
- Database schema is defined
- Redis stream contracts are agreed upon
- Shared crate interfaces are stubbed

---

### **Developer 2 (Henry): Execution & API Layer**

**Ownership:**
- Phase 0: Shared crates (`risk`, `signing`)
- Phase 1: CLOB WS Client
- Phase 2: Portfolio Engine
- Phase 3: Execution Engine + Signer + Order Router
- Phase 4: API Service
- Phase 6: Frontend (if time permits)

**Key deliverables:**
- Book data cache in Redis (best bid/ask per token)
- Fill events from CLOB WebSocket
- `RebalancePlanV1` events flowing into Redis stream
- `OrderIntentV1` → `SignedOrderV1` → `OrderSubmitResultV1` flow
- REST API for relationship management
- Session key management

**Integration points:**
- Produces book data in Redis cache (consumed by Execution Engine in Phase 3)
- Produces fill events (consumed by Order Router in Phase 3)
- Produces `RebalancePlanV1` to Redis stream (consumed by Execution Engine in Phase 3)
- Writes to `orders`, `fills`, `copy_relationships`, `session_keys`, `rebalance_plans` tables
- Must agree on shared crate APIs with Developer 1
- Must agree on Redis cache key naming (e.g., `book:cache:{token_id}`) with Developer 1

**Can work independently once:**
- Database schema is defined
- Redis stream contracts are agreed upon
- Can mock `RebalancePlanV1` events for testing
- Can mock book data in Redis for testing

---

### **Coordination approach**

**Foundation phase:**
- **Both**: Pair on database schema review and shared crate interface design
- **Sharan**: Implement `contracts`, `chain`, `portfolio`, `clob` crates
- **Henry**: Implement `risk`, `signing` crates
- **Integration checkpoint**: Review shared crate APIs together, merge to main

**Data ingestion phase:**
- **Sharan**: Chain Watcher (Polygon RPC WebSocket, ERC-1155 parsing, LeaderDeltaV1 emission)
- **Henry**: CLOB WS Client (Polymarket WebSocket, book updates, fill events)
- **Daily sync**: Verify Redis stream formats and cache key naming match expectations

**Planning phase:**
- **Sharan**: Risk Engine (prep for Execution Engine integration)
- **Henry**: Portfolio Engine
- **Integration checkpoint**: End-to-end test with mocked order submission

**Execution phase:**
- **Sharan**: Help with integration testing, start Reconciler design
- **Henry**: Signer + Order Router
- **Integration checkpoint**: Real order submission to testnet/mock CLOB

**API phase:**
- **Sharan**: Reconciler
- **Henry**: API Service
- **Integration checkpoint**: Full user flow (create relationship → activate → see trades)

**Polish phase:**
- **Both**: Bug fixes, monitoring, documentation
- **Henry**: Frontend (if time)

---

### **Communication protocol**

1. **Daily standup** (15 min): What each person built yesterday, blockers, integration needs
2. **Shared crate changes**: Must be reviewed by both before merging (these are the contracts between layers)
3. **Redis stream schema changes**: Must be agreed upon (affects both sides)
4. **Database migrations**: Coordinate (both need to run them)
5. **Integration testing**: End of each week, run full flow with both developers' code

---

### **Risk mitigation**

**If Developer 1 is blocked:**
- Developer 2 can continue with mocked `RebalancePlanV1` events
- Developer 2 can help with Chain Watcher if needed

**If Developer 2 is blocked:**
- Developer 1 can continue building Risk Engine
- Developer 1 can help with Portfolio Engine if needed

**If shared crate changes needed:**
- Both developers review together
- Update this doc if interfaces change
- Maintain backward compatibility where possible

**If Redis stream format changes:**
- Both developers must update consumers/producers
- Version the streams (`v1`, `v2`) if breaking changes needed

---

### **Success criteria for parallel work**

✅ Each developer can run their services independently  
✅ Integration points are well-defined (Redis streams, shared crates, DB schema)  
✅ No circular dependencies between workstreams  
✅ Weekly integration tests pass  
✅ Both developers understand the full system flow
