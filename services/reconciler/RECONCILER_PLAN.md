# Reconciler Service Implementation Plan

## Overview

The Reconciler service ensures data consistency between on-chain state and our database. It handles:
1. **Periodic drift correction** - Compare positions and emit correction plans
2. **Missed log recovery** - Catch up on events missed during downtime
3. **Startup resync** - Full sync when service starts

## Architecture

```
┌─────────────────────────────────────────────────────────────────┐
│                      Reconciler Service                          │
├─────────────────────────────────────────────────────────────────┤
│                                                                  │
│  ┌──────────────┐    ┌──────────────┐    ┌──────────────────┐   │
│  │   Scheduler  │───▶│  Reconciler  │───▶│  Plan Emitter    │   │
│  │  (periodic)  │    │    Core      │    │ (Redis Stream)   │   │
│  └──────────────┘    └──────────────┘    └──────────────────┘   │
│         │                   │                     │              │
│         │                   ▼                     │              │
│         │          ┌──────────────┐               │              │
│         │          │  Position    │               │              │
│         │          │  Comparator  │               │              │
│         │          └──────────────┘               │              │
│         │                   │                     │              │
│         ▼                   ▼                     ▼              │
│  ┌──────────────────────────────────────────────────────────┐   │
│  │                    Data Sources                           │   │
│  ├──────────────┬──────────────┬──────────────┬─────────────┤   │
│  │  Postgres    │  Redis       │  Polygon RPC │  CLOB API   │   │
│  │  (positions) │  (cache)     │  (on-chain)  │  (balances) │   │
│  └──────────────┴──────────────┴──────────────┴─────────────┘   │
│                                                                  │
└─────────────────────────────────────────────────────────────────┘
```

## Module Structure

```
services/reconciler/src/
├── main.rs           # Entry point, scheduler setup
├── lib.rs            # Module exports
├── config.rs         # Configuration from env
├── error.rs          # Error types
├── types.rs          # Service-specific types
├── scheduler.rs      # Periodic task scheduler
├── reconciler.rs     # Core reconciliation logic
├── position_source/
│   ├── mod.rs
│   ├── database.rs   # Read positions from Postgres
│   ├── onchain.rs    # Read positions from Polygon RPC
│   └── clob.rs       # Read balances from CLOB API (optional)
├── comparator.rs     # Compare positions, compute drift
├── plan_emitter.rs   # Emit RebalancePlanV1 to Redis
├── catchup.rs        # Missed log recovery logic
└── db.rs             # Database operations
```

## Implementation Phases

### Phase 1: Foundation (config, error, types)

**Files:** `config.rs`, `error.rs`, `types.rs`

```rust
// config.rs
pub struct Config {
    pub database_url: String,
    pub redis_url: String,
    pub polygon_rpc_url: String,

    // Scheduler settings
    pub drift_check_interval_secs: u64,      // Default: 300 (5 min)
    pub catchup_check_interval_secs: u64,    // Default: 60 (1 min)
    pub startup_resync_enabled: bool,        // Default: true

    // Thresholds
    pub drift_threshold_percent: Decimal,    // Default: 1% - ignore drift below this
    pub min_drift_size: Decimal,             // Default: 0.1 - min position diff to correct
    pub max_positions_per_run: usize,        // Default: 100 - limit per reconcile run

    // Catchup settings
    pub catchup_block_range: u64,            // Default: 1000 blocks per query
    pub max_catchup_blocks: u64,             // Default: 10000 - max blocks to scan
}

// types.rs
pub struct DriftReport {
    pub relationship_id: Uuid,
    pub leader_id: Uuid,
    pub follower_id: Uuid,
    pub drifts: Vec<PositionDrift>,
    pub computed_at: DateTime<Utc>,
}

pub struct PositionDrift {
    pub token_id: String,
    pub market_id: String,
    pub outcome: Outcome,
    pub expected_position: Decimal,    // What follower should have
    pub actual_position: Decimal,      // What follower has
    pub drift_amount: Decimal,         // expected - actual
    pub drift_percent: Decimal,        // (drift / expected) * 100
}

pub enum ReconcileReason {
    PeriodicDriftCheck,
    StartupResync,
    MissedLogRecovery,
    ManualTrigger,
}
```

**Tasks:**
- [ ] Create `Config::from_env()` with sensible defaults
- [ ] Define `ReconcilerError` enum with thiserror
- [ ] Define `DriftReport` and `PositionDrift` types
- [ ] Add tests for config parsing

---

### Phase 2: Position Sources

**Files:** `position_source/database.rs`, `position_source/onchain.rs`

#### Database Source
Read expected positions from Postgres `positions` table.

```rust
// position_source/database.rs
pub struct DatabasePositionSource {
    pool: PgPool,
}

impl DatabasePositionSource {
    /// Get all positions for a wallet address
    pub async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<Position>>;

    /// Get positions for specific tokens
    pub async fn get_positions_for_tokens(
        &self,
        wallet_addr: &str,
        token_ids: &[String]
    ) -> Result<Vec<Position>>;

    /// Get last synced block for a leader
    pub async fn get_last_synced_block(&self, leader_id: Uuid) -> Result<Option<u64>>;
}
```

#### On-chain Source
Read actual positions from Polygon RPC (ERC-1155 balanceOf).

```rust
// position_source/onchain.rs
pub struct OnchainPositionSource {
    rpc_client: Arc<dyn RpcClient>,
    ctf_contract_address: Address,
}

impl OnchainPositionSource {
    /// Get on-chain balance for a single token
    pub async fn get_balance(
        &self,
        wallet: Address,
        token_id: U256
    ) -> Result<Decimal>;

    /// Batch get balances for multiple tokens (uses multicall)
    pub async fn get_balances_batch(
        &self,
        wallet: Address,
        token_ids: &[U256]
    ) -> Result<Vec<(U256, Decimal)>>;
}
```

**Tasks:**
- [ ] Implement `DatabasePositionSource` with sqlx queries
- [ ] Implement `OnchainPositionSource` using `chain` crate
- [ ] Add multicall support for efficient batch balance queries
- [ ] Add tests with mock data

---

### Phase 3: Position Comparator

**File:** `comparator.rs`

Compares expected vs actual positions and generates drift reports.

