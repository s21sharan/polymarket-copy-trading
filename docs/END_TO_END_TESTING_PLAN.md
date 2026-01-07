# End-to-End Testing Plan (Real Environment)

## Overview

This document outlines the strategy for running real end-to-end tests with multiple accounts on Polygon testnet/mainnet and Polymarket testnet/production environments.

**Goal**: Verify the complete copy trading flow works correctly with real blockchain and exchange interactions.

---

## Test Environment Strategy

### Environment Options

1. **Polygon Testnet + Polymarket Testnet** (Recommended for initial testing)
   - No real money at risk
   - Can test full flow safely
   - May have limited liquidity

2. **Polygon Mainnet + Polymarket Testnet** (If testnet unavailable)
   - Real gas costs (small amounts)
   - Real blockchain, test exchange
   - More realistic conditions

3. **Polygon Mainnet + Polymarket Production** (Final validation)
   - Real money, real trades
   - Use very small amounts
   - Only after all other tests pass

---

## Test Account Setup

### Required Accounts

#### Leader Account
- **Purpose**: Simulates the trader being copied
- **Requirements**:
  - Polygon wallet with MATIC for gas
  - USDC on Polygon for trading
  - Active on Polymarket
  - Known wallet address for Chain Watcher to monitor

#### Follower Account 1 (Primary Test)
- **Purpose**: Main test account for copy trading
- **Requirements**:
  - Polygon wallet with MATIC for gas
  - USDC on Polygon (test amount: $100-500)
  - Session key configured
  - Copy relationship created and activated

#### Follower Account 2 (Edge Cases)
- **Purpose**: Test multiple followers, different scales
- **Requirements**:
  - Same as Follower 1
  - Different allocation amount
  - Different risk caps

#### Follower Account 3 (Failure Scenarios)
- **Purpose**: Test error handling, rejections
- **Requirements**:
  - Insufficient balance scenarios
  - Invalid session keys
  - Paused relationships

---

## Test Account Management

### Account Creation Script

```bash
#!/bin/bash
# scripts/setup_test_accounts.sh

# Create test accounts using environment variables
export LEADER_WALLET="0x..."
export FOLLOWER_1_WALLET="0x..."
export FOLLOWER_2_WALLET="0x..."
export FOLLOWER_3_WALLET="0x..."

# Fund accounts (if on testnet)
# Use faucets or transfer from main account
```

### Account Configuration File

```yaml
# test_accounts.yaml
accounts:
  leader:
    wallet_address: "0x..."
    private_key_env: "LEADER_PRIVATE_KEY"  # Never commit!
    display_name: "Test Leader"
    initial_usdc: 10000.0
    
  followers:
    - id: "follower_1"
      wallet_address: "0x..."
      private_key_env: "FOLLOWER_1_PRIVATE_KEY"
      user_email: "test_follower_1@example.com"
      allocation_usdc: 1000.0
      leader_reference_usdc: 10000.0
      max_per_market_usdc: 500.0
      max_total_exposure_usdc: 2000.0
      max_daily_loss_usdc: 100.0
      
    - id: "follower_2"
      wallet_address: "0x..."
      private_key_env: "FOLLOWER_2_PRIVATE_KEY"
      user_email: "test_follower_2@example.com"
      allocation_usdc: 500.0
      leader_reference_usdc: 10000.0
      max_per_market_usdc: 250.0
      max_total_exposure_usdc: 1000.0
      max_daily_loss_usdc: 50.0
```

---

## Test Scenarios

### Scenario 1: Basic Copy Trade (Happy Path)

**Setup:**
1. Leader has 100 tokens of `pm_token_987`
2. Follower 1 has 0 tokens, 1000 USDC allocation
3. Relationship ACTIVE, session key valid