```rust
pub struct PositionComparator {
    drift_threshold_percent: Decimal,
    min_drift_size: Decimal,
}

impl PositionComparator {
    /// Compare expected positions (from scaling) with actual positions
    pub fn compare(
        &self,
        relationship: &CopyRelationship,
        leader_positions: &[Position],
        follower_expected: &[Position],  // From DB
        follower_actual: &[Position],    // From on-chain
    ) -> DriftReport;

    /// Check if drift exceeds threshold
    fn is_significant_drift(&self, drift: &PositionDrift) -> bool;
}
```

**Algorithm:**
```
For each token in (leader_positions ∪ follower_positions):
    1. Calculate expected_follower = scale * leader_position
    2. Get actual_follower from on-chain
    3. drift = expected_follower - actual_follower
    4. If |drift| > threshold AND |drift| > min_size:
       Add to drift report
```

**Tasks:**
- [ ] Implement comparison logic
- [ ] Handle edge cases (new tokens, exited positions)
- [ ] Add percentage-based and absolute thresholds
- [ ] Add comprehensive tests

---

### Phase 4: Plan Emitter

**File:** `plan_emitter.rs`

Converts drift reports to `RebalancePlanV1` and emits to Redis stream.

```rust
pub struct PlanEmitter {
    redis: MultiplexedConnection,
    stream_name: String,  // "portfolio.rebalance_plan.v1"
}

impl PlanEmitter {
    /// Convert drift report to rebalance plan and emit
    pub async fn emit_drift_correction(
        &self,
        drift_report: DriftReport,
        reason: PlanReason,
    ) -> Result<Uuid>;  // Returns plan_id

    /// Emit multiple plans (for batch processing)
    pub async fn emit_batch(&self, plans: Vec<RebalancePlanV1>) -> Result<Vec<Uuid>>;
}
```

**Tasks:**
- [ ] Implement Redis stream XADD
- [ ] Convert DriftReport → RebalancePlanV1 with PlanReason::DriftCorrection
- [ ] Add idempotency (check if similar plan recently emitted)
- [ ] Add tests with mock Redis

---

### Phase 5: Core Reconciler

**File:** `reconciler.rs`

Orchestrates the reconciliation process.

```rust
pub struct Reconciler {
    db_source: DatabasePositionSource,
    onchain_source: OnchainPositionSource,
    comparator: PositionComparator,
    emitter: PlanEmitter,
    db: PgPool,
}

impl Reconciler {
    /// Run drift check for all active relationships
    pub async fn run_drift_check(&self) -> Result<ReconcileReport>;

    /// Run drift check for a single relationship
    pub async fn check_relationship(&self, relationship_id: Uuid) -> Result<Option<DriftReport>>;

    /// Full resync for a relationship (startup or manual)
    pub async fn full_resync(&self, relationship_id: Uuid) -> Result<RebalancePlanV1>;
}

pub struct ReconcileReport {
    pub checked_relationships: usize,
    pub drifts_found: usize,
    pub plans_emitted: usize,
    pub errors: Vec<(Uuid, ReconcilerError)>,
    pub duration_ms: u64,
}
```

**Drift Check Flow:**
```
1. Load all ACTIVE copy_relationships
2. For each relationship:
   a. Load leader positions (from DB, updated by chain_watcher)
   b. Calculate expected follower positions (proportional scaling)
   c. Load actual follower positions (from on-chain)
   d. Compare and generate drift report
   e. If significant drift: emit RebalancePlanV1
3. Return summary report
```

**Tasks:**
- [ ] Implement main reconciliation loop
- [ ] Add rate limiting (max N relationships per run)
- [ ] Add error handling (continue on single failure)
- [ ] Add metrics/logging

---

### Phase 6: Catchup Logic

**File:** `catchup.rs`

Recovers missed events during downtime.

```rust
pub struct CatchupService {
    db: PgPool,
    rpc_client: Arc<dyn RpcClient>,
    emitter: PlanEmitter,
}

impl CatchupService {
    /// Check for and process missed blocks
    pub async fn run_catchup(&self) -> Result<CatchupReport>;

    /// Get the gap between last processed block and current block
    pub async fn get_block_gap(&self, leader_id: Uuid) -> Result<Option<BlockGap>>;

    /// Scan a block range for missed events
    async fn scan_block_range(
        &self,
        leader_wallet: Address,
        from_block: u64,
        to_block: u64,
    ) -> Result<Vec<TransferEvent>>;
}

pub struct BlockGap {
    pub leader_id: Uuid,
    pub last_processed: u64,
    pub current_block: u64,
    pub gap: u64,
}

pub struct CatchupReport {
    pub leaders_checked: usize,
    pub gaps_found: usize,
    pub events_recovered: usize,
    pub blocks_scanned: u64,
}
```

**Catchup Flow:**
```
1. For each active leader:
   a. Get last_processed_block from leader_deltas table
   b. Get current_block from RPC
   c. If gap > 0:
      - Scan blocks for ERC-1155 Transfer events
      - Dedupe against existing leader_deltas
      - Process new events through chain_watcher logic
      - Or: trigger full resync for affected relationships
```

**Tasks:**
- [ ] Implement block gap detection
- [ ] Implement block range scanning (reuse chain crate)
- [ ] Add deduplication logic
- [ ] Decide: process events vs full resync (simpler)
- [ ] Add tests

---

### Phase 7: Scheduler & Main

**Files:** `scheduler.rs`, `main.rs`

```rust
// scheduler.rs
pub struct Scheduler {
    reconciler: Arc<Reconciler>,
    catchup: Arc<CatchupService>,
    config: Config,
}

impl Scheduler {
    pub async fn run(&self) -> Result<()> {
        // Startup resync
        if self.config.startup_resync_enabled {
            self.run_startup_resync().await?;
        }

        // Spawn periodic tasks
        let drift_handle = self.spawn_drift_checker();
        let catchup_handle = self.spawn_catchup_checker();

        // Wait for shutdown signal
        tokio::select! {
            _ = drift_handle => {},
            _ = catchup_handle => {},
            _ = shutdown_signal() => {},
        }

        Ok(())
    }

    fn spawn_drift_checker(&self) -> JoinHandle<()>;
    fn spawn_catchup_checker(&self) -> JoinHandle<()>;
    async fn run_startup_resync(&self) -> Result<()>;
}

// main.rs
#[tokio::main]
async fn main() -> Result<()> {
    // Init tracing
    tracing_subscriber::fmt::init();

    // Load config
    let config = Config::from_env()?;

    // Create connections
    let db = PgPool::connect(&config.database_url).await?;
    let redis = create_redis_connection(&config.redis_url).await?;
    let rpc = create_rpc_client(&config.polygon_rpc_url)?;

    // Build service
    let reconciler = build_reconciler(db.clone(), redis.clone(), rpc.clone(), &config);
    let catchup = build_catchup_service(db.clone(), rpc.clone());
    let scheduler = Scheduler::new(reconciler, catchup, config);

    // Run
    scheduler.run().await
}
```

**Tasks:**
- [ ] Implement periodic scheduler with tokio
- [ ] Add graceful shutdown handling
- [ ] Add health check endpoint (optional)
- [ ] Integration test with all components

---

## Database Queries

### Get active relationships
```sql
SELECT
    cr.id, cr.follower_user_id, cr.follower_wallet_id,
    w.wallet_address as follower_wallet_addr,
    cr.leader_id, cr.allocation_usdc, cr.leader_reference_usdc
FROM copy_relationships cr
JOIN wallets w ON w.id = cr.follower_wallet_id
WHERE cr.status = 'ACTIVE';
```

### Get positions for wallet
```sql
SELECT
    p.owner_wallet_addr, p.token_id, p.balance, p.last_block,
    mt.market_id, mt.outcome
FROM positions p
JOIN market_tokens mt ON mt.token_id = p.token_id
WHERE p.owner_wallet_addr = $1;
```

### Get last synced block for leader
```sql
SELECT MAX(block_number) as last_block
FROM leader_deltas
WHERE leader_id = $1;
```

### Record reconcile run (optional audit table)
```sql
CREATE TABLE IF NOT EXISTS reconcile_runs (
    id BIGSERIAL PRIMARY KEY,
    run_type TEXT NOT NULL,  -- 'drift_check', 'catchup', 'startup_resync'
    started_at TIMESTAMPTZ NOT NULL,
    completed_at TIMESTAMPTZ,
    relationships_checked INT,
    drifts_found INT,
    plans_emitted INT,
    errors JSONB,
    CONSTRAINT valid_run_type CHECK (run_type IN ('drift_check', 'catchup', 'startup_resync'))
);
```

---

## Testing Strategy

### Test File Structure

```
services/reconciler/src/
├── tests/                      # Integration tests
│   ├── mod.rs
│   ├── test_helpers.rs         # Shared test utilities
│   ├── reconciler_integration_test.rs
│   ├── catchup_integration_test.rs
│   └── scheduler_integration_test.rs
├── config.rs                   # Unit tests inline
├── types.rs                    # Unit tests inline
├── comparator.rs               # Unit tests inline
├── plan_emitter.rs             # Unit tests inline
├── reconciler.rs               # Unit tests inline
├── catchup.rs                  # Unit tests inline
└── position_source/
    ├── database.rs             # Unit tests inline
    └── onchain.rs              # Unit tests inline
```

---

### Mock Traits & Test Doubles