**Steps:**
1. Leader buys 12.5 tokens on Polymarket (manual trade)
2. Wait for Chain Watcher to detect
3. Verify LeaderDeltaV1 in Redis stream
4. Verify RebalancePlanV1 generated (target: 1.25 tokens)
5. Verify OrderIntentV1 created
6. Verify order submitted to Polymarket
7. Verify order accepted
8. Wait for fill (or simulate)
9. Verify follower position updated (1.25 tokens)
10. Verify order status = FILLED

**Expected Result:**
- Follower ends up with 1.25 tokens (10% of leader's 12.5)
- All database records correct
- All Redis streams have correct messages

---

### Scenario 2: Multiple Positions

**Setup:**
- Leader has positions in 3 different markets
- Follower has no positions

**Steps:**
1. Leader buys tokens in all 3 markets
2. Verify 3 separate OrderIntentV1 messages
3. Verify 3 orders submitted
4. Verify all 3 positions updated

**Expected Result:**
- Follower mirrors all 3 leader positions proportionally

---

### Scenario 3: Leader Sells Position

**Setup:**
- Leader has 100 tokens
- Follower has 10 tokens (already in sync)

**Steps:**
1. Leader sells all 100 tokens
2. Verify follower should sell all 10 tokens
3. Verify SELL order created
4. Verify order executed
5. Verify follower position = 0

**Expected Result:**
- Follower position matches leader (both at 0)

---

### Scenario 4: Partial Fill

**Setup:**
- Leader buys 100 tokens
- Market has limited liquidity

**Steps:**
1. Leader buys 100 tokens
2. Follower order for 10 tokens placed
3. Only 6 tokens fill (partial)
4. Verify order status = PARTIALLY_FILLED
5. Verify position updated to 6 tokens
6. Wait for remaining 4 tokens to fill (or timeout)

**Expected Result:**
- System handles partial fills correctly
- Position reflects actual filled amount

---

### Scenario 5: Order Rejection

**Setup:**
- Follower has insufficient balance
- Or invalid session key

**Steps:**
1. Leader buys tokens
2. Order intent generated
3. Order submitted
4. Polymarket rejects (insufficient balance)
5. Verify order status = REJECTED
6. Verify error logged
7. Verify alert sent to system.alert.v1

**Expected Result:**
- System handles rejections gracefully
- No duplicate orders
- Error properly logged

---

### Scenario 6: Risk Check Failure

**Setup:**
- Follower at max exposure limit
- Leader tries to buy more

**Steps:**
1. Leader buys tokens
2. Execution Engine runs risk checks
3. Risk check fails (exceeds max exposure)
4. Verify OrderIntentV1 NOT created
5. Verify alert sent (risk rejection)
6. Verify no order submitted

**Expected Result:**
- Risk limits enforced
- No orders placed when limits exceeded

---

### Scenario 7: Chain Watcher Recovery

**Setup:**
- Chain Watcher service down for 5 minutes
- Leader makes trades during downtime

**Steps:**
1. Stop Chain Watcher
2. Leader makes 3 trades
3. Restart Chain Watcher
4. Verify catch-up logic runs
5. Verify all 3 missed trades detected
6. Verify all 3 LeaderDeltaV1 messages emitted
7. Verify all 3 follower orders placed

**Expected Result:**
- No trades missed
- System catches up correctly
- Idempotency prevents duplicates

---

### Scenario 8: Multiple Followers

**Setup:**
- 1 Leader
- 2 Followers (different allocations)

**Steps:**
1. Leader buys 100 tokens
2. Follower 1 (10% scale) should buy 10 tokens
3. Follower 2 (5% scale) should buy 5 tokens
4. Verify both orders placed
5. Verify both positions updated correctly

**Expected Result:**
- Each follower gets proportional allocation
- No interference between followers

---

## Test Execution Plan

### Phase 1: Single Account Smoke Test

**Goal**: Verify basic flow works

1. Set up 1 leader + 1 follower
2. Run Scenario 1 (Basic Copy Trade)
3. Verify end-to-end success
4. Check all logs, database, Redis

**Success Criteria:**
- ✅ Order placed and filled
- ✅ Position updated correctly
- ✅ All streams have messages
- ✅ No errors in logs

---

### Phase 2: Multiple Scenarios

**Goal**: Test various scenarios

1. Run Scenarios 1-4 (happy paths)
2. Verify each scenario independently
3. Check edge cases (partial fills, multiple positions)

**Success Criteria:**
- ✅ All scenarios pass
- ✅ Edge cases handled correctly

---

### Phase 3: Failure Scenarios

**Goal**: Test error handling

1. Run Scenarios 5-6 (rejections, risk failures)
2. Verify graceful error handling
3. Verify no duplicate orders
4. Verify alerts sent

**Success Criteria:**
- ✅ Errors handled gracefully
- ✅ System recovers correctly
- ✅ Alerts generated

---

### Phase 4: Recovery & Resilience

**Goal**: Test system recovery

1. Run Scenario 7 (Chain Watcher recovery)
2. Test service restarts
3. Test network interruptions
4. Verify catch-up logic

**Success Criteria:**
- ✅ No data loss
- ✅ Catch-up works correctly
- ✅ Idempotency prevents duplicates

---

### Phase 5: Multi-Account Stress Test

**Goal**: Test with multiple accounts simultaneously

1. Run Scenario 8 (multiple followers)
2. Run multiple scenarios in parallel
3. Monitor system performance
4. Check for race conditions

**Success Criteria:**
- ✅ All accounts process correctly
- ✅ No interference between accounts
- ✅ Performance acceptable (< 1.5s latency)

---

## Test Infrastructure

### Test Runner Script

```rust
// tests/e2e_real/mod.rs

use std::collections::HashMap;

struct TestEnvironment {
    db: PgPool,
    redis: RedisClient,
    chain_client: Box<dyn RpcClient>,
    clob_client: Box<dyn ClobRestClient>,  // Real client for E2E
    test_accounts: HashMap<String, TestAccount>,
}

struct TestAccount {
    wallet_address: Address,
    user_id: Uuid,
    relationship_id: Uuid,
    session_key_id: Uuid,
}

impl TestEnvironment {
    async fn setup() -> Result<Self> {
        // 1. Load test accounts from config
        let accounts = load_test_accounts().await?;
        
        // 2. Create database records
        let db = connect_to_database().await?;
        create_test_data(&db, &accounts).await?;
        
        // 3. Connect to real services
        let redis = connect_to_redis().await?;
        let chain_client = create_rpc_client(&env::var("POLYGON_RPC_URL")?).await?;
        let clob_client = create_real_clob_client().await?;
        
        Ok(Self {
            db,
            redis,
            chain_client,
            clob_client,
            test_accounts: accounts,
        })
    }
    
    async fn cleanup(&self) -> Result<()> {
        // Clean up test data
        // Optionally: revert all test transactions
    }
}

#[tokio::test]
#[ignore]  // Only run when explicitly requested
async fn test_scenario_1_basic_copy_trade() {
    let env = TestEnvironment::setup().await?;
    defer!(env.cleanup().await);
    
    // Get test accounts
    let leader = env.test_accounts.get("leader").unwrap();
    let follower = env.test_accounts.get("follower_1").unwrap();
    
    // 1. Make leader trade (manual or via script)
    make_leader_trade(&leader, "pm_token_987", 12.5).await?;
    
    // 2. Wait for processing
    wait_for_processing(Duration::from_secs(10)).await;
    
    // 3. Verify follower order placed
    let orders = env.db.get_orders_by_relationship(follower.relationship_id).await?;
    assert_eq!(orders.len(), 1);
    assert_eq!(orders[0].status, OrderStatus::Accepted);
    
    // 4. Wait for fill
    wait_for_fill(&env, orders[0].client_order_id, Duration::from_secs(30)).await?;
    
    // 5. Verify position
    let position = env.db.get_position(
        follower.wallet_address,
        "pm_token_987"
    ).await?;
    assert_eq!(position.balance, Decimal::from_str("1.25")?);
    
    Ok(())
}
```

---

## Test Data Management

### Pre-Test Setup

```bash
#!/bin/bash
# scripts/setup_e2e_test.sh

# 1. Load environment variables
source .env.test

# 2. Create test accounts in database
cargo run --bin setup_test_accounts

# 3. Fund test accounts (if on testnet)
# Use Polygon faucet or transfer from main account
./scripts/fund_test_accounts.sh

# 4. Create session keys
cargo run --bin create_test_session_keys

# 5. Activate relationships
cargo run --bin activate_test_relationships

# 6. Verify setup
cargo run --bin verify_test_setup
```

### Post-Test Cleanup

```bash
#!/bin/bash
# scripts/cleanup_e2e_test.sh

# Option 1: Soft cleanup (mark as test data)
# - Add test_accounts table flag
# - Filter out in production queries

# Option 2: Hard cleanup (delete test data)
# WARNING: Only use on test database!
cargo run --bin cleanup_test_data

# Option 3: Reset to known state
# - Revert all test transactions
# - Reset positions to initial state
```

---

## Monitoring & Verification

### Real-Time Monitoring

```rust
// Monitor Redis streams
async fn monitor_streams(redis: &RedisClient) {
    // Watch for messages in real-time
    let mut stream = redis.xread_options(
        &["leader.delta.v1", "portfolio.rebalance_plan.v1", "execution.order_intent.v1"],
        &[">", ">", ">"],
        StreamReadOptions::default().block(1000)
    ).await?;
    
    while let Some(message) = stream.next().await {
        println!("Stream message: {:?}", message);
    }
}

// Monitor database changes
async fn monitor_orders(db: &PgPool, relationship_id: Uuid) {
    let mut last_count = 0;
    loop {
        let count = db.count_orders(relationship_id).await?;
        if count > last_count {
            println!("New order created! Total: {}", count);
            last_count = count;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}
```

### Verification Checklist

After each test scenario:

- [ ] **Redis Streams**: All expected messages present
  - [ ] LeaderDeltaV1 in `leader.delta.v1`
  - [ ] RebalancePlanV1 in `portfolio.rebalance_plan.v1`
  - [ ] OrderIntentV1 in `execution.order_intent.v1`
  - [ ] OrderSubmitResultV1 in `execution.order_submit_result.v1`
  - [ ] FillEventV1 in `execution.fill_event.v1` (if filled)

- [ ] **Database**: All records correct
  - [ ] `leader_deltas` table has entry
  - [ ] `rebalance_plans` table has entry
  - [ ] `orders` table has entry with correct status
  - [ ] `fills` table has entry (if filled)
  - [ ] `positions` table updated correctly

- [ ] **On-Chain**: Verify actual blockchain state
  - [ ] Leader position matches expected
  - [ ] Follower position matches expected
  - [ ] All transactions confirmed

- [ ] **Polymarket**: Verify exchange state
  - [ ] Order visible in Polymarket (if accepted)
  - [ ] Fill visible in Polymarket (if filled)
  - [ ] Order status matches our records

- [ ] **Latency**: Performance targets met
  - [ ] LeaderDeltaV1 → OrderIntentV1: < 1.5s
  - [ ] OrderIntentV1 → OrderSubmitResultV1: < 2s

---

## Test Execution Commands

### Run All E2E Tests

```bash
# Run all end-to-end tests (requires real accounts)
cargo test --test e2e_real -- --ignored --nocapture

# Run specific scenario
cargo test --test e2e_real test_scenario_1_basic_copy_trade -- --ignored --nocapture

# Run with verbose logging
RUST_LOG=debug cargo test --test e2e_real -- --ignored --nocapture
```

### Manual Test Execution

```bash
# 1. Start all services
docker-compose up -d  # Redis, Postgres
cargo run -p chain_watcher &
cargo run -p portfolio_engine &
cargo run -p execution_engine &
cargo run -p order_router &
cargo run -p signer &
cargo run -p clob_ws &

# 2. Make leader trade (manual or script)
./scripts/make_test_trade.sh leader "pm_token_987" 12.5

# 3. Monitor logs
tail -f logs/chain_watcher.log
tail -f logs/order_router.log

# 4. Verify results
cargo run --bin verify_test_results
```

---

## Safety Measures

### Account Isolation

- **Separate test accounts**: Never use production accounts
- **Small amounts**: Use minimal USDC ($100-500 per test)
- **Testnet first**: Always test on testnet before mainnet
- **Manual approval**: Require confirmation before mainnet tests

### Transaction Limits

```rust
// In test configuration
const MAX_TEST_ORDER_SIZE: Decimal = Decimal::from(10);  // Max 10 tokens
const MAX_TEST_USDC: Decimal = Decimal::from(100);      // Max $100 per order
const TEST_MARKET_ONLY: bool = true;                     // Only test markets
```

### Rollback Strategy

```bash
# If test goes wrong, rollback positions
cargo run --bin rollback_test_positions

# Or manually reverse trades on Polymarket
# (sell what was bought, buy what was sold)
```

---

## Test Account Funding

### Polygon Testnet

```bash
# Get MATIC from faucet
# https://faucet.polygon.technology/

# Get USDC (if testnet USDC available)
# Or use test tokens
```

### Polygon Mainnet (Use Sparingly)

```bash
# Transfer small amounts only
# Use separate test wallet
# Monitor gas costs
```

---

## Continuous Testing

### Daily Smoke Tests

```bash
# Run basic scenario daily
cron: "0 2 * * * cd /path/to/project && cargo test --test e2e_real test_scenario_1 -- --ignored"
```

### Pre-Deployment Tests

```bash
# Before deploying to production, run full suite
./scripts/run_full_e2e_suite.sh
```

---

## Troubleshooting

### Common Issues

1. **Orders not appearing**
   - Check Order Router logs
   - Verify session key valid
   - Check Polymarket API status

2. **Positions not updating**
   - Check Chain Watcher logs
   - Verify WebSocket connection
   - Check database connection

3. **Latency too high**
   - Check Redis performance
   - Verify database indexes
   - Check network latency

### Debug Commands

```bash
# Check Redis streams
redis-cli XINFO STREAM leader.delta.v1
redis-cli XREADGROUP GROUP portfolio_engine:leader.delta.v1 consumer1 COUNT 10 STREAMS leader.delta.v1 >

# Check database
psql $DATABASE_URL -c "SELECT * FROM orders ORDER BY created_at DESC LIMIT 10;"
psql $DATABASE_URL -c "SELECT * FROM positions WHERE owner_wallet_addr = '0x...';"

# Check service status
curl http://localhost:8080/health  # If API has health endpoint
```

---

## Success Criteria

### Test Passes If:

1. ✅ All orders placed successfully
2. ✅ All positions updated correctly
3. ✅ All Redis streams have expected messages
4. ✅ All database records accurate
5. ✅ Latency within targets (< 1.5s)
6. ✅ No errors in logs
7. ✅ On-chain state matches database
8. ✅ Polymarket state matches our records

### Test Fails If:

- ❌ Orders not placed
- ❌ Positions incorrect
- ❌ Messages missing from streams
- ❌ Database inconsistencies
- ❌ Latency exceeds targets
- ❌ Errors in logs
- ❌ On-chain mismatch

---

## Next Steps

1. **Create test account configuration file**
2. **Set up test accounts on Polygon testnet**
3. **Implement test runner scripts**
4. **Run Scenario 1 (basic test)**
5. **Expand to other scenarios**
6. **Automate daily smoke tests**

---

## Notes

- **Cost**: Real tests cost gas fees (small amounts on testnet)
- **Time**: Real tests take longer (waiting for blockchain confirmations)
- **Reliability**: Real tests depend on external services (may be flaky)
- **Safety**: Always use test accounts, never production
- **Documentation**: Document all test results and issues