```rust
// src/test_helpers.rs (or tests/test_helpers.rs)

use async_trait::async_trait;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

// ============================================================================
// Mock Position Source Trait
// ============================================================================

#[async_trait]
pub trait PositionSource: Send + Sync {
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<Position>>;
    async fn get_balance(&self, wallet: &str, token_id: &str) -> Result<Decimal>;
}

/// Mock database position source for testing
pub struct MockDatabaseSource {
    positions: Arc<Mutex<HashMap<String, Vec<Position>>>>,
}

impl MockDatabaseSource {
    pub fn new() -> Self {
        Self {
            positions: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Pre-populate positions for a wallet
    pub fn with_positions(mut self, wallet: &str, positions: Vec<Position>) -> Self {
        self.positions.lock().unwrap().insert(wallet.to_string(), positions);
        self
    }
}

#[async_trait]
impl PositionSource for MockDatabaseSource {
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<Position>> {
        Ok(self.positions.lock().unwrap()
            .get(wallet_addr)
            .cloned()
            .unwrap_or_default())
    }

    async fn get_balance(&self, wallet: &str, token_id: &str) -> Result<Decimal> {
        let positions = self.get_positions(wallet).await?;
        Ok(positions.iter()
            .find(|p| p.token_id == token_id)
            .map(|p| p.balance)
            .unwrap_or(Decimal::ZERO))
    }
}

// ============================================================================
// Mock On-chain Source
// ============================================================================

/// Mock on-chain position source for testing
pub struct MockOnchainSource {
    balances: Arc<Mutex<HashMap<(String, String), Decimal>>>,
    should_fail: Arc<Mutex<bool>>,
}

impl MockOnchainSource {
    pub fn new() -> Self {
        Self {
            balances: Arc::new(Mutex::new(HashMap::new())),
            should_fail: Arc::new(Mutex::new(false)),
        }
    }

    /// Set balance for a wallet/token pair
    pub fn with_balance(self, wallet: &str, token_id: &str, balance: Decimal) -> Self {
        self.balances.lock().unwrap()
            .insert((wallet.to_string(), token_id.to_string()), balance);
        self
    }

    /// Configure to fail on next call (for error testing)
    pub fn set_should_fail(&self, should_fail: bool) {
        *self.should_fail.lock().unwrap() = should_fail;
    }
}

#[async_trait]
impl PositionSource for MockOnchainSource {
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<Position>> {
        if *self.should_fail.lock().unwrap() {
            return Err(ReconcilerError::RpcError("Mock RPC failure".into()));
        }

        let balances = self.balances.lock().unwrap();
        let positions: Vec<Position> = balances.iter()
            .filter(|((w, _), _)| w == wallet_addr)
            .map(|((_, token_id), balance)| Position {
                token_id: token_id.clone(),
                balance: *balance,
                ..Default::default()
            })
            .collect();
        Ok(positions)
    }

    async fn get_balance(&self, wallet: &str, token_id: &str) -> Result<Decimal> {
        if *self.should_fail.lock().unwrap() {
            return Err(ReconcilerError::RpcError("Mock RPC failure".into()));
        }

        Ok(self.balances.lock().unwrap()
            .get(&(wallet.to_string(), token_id.to_string()))
            .copied()
            .unwrap_or(Decimal::ZERO))
    }
}

// ============================================================================
// Mock Redis / Plan Emitter
// ============================================================================

/// Mock plan emitter that captures emitted plans
pub struct MockPlanEmitter {
    emitted_plans: Arc<Mutex<Vec<RebalancePlanV1>>>,
    should_fail: Arc<Mutex<bool>>,
}

impl MockPlanEmitter {
    pub fn new() -> Self {
        Self {
            emitted_plans: Arc::new(Mutex::new(Vec::new())),
            should_fail: Arc::new(Mutex::new(false)),
        }
    }

    /// Get all emitted plans (for assertions)
    pub fn get_emitted_plans(&self) -> Vec<RebalancePlanV1> {
        self.emitted_plans.lock().unwrap().clone()
    }

    /// Clear emitted plans
    pub fn clear(&self) {
        self.emitted_plans.lock().unwrap().clear();
    }

    /// Configure to fail on next emit
    pub fn set_should_fail(&self, should_fail: bool) {
        *self.should_fail.lock().unwrap() = should_fail;
    }
}

impl MockPlanEmitter {
    pub async fn emit(&self, plan: RebalancePlanV1) -> Result<Uuid> {
        if *self.should_fail.lock().unwrap() {
            return Err(ReconcilerError::RedisError("Mock Redis failure".into()));
        }
        let plan_id = plan.plan_id;
        self.emitted_plans.lock().unwrap().push(plan);
        Ok(plan_id)
    }
}

// ============================================================================
// Test Data Builders
// ============================================================================

/// Builder for creating test relationships
pub struct TestRelationshipBuilder {
    id: Uuid,
    leader_id: Uuid,
    follower_id: Uuid,
    follower_wallet: String,
    allocation_usdc: Decimal,
    leader_reference_usdc: Decimal,
}

impl TestRelationshipBuilder {
    pub fn new() -> Self {
        Self {
            id: Uuid::new_v4(),
            leader_id: Uuid::new_v4(),
            follower_id: Uuid::new_v4(),
            follower_wallet: "0xfollower".to_string(),
            allocation_usdc: dec!(1000),
            leader_reference_usdc: dec!(10000),
        }
    }

    pub fn with_scale(mut self, follower_alloc: Decimal, leader_ref: Decimal) -> Self {
        self.allocation_usdc = follower_alloc;
        self.leader_reference_usdc = leader_ref;
        self
    }

    pub fn with_follower_wallet(mut self, wallet: &str) -> Self {
        self.follower_wallet = wallet.to_string();
        self
    }

    pub fn build(self) -> CopyRelationship {
        CopyRelationship {
            id: self.id,
            follower_user_id: self.follower_id,
            follower_wallet_id: Uuid::new_v4(),
            follower_wallet_addr: self.follower_wallet,
            leader_id: self.leader_id,
            allocation_usdc: self.allocation_usdc,
            leader_reference_usdc: self.leader_reference_usdc,
        }
    }
}

/// Builder for creating test positions
pub struct TestPositionBuilder {
    token_id: String,
    market_id: String,
    outcome: Outcome,
    balance: Decimal,
    wallet_addr: String,
}

impl TestPositionBuilder {
    pub fn new(token_id: &str) -> Self {
        Self {
            token_id: token_id.to_string(),
            market_id: format!("market_{}", token_id),
            outcome: Outcome::Yes,
            balance: Decimal::ZERO,
            wallet_addr: "0xwallet".to_string(),
        }
    }

    pub fn with_balance(mut self, balance: Decimal) -> Self {
        self.balance = balance;
        self
    }

    pub fn with_outcome(mut self, outcome: Outcome) -> Self {
        self.outcome = outcome;
        self
    }

    pub fn with_wallet(mut self, wallet: &str) -> Self {
        self.wallet_addr = wallet.to_string();
        self
    }

    pub fn build(self) -> PositionWithMarket {
        PositionWithMarket {
            owner_wallet_addr: self.wallet_addr,
            token_id: self.token_id,
            balance: self.balance,
            last_block: Some(1000),
            market_id: self.market_id,
            outcome: self.outcome,
        }
    }
}
```

---

### Unit Tests by Module

#### config.rs Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::env;

    fn clear_env_vars() {
        env::remove_var("DATABASE_URL");
        env::remove_var("REDIS_URL");
        env::remove_var("POLYGON_RPC_URL");
        env::remove_var("DRIFT_CHECK_INTERVAL_SECS");
        env::remove_var("DRIFT_THRESHOLD_PERCENT");
        env::remove_var("MIN_DRIFT_SIZE");
    }

    #[test]
    fn test_config_from_env_with_defaults() {
        clear_env_vars();
        env::set_var("DATABASE_URL", "postgres://localhost/test");
        env::set_var("REDIS_URL", "redis://localhost:6379");
        env::set_var("POLYGON_RPC_URL", "https://polygon-rpc.com");

        let config = Config::from_env().unwrap();

        assert_eq!(config.drift_check_interval_secs, 300);
        assert_eq!(config.catchup_check_interval_secs, 60);
        assert_eq!(config.drift_threshold_percent, dec!(1.0));
        assert_eq!(config.min_drift_size, dec!(0.1));
        assert!(config.startup_resync_enabled);
    }

    #[test]
    fn test_config_from_env_with_custom_values() {
        clear_env_vars();
        env::set_var("DATABASE_URL", "postgres://localhost/test");
        env::set_var("REDIS_URL", "redis://localhost:6379");
        env::set_var("POLYGON_RPC_URL", "https://polygon-rpc.com");
        env::set_var("DRIFT_CHECK_INTERVAL_SECS", "600");
        env::set_var("DRIFT_THRESHOLD_PERCENT", "2.5");
        env::set_var("MIN_DRIFT_SIZE", "0.5");
        env::set_var("STARTUP_RESYNC_ENABLED", "false");

        let config = Config::from_env().unwrap();

        assert_eq!(config.drift_check_interval_secs, 600);
        assert_eq!(config.drift_threshold_percent, dec!(2.5));
        assert_eq!(config.min_drift_size, dec!(0.5));
        assert!(!config.startup_resync_enabled);
    }

    #[test]
    fn test_config_missing_required_vars() {
        clear_env_vars();
        // Missing DATABASE_URL
        env::set_var("REDIS_URL", "redis://localhost:6379");

        let result = Config::from_env();
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn test_config_invalid_decimal() {
        clear_env_vars();
        env::set_var("DATABASE_URL", "postgres://localhost/test");
        env::set_var("REDIS_URL", "redis://localhost:6379");
        env::set_var("POLYGON_RPC_URL", "https://polygon-rpc.com");
        env::set_var("DRIFT_THRESHOLD_PERCENT", "not_a_number");

        let result = Config::from_env();
        assert!(result.is_err());
    }
}
```

#### types.rs Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_drift_report_creation() {
        let report = DriftReport {
            relationship_id: Uuid::new_v4(),
            leader_id: Uuid::new_v4(),
            follower_id: Uuid::new_v4(),
            drifts: vec![],
            computed_at: Utc::now(),
        };

        assert!(report.drifts.is_empty());
    }

    #[test]
    fn test_position_drift_calculation() {
        let drift = PositionDrift {
            token_id: "token_1".to_string(),
            market_id: "market_1".to_string(),
            outcome: Outcome::Yes,
            expected_position: dec!(100),
            actual_position: dec!(95),
            drift_amount: dec!(5),
            drift_percent: dec!(5.0),
        };

        assert_eq!(drift.drift_amount, dec!(5));
        assert_eq!(drift.drift_percent, dec!(5.0));
    }

    #[test]
    fn test_position_drift_negative_drift() {
        // Follower has MORE than expected
        let drift = PositionDrift {
            token_id: "token_1".to_string(),
            market_id: "market_1".to_string(),
            outcome: Outcome::Yes,
            expected_position: dec!(100),
            actual_position: dec!(110),
            drift_amount: dec!(-10),  // Negative = need to sell
            drift_percent: dec!(-10.0),
        };

        assert!(drift.drift_amount < Decimal::ZERO);
    }

    #[test]
    fn test_drift_report_serialization() {
        let report = DriftReport {
            relationship_id: Uuid::nil(),
            leader_id: Uuid::nil(),
            follower_id: Uuid::nil(),
            drifts: vec![PositionDrift {
                token_id: "token_1".to_string(),
                market_id: "market_1".to_string(),
                outcome: Outcome::Yes,
                expected_position: dec!(100),
                actual_position: dec!(95),
                drift_amount: dec!(5),
                drift_percent: dec!(5.0),
            }],
            computed_at: Utc::now(),
        };

        let json = serde_json::to_string(&report).unwrap();
        let parsed: DriftReport = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.drifts.len(), 1);
        assert_eq!(parsed.drifts[0].drift_amount, dec!(5));
    }

    #[test]
    fn test_reconcile_reason_display() {
        assert_eq!(ReconcileReason::PeriodicDriftCheck.to_string(), "periodic_drift_check");
        assert_eq!(ReconcileReason::StartupResync.to_string(), "startup_resync");
        assert_eq!(ReconcileReason::MissedLogRecovery.to_string(), "missed_log_recovery");
        assert_eq!(ReconcileReason::ManualTrigger.to_string(), "manual_trigger");
    }
}
```

#### comparator.rs Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn make_comparator(threshold_pct: Decimal, min_size: Decimal) -> PositionComparator {
        PositionComparator::new(threshold_pct, min_size)
    }

    fn make_relationship(scale: Decimal) -> CopyRelationship {
        TestRelationshipBuilder::new()
            .with_scale(scale * dec!(1000), dec!(1000))  // scale = alloc / ref
            .build()
    }

    fn make_position(token_id: &str, balance: Decimal) -> PositionWithMarket {
        TestPositionBuilder::new(token_id)
            .with_balance(balance)
            .build()
    }

    // ==================== No Drift Tests ====================

    #[test]
    fn test_compare_no_drift_exact_match() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1)); // 10% scale

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_expected = vec![make_position("token_1", dec!(10))];  // 10% of 100
        let follower_actual = vec![make_position("token_1", dec!(10))];    // Exact match

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        assert!(report.drifts.is_empty());
    }

    #[test]
    fn test_compare_no_drift_empty_positions() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1));

        let report = comparator.compare(
            &relationship,
            &[],  // No leader positions
            &[],  // No expected
            &[],  // No actual
        );

        assert!(report.drifts.is_empty());
    }

    // ==================== Drift Below Threshold Tests ====================

    #[test]
    fn test_compare_drift_below_percent_threshold() {
        let comparator = make_comparator(dec!(5.0), dec!(0.1)); // 5% threshold
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_expected = vec![make_position("token_1", dec!(10))];
        let follower_actual = vec![make_position("token_1", dec!(9.8))];  // 2% drift

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        // 2% drift is below 5% threshold
        assert!(report.drifts.is_empty());
    }

    #[test]
    fn test_compare_drift_below_min_size() {
        let comparator = make_comparator(dec!(1.0), dec!(1.0)); // min size 1.0
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_expected = vec![make_position("token_1", dec!(10))];
        let follower_actual = vec![make_position("token_1", dec!(9.5))];  // 0.5 drift

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        // 0.5 drift is below 1.0 min size
        assert!(report.drifts.is_empty());
    }

    // ==================== Significant Drift Tests ====================

    #[test]
    fn test_compare_significant_positive_drift() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_expected = vec![make_position("token_1", dec!(10))];
        let follower_actual = vec![make_position("token_1", dec!(8))];  // Missing 2 tokens

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].drift_amount, dec!(2));  // Need to buy 2
        assert_eq!(report.drifts[0].expected_position, dec!(10));
        assert_eq!(report.drifts[0].actual_position, dec!(8));
    }

    #[test]
    fn test_compare_significant_negative_drift() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_expected = vec![make_position("token_1", dec!(10))];
        let follower_actual = vec![make_position("token_1", dec!(15))];  // Has 5 extra

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].drift_amount, dec!(-5));  // Need to sell 5
    }

    // ==================== New/Exited Position Tests ====================

    #[test]
    fn test_compare_new_position_leader_only() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_expected = vec![];  // Follower doesn't have it yet
        let follower_actual = vec![];

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].expected_position, dec!(10));  // Should have 10% of 100
        assert_eq!(report.drifts[0].actual_position, dec!(0));
        assert_eq!(report.drifts[0].drift_amount, dec!(10));
    }

    #[test]
    fn test_compare_exited_position_follower_still_has() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![];  // Leader exited
        let follower_expected = vec![];
        let follower_actual = vec![make_position("token_1", dec!(10))];  // Follower still has

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].expected_position, dec!(0));
        assert_eq!(report.drifts[0].actual_position, dec!(10));
        assert_eq!(report.drifts[0].drift_amount, dec!(-10));  // Need to sell all
    }

    // ==================== Multiple Positions Tests ====================

    #[test]
    fn test_compare_multiple_positions_mixed_drift() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![
            make_position("token_1", dec!(100)),
            make_position("token_2", dec!(200)),
            make_position("token_3", dec!(50)),
        ];
        let follower_expected = vec![
            make_position("token_1", dec!(10)),
            make_position("token_2", dec!(20)),
            make_position("token_3", dec!(5)),
        ];
        let follower_actual = vec![
            make_position("token_1", dec!(10)),   // No drift
            make_position("token_2", dec!(15)),   // -5 drift (under)
            make_position("token_3", dec!(8)),    // +3 drift (over)
        ];

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        // Should have 2 drifts (token_2 and token_3)
        assert_eq!(report.drifts.len(), 2);

        let token_2_drift = report.drifts.iter().find(|d| d.token_id == "token_2").unwrap();
        assert_eq!(token_2_drift.drift_amount, dec!(5));  // Need to buy 5

        let token_3_drift = report.drifts.iter().find(|d| d.token_id == "token_3").unwrap();
        assert_eq!(token_3_drift.drift_amount, dec!(-3));  // Need to sell 3
    }

    // ==================== Edge Cases ====================

    #[test]
    fn test_compare_zero_expected_position() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));
        let relationship = make_relationship(dec!(0.0));  // 0% scale

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_actual = vec![make_position("token_1", dec!(5))];

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &[],
            &follower_actual,
        );

        // Expected is 0, actual is 5, should sell all
        assert_eq!(report.drifts.len(), 1);
        assert_eq!(report.drifts[0].drift_amount, dec!(-5));
    }

    #[test]
    fn test_compare_very_small_drift_at_boundary() {
        let comparator = make_comparator(dec!(1.0), dec!(0.1));  // 1% threshold, 0.1 min
        let relationship = make_relationship(dec!(0.1));

        let leader_positions = vec![make_position("token_1", dec!(1000))];
        let follower_expected = vec![make_position("token_1", dec!(100))];
        let follower_actual = vec![make_position("token_1", dec!(99.0))];  // 1% drift exactly

        let report = comparator.compare(
            &relationship,
            &leader_positions,
            &follower_expected,
            &follower_actual,
        );

        // At exactly 1% threshold - behavior depends on > vs >=
        // Assuming > threshold means this should NOT be flagged
        // Adjust assertion based on actual implementation
    }
}
```

#### plan_emitter.rs Tests

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[tokio::test]
    async fn test_emit_drift_correction_plan() {
        let mock_emitter = MockPlanEmitter::new();

        let drift_report = DriftReport {
            relationship_id: Uuid::new_v4(),
            leader_id: Uuid::new_v4(),
            follower_id: Uuid::new_v4(),
            drifts: vec![PositionDrift {
                token_id: "token_1".to_string(),
                market_id: "market_1".to_string(),
                outcome: Outcome::Yes,
                expected_position: dec!(100),
                actual_position: dec!(90),
                drift_amount: dec!(10),
                drift_percent: dec!(10.0),
            }],
            computed_at: Utc::now(),
        };

        let plan_id = mock_emitter.emit_drift_correction(
            drift_report,
            PlanReason::DriftCorrection,
        ).await.unwrap();

        let emitted = mock_emitter.get_emitted_plans();
        assert_eq!(emitted.len(), 1);
        assert_eq!(emitted[0].plan_id, plan_id);
        assert_eq!(emitted[0].reason, PlanReason::DriftCorrection);
        assert_eq!(emitted[0].targets.len(), 1);
        assert_eq!(emitted[0].targets[0].desired_delta, dec!(10));
    }

    #[tokio::test]
    async fn test_emit_empty_drift_report() {
        let mock_emitter = MockPlanEmitter::new();

        let drift_report = DriftReport {
            relationship_id: Uuid::new_v4(),
            leader_id: Uuid::new_v4(),
            follower_id: Uuid::new_v4(),
            drifts: vec![],  // No drifts
            computed_at: Utc::now(),
        };

        // Should not emit anything for empty drift report
        let result = mock_emitter.emit_drift_correction(
            drift_report,
            PlanReason::DriftCorrection,
        ).await;

        // Depending on implementation: either return None or don't add to list
        assert!(mock_emitter.get_emitted_plans().is_empty());
    }

    #[tokio::test]
    async fn test_emit_handles_redis_failure() {
        let mock_emitter = MockPlanEmitter::new();
        mock_emitter.set_should_fail(true);

        let drift_report = DriftReport {
            relationship_id: Uuid::new_v4(),
            leader_id: Uuid::new_v4(),
            follower_id: Uuid::new_v4(),
            drifts: vec![PositionDrift {
                token_id: "token_1".to_string(),
                market_id: "market_1".to_string(),
                outcome: Outcome::Yes,
                expected_position: dec!(100),
                actual_position: dec!(90),
                drift_amount: dec!(10),
                drift_percent: dec!(10.0),
            }],
            computed_at: Utc::now(),
        };

        let result = mock_emitter.emit_drift_correction(
            drift_report,
            PlanReason::DriftCorrection,
        ).await;

        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), ReconcilerError::RedisError(_)));
    }

    #[tokio::test]
    async fn test_emit_multiple_plans_batch() {
        let mock_emitter = MockPlanEmitter::new();

        let plans: Vec<RebalancePlanV1> = (0..5).map(|i| {
            RebalancePlanV1::new(
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                dec!(0.1),
                vec![TargetPositionItem {
                    token_id: format!("token_{}", i),
                    market_id: format!("market_{}", i),
                    outcome: Outcome::Yes,
                    target_position: dec!(100),
                    current_position: dec!(90),
                    desired_delta: dec!(10),
                }],
                PlanReason::DriftCorrection,
                None,
                None,
            )
        }).collect();

        let plan_ids = mock_emitter.emit_batch(plans).await.unwrap();

        assert_eq!(plan_ids.len(), 5);
        assert_eq!(mock_emitter.get_emitted_plans().len(), 5);
    }
}
```

---

### Integration Tests

```rust
// tests/reconciler_integration_test.rs

use reconciler::*;
use rust_decimal_macros::dec;
use uuid::Uuid;

/// Full integration test: DB source → Comparator → Emitter
#[tokio::test]
async fn test_full_reconciliation_flow_with_drift() {
    // Setup mock sources
    let db_source = MockDatabaseSource::new()
        .with_positions("0xleader", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(100)).build(),
        ])
        .with_positions("0xfollower", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(8)).build(),  // Expected: 10
        ]);

    let onchain_source = MockOnchainSource::new()
        .with_balance("0xfollower", "token_1", dec!(8));

    let mock_emitter = MockPlanEmitter::new();

    let relationship = TestRelationshipBuilder::new()
        .with_scale(dec!(100), dec!(1000))  // 10% scale
        .with_follower_wallet("0xfollower")
        .build();

    // Build reconciler with mocks
    let reconciler = Reconciler::new(
        Arc::new(db_source),
        Arc::new(onchain_source),
        PositionComparator::new(dec!(1.0), dec!(0.1)),
        Arc::new(mock_emitter.clone()),
    );

    // Run reconciliation
    let result = reconciler.check_relationship(relationship.id).await.unwrap();

    // Verify drift was detected
    assert!(result.is_some());
    let drift_report = result.unwrap();
    assert_eq!(drift_report.drifts.len(), 1);
    assert_eq!(drift_report.drifts[0].drift_amount, dec!(2));

    // Verify plan was emitted
    let emitted = mock_emitter.get_emitted_plans();
    assert_eq!(emitted.len(), 1);
    assert_eq!(emitted[0].targets[0].desired_delta, dec!(2));
}

#[tokio::test]
async fn test_full_reconciliation_flow_no_drift() {
    let db_source = MockDatabaseSource::new()
        .with_positions("0xleader", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(100)).build(),
        ])
        .with_positions("0xfollower", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(10)).build(),
        ]);

    let onchain_source = MockOnchainSource::new()
        .with_balance("0xfollower", "token_1", dec!(10));

    let mock_emitter = MockPlanEmitter::new();

    let relationship = TestRelationshipBuilder::new()
        .with_scale(dec!(100), dec!(1000))
        .with_follower_wallet("0xfollower")
        .build();

    let reconciler = Reconciler::new(
        Arc::new(db_source),
        Arc::new(onchain_source),
        PositionComparator::new(dec!(1.0), dec!(0.1)),
        Arc::new(mock_emitter.clone()),
    );

    let result = reconciler.check_relationship(relationship.id).await.unwrap();

    // No drift detected
    assert!(result.is_none());

    // No plan emitted
    assert!(mock_emitter.get_emitted_plans().is_empty());
}

#[tokio::test]
async fn test_reconciliation_handles_rpc_failure() {
    let db_source = MockDatabaseSource::new()
        .with_positions("0xleader", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(100)).build(),
        ]);

    let onchain_source = MockOnchainSource::new();
    onchain_source.set_should_fail(true);  // Simulate RPC failure

    let mock_emitter = MockPlanEmitter::new();

    let relationship = TestRelationshipBuilder::new()
        .with_follower_wallet("0xfollower")
        .build();

    let reconciler = Reconciler::new(
        Arc::new(db_source),
        Arc::new(onchain_source),
        PositionComparator::new(dec!(1.0), dec!(0.1)),
        Arc::new(mock_emitter.clone()),
    );

    let result = reconciler.check_relationship(relationship.id).await;

    // Should return error
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), ReconcilerError::RpcError(_)));
}

#[tokio::test]
async fn test_run_drift_check_multiple_relationships() {
    let db_source = MockDatabaseSource::new()
        .with_positions("0xleader1", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(100)).build(),
        ])
        .with_positions("0xleader2", vec![
            TestPositionBuilder::new("token_2").with_balance(dec!(200)).build(),
        ])
        .with_positions("0xfollower1", vec![
            TestPositionBuilder::new("token_1").with_balance(dec!(5)).build(),  // Drift
        ])
        .with_positions("0xfollower2", vec![
            TestPositionBuilder::new("token_2").with_balance(dec!(20)).build(),  // No drift
        ]);

    let onchain_source = MockOnchainSource::new()
        .with_balance("0xfollower1", "token_1", dec!(5))
        .with_balance("0xfollower2", "token_2", dec!(20));

    let mock_emitter = MockPlanEmitter::new();

    // Setup with multiple relationships
    let relationships = vec![
        TestRelationshipBuilder::new()
            .with_scale(dec!(100), dec!(1000))
            .with_follower_wallet("0xfollower1")
            .build(),
        TestRelationshipBuilder::new()
            .with_scale(dec!(100), dec!(1000))
            .with_follower_wallet("0xfollower2")
            .build(),
    ];

    let reconciler = Reconciler::new(
        Arc::new(db_source),
        Arc::new(onchain_source),
        PositionComparator::new(dec!(1.0), dec!(0.1)),
        Arc::new(mock_emitter.clone()),
    );

    let report = reconciler.run_drift_check().await.unwrap();

    assert_eq!(report.checked_relationships, 2);
    assert_eq!(report.drifts_found, 1);  // Only follower1 has drift
    assert_eq!(report.plans_emitted, 1);
}
```

---

### Catchup Integration Tests

```rust
// tests/catchup_integration_test.rs

#[tokio::test]
async fn test_catchup_detects_block_gap() {
    let mock_db = MockDatabase::new()
        .with_last_synced_block(Uuid::nil(), 1000);

    let mock_rpc = MockRpcClient::new()
        .with_current_block(1500);

    let catchup = CatchupService::new(mock_db, mock_rpc);

    let gap = catchup.get_block_gap(Uuid::nil()).await.unwrap();

    assert!(gap.is_some());
    let gap = gap.unwrap();
    assert_eq!(gap.last_processed, 1000);
    assert_eq!(gap.current_block, 1500);
    assert_eq!(gap.gap, 500);
}

#[tokio::test]
async fn test_catchup_no_gap() {
    let mock_db = MockDatabase::new()
        .with_last_synced_block(Uuid::nil(), 1500);

    let mock_rpc = MockRpcClient::new()
        .with_current_block(1500);

    let catchup = CatchupService::new(mock_db, mock_rpc);

    let gap = catchup.get_block_gap(Uuid::nil()).await.unwrap();

    assert!(gap.is_none());
}

#[tokio::test]
async fn test_catchup_recovers_missed_events() {
    let leader_id = Uuid::new_v4();

    let mock_db = MockDatabase::new()
        .with_last_synced_block(leader_id, 1000);

    let mock_rpc = MockRpcClient::new()
        .with_current_block(1010)
        .with_transfer_events(vec![
            MockTransferEvent::new(1005, "0xleader", "token_1", dec!(10)),
            MockTransferEvent::new(1008, "0xleader", "token_2", dec!(20)),
        ]);

    let mock_emitter = MockPlanEmitter::new();

    let catchup = CatchupService::new(mock_db, mock_rpc, mock_emitter.clone());

    let report = catchup.run_catchup().await.unwrap();

    assert_eq!(report.gaps_found, 1);
    assert_eq!(report.events_recovered, 2);
    assert_eq!(report.blocks_scanned, 10);
}
```

---

### Scheduler Integration Tests

```rust
// tests/scheduler_integration_test.rs

#[tokio::test]
async fn test_scheduler_runs_startup_resync() {
    let mock_reconciler = Arc::new(MockReconciler::new());
    let mock_catchup = Arc::new(MockCatchupService::new());

    let config = Config {
        startup_resync_enabled: true,
        drift_check_interval_secs: 60,
        ..Default::default()
    };

    let scheduler = Scheduler::new(mock_reconciler.clone(), mock_catchup, config);

    // Run with timeout
    tokio::time::timeout(Duration::from_millis(100), scheduler.run()).await.ok();

    // Verify startup resync was called
    assert!(mock_reconciler.startup_resync_called());
}

#[tokio::test]
async fn test_scheduler_periodic_drift_check() {
    let mock_reconciler = Arc::new(MockReconciler::new());
    let mock_catchup = Arc::new(MockCatchupService::new());

    let config = Config {
        startup_resync_enabled: false,
        drift_check_interval_secs: 1,  // 1 second for fast testing
        ..Default::default()
    };

    let scheduler = Scheduler::new(mock_reconciler.clone(), mock_catchup, config);

    // Run for 2.5 seconds
    tokio::time::timeout(Duration::from_millis(2500), scheduler.run()).await.ok();

    // Should have run drift check at least twice
    assert!(mock_reconciler.drift_check_count() >= 2);
}

#[tokio::test]
async fn test_scheduler_graceful_shutdown() {
    let mock_reconciler = Arc::new(MockReconciler::new());
    let mock_catchup = Arc::new(MockCatchupService::new());

    let config = Config::default();

    let scheduler = Scheduler::new(mock_reconciler, mock_catchup, config);

    let handle = tokio::spawn(async move {
        scheduler.run().await
    });

    // Give it time to start
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Send shutdown signal (implementation-dependent)
    // ...

    // Should complete gracefully
    let result = tokio::time::timeout(Duration::from_secs(1), handle).await;
    assert!(result.is_ok());
}
```

---

### Test Scenarios Summary

| Scenario | Type | Description |
|----------|------|-------------|
| No drift exact match | Unit | Leader/follower perfectly in sync |
| Drift below threshold | Unit | Small drift ignored |
| Significant positive drift | Unit | Follower under-positioned |
| Significant negative drift | Unit | Follower over-positioned |
| New position | Unit | Leader has, follower doesn't |
| Exited position | Unit | Leader exited, follower still has |
| Multiple positions mixed | Unit | Some drift, some no drift |
| Full reconciliation with drift | Integration | End-to-end with mock sources |
| Full reconciliation no drift | Integration | End-to-end, no plan emitted |
| RPC failure handling | Integration | Graceful error handling |
| Multiple relationships | Integration | Batch processing |
| Block gap detection | Integration | Catchup finds gaps |
| Missed event recovery | Integration | Catchup processes events |
| Scheduler startup resync | Integration | Runs on startup if enabled |
| Scheduler periodic check | Integration | Runs on schedule |
| Graceful shutdown | Integration | Clean shutdown handling |

---

## Configuration Defaults

| Variable | Default | Description |
|----------|---------|-------------|
| `DRIFT_CHECK_INTERVAL_SECS` | 300 | How often to check for drift (5 min) |
| `CATCHUP_CHECK_INTERVAL_SECS` | 60 | How often to check for missed blocks |
| `DRIFT_THRESHOLD_PERCENT` | 1.0 | Ignore drift below this % |
| `MIN_DRIFT_SIZE` | 0.1 | Minimum absolute drift to correct |
| `MAX_POSITIONS_PER_RUN` | 100 | Limit positions checked per run |
| `STARTUP_RESYNC_ENABLED` | true | Run full resync on startup |
| `CATCHUP_BLOCK_RANGE` | 1000 | Blocks to scan per catchup query |
| `MAX_CATCHUP_BLOCKS` | 10000 | Max blocks to scan in catchup |

---

## Implementation Order

1. **Week 1: Foundation**
   - [ ] config.rs, error.rs, types.rs
   - [ ] position_source/database.rs
   - [ ] Basic tests

2. **Week 2: Position Sources & Comparator**
   - [ ] position_source/onchain.rs
   - [ ] comparator.rs
   - [ ] Unit tests for comparison logic

3. **Week 3: Core Reconciler**
   - [ ] plan_emitter.rs
   - [ ] reconciler.rs
   - [ ] Integration tests

4. **Week 4: Scheduler & Catchup**
   - [ ] catchup.rs
   - [ ] scheduler.rs
   - [ ] main.rs
   - [ ] End-to-end tests

---

## Open Questions

1. **Catchup strategy**: Process individual events or trigger full resync?
   - Full resync is simpler but may cause unnecessary trades
   - Event processing is more accurate but complex

2. **On-chain source**: Use direct RPC or index from The Graph?
   - Direct RPC is simpler, no external dependency
   - The Graph is faster for batch queries

3. **Audit logging**: Add reconcile_runs table for debugging?
   - Pro: Useful for monitoring and debugging
   - Con: Extra complexity and storage

4. **Rate limiting**: How to handle many relationships?
   - Process in batches with delays
   - Priority queue based on last check time

---

## Dependencies

```toml
[dependencies]
tokio = { version = "1", features = ["full"] }
sqlx = { version = "0.7", features = ["runtime-tokio", "postgres", "uuid", "chrono"] }
redis = { version = "0.25", features = ["tokio-comp"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rust_decimal = { version = "1", features = ["serde-with-str"] }
uuid = { version = "1", features = ["v4", "serde"] }
chrono = { version = "0.4", features = ["serde"] }
thiserror = "1"
tracing = "0.1"
tracing-subscriber = "0.3"

# Workspace dependencies
chain = { path = "../../crates/chain" }
contracts = { path = "../../crates/contracts" }
portfolio = { path = "../../crates/portfolio" }
```
