# End-to-End Testing Plan

## Overview

This document outlines the plan for testing the complete Polymarket copy trading system with real accounts on Polygon mainnet.

## Prerequisites

### 1. Infrastructure
- [ ] Redis running locally (`docker-compose up -d redis`)
- [ ] Database connected (Supabase with port 5432)
- [ ] Polygon RPC access (Alchemy)

### 2. Test Accounts

| Role | Description | Allocation | Use Case |
|------|-------------|------------|----------|
| **Leader** | Wallet we monitor for trades | N/A | Active Polymarket trader with positions |
| **Follower A** | Small allocation | ~$10 USDC | Test minimum trade sizes, rounding |
| **Follower B** | Standard allocation | ~$30 USDC | Test normal copy trading flow |

### 3. Database Setup

```sql
-- Verify tables exist
SELECT table_name FROM information_schema.tables
WHERE table_schema = 'public'
ORDER BY table_name;

-- Required tables:
-- copy_relationships, leaders, wallets, users, positions,
-- session_keys, orders, fills, rebalance_plans, leader_deltas
```

---

## Test Scenarios

### Phase 1: Service Health Checks

#### 1.1 Individual Service Startup
```bash
# Start each service and verify it connects
cargo run -p chain_watcher    # Should connect to Polygon WS
cargo run -p portfolio_engine # Should connect to Redis + DB
cargo run -p execution_engine # Should connect to Redis + DB
cargo run -p order_router     # Should connect to Redis + CLOB
cargo run -p reconciler       # Should connect to all + run startup resync
cargo run -p clob_ws          # Should connect to Polymarket WS
```

**Expected:** Each service logs successful connections and enters main loop.

#### 1.2 Redis Stream Verification
```bash
# Check Redis streams exist
redis-cli XINFO GROUPS leader.delta.v1
redis-cli XINFO GROUPS portfolio.rebalance_plan.v1
redis-cli XINFO GROUPS execution.order_intent.v1
```

---

### Phase 2: Chain Watcher Tests

#### 2.1 Leader Position Detection
**Setup:**
1. Add a known active leader to database
2. Start chain_watcher
3. Leader makes a trade on Polymarket

**Verify:**
```bash
# Check leader delta was emitted
redis-cli XREAD STREAMS leader.delta.v1 0
```

**Expected:** `LeaderDeltaV1` message with correct token_id, delta amount, and block number.

#### 2.2 Historical Catchup
**Setup:**
1. Stop chain_watcher
2. Leader makes trades while watcher is down
3. Restart chain_watcher

**Verify:** Watcher catches up on missed blocks and emits deltas for missed trades.

---

### Phase 3: Portfolio Engine Tests

#### 3.1 Rebalance Plan Generation
**Setup:**
1. Create copy_relationship in database:
   ```sql
   INSERT INTO copy_relationships (
     follower_user_id, follower_wallet_id, leader_id,
     allocation_usdc, leader_reference_usdc, status
   ) VALUES (
     '<follower_user_id>', '<follower_wallet_id>', '<leader_id>',
     100.00, 1000.00, 'ACTIVE'
   );
   ```
2. Trigger leader delta (or inject test message)

**Verify:**
```bash
redis-cli XREAD STREAMS portfolio.rebalance_plan.v1 0
```

**Expected:** `RebalancePlanV1` with:
- Correct scale (allocation / leader_reference = 0.1)
- Target positions matching scaled leader positions
- Desired deltas calculated correctly

#### 3.2 Scaling Accuracy

**Follower A ($10 allocation, assume leader reference $1000):**
| Leader Position | Scale | Expected Follower |
|-----------------|-------|-------------------|
| 100 YES tokens  | 1%    | 1 YES token       |
| 500 YES tokens  | 1%    | 5 YES tokens      |
| 50 NO tokens    | 1%    | 0.5 NO tokens     |

**Follower B ($30 allocation, assume leader reference $1000):**
| Leader Position | Scale | Expected Follower |
|-----------------|-------|-------------------|
| 100 YES tokens  | 3%    | 3 YES tokens      |
| 500 YES tokens  | 3%    | 15 YES tokens     |
| 50 NO tokens    | 3%    | 1.5 NO tokens     |

---

### Phase 4: Execution Engine Tests

#### 4.1 Risk Check - Valid Order
**Setup:**
1. Valid session key in database (not expired)
2. Relationship status = ACTIVE
3. Within exposure limits

**Verify:** Order intent generated and published to `execution.order_intent.v1`

#### 4.2 Risk Check - Rejected Scenarios
| Scenario | Expected Result |
|----------|-----------------|
| Expired session key | Order rejected, logged |
| Relationship PAUSED | Order rejected, logged |
| Over max exposure | Order rejected, logged |
| Daily loss limit hit | Order rejected, logged |

---

### Phase 5: Order Router Tests

#### 5.1 Order Signing & Submission
**Setup:**
1. Valid order intent in stream
2. Signer service running
3. CLOB API accessible

**Verify:**
1. Order signed with session key
2. Order submitted to Polymarket CLOB
3. Order ID returned and logged
4. `execution.order_submit_result.v1` published

#### 5.2 Order Lifecycle
```bash
# Monitor order status
redis-cli XREAD BLOCK 0 STREAMS execution.order_submit_result.v1 $
```

**Expected states:** PENDING → ACCEPTED → FILLED (or REJECTED/CANCELLED)

---

### Phase 6: Reconciler Tests

#### 6.1 Drift Detection
**Setup:**
1. Manually create position mismatch:
   - DB says follower has 10 tokens
   - On-chain follower has 8 tokens

**Verify:** Reconciler detects 2-token drift and emits correction plan.

#### 6.2 No Drift Scenario
**Setup:** Positions in sync between DB and on-chain.

**Verify:** Reconciler logs "0 drifts found", no plans emitted.

#### 6.3 Catchup Recovery
**Setup:**
1. Note current block number
2. Stop chain_watcher
3. Leader makes trades
4. Run reconciler catchup

**Verify:** Reconciler detects block gap and triggers resync.

---

### Phase 7: Full Pipeline Test

#### 7.1 Complete Trade Flow
```
Leader Trade → Chain Watcher → Portfolio Engine → Execution Engine → Order Router → CLOB
     ↓              ↓                ↓                  ↓                ↓           ↓
  On-chain    LeaderDeltaV1   RebalancePlanV1    OrderIntentV1    SignedOrder    Fill
```

**Test Steps:**
1. Start all services
2. Leader executes a BUY on Polymarket
3. Monitor each service's logs
4. Verify follower order submitted
5. Check follower position updated

**Success Criteria:**
- [ ] Leader delta detected within 5 seconds
- [ ] Rebalance plan computed within 1 second
- [ ] Order intent generated within 1 second
- [ ] Order submitted within 1 second
- [ ] Total latency < 10 seconds (p95 target: 1.5s)

#### 7.2 Follower Position Verification
```sql
-- Check follower positions after trade
SELECT * FROM positions
WHERE owner_wallet_addr = '<follower_wallet>'
ORDER BY updated_at DESC;
```

---

## Test Data Setup

### Create Test Leader
```sql
INSERT INTO leaders (id, wallet_address, leader_proxy_addr, name, is_active)
VALUES (
  gen_random_uuid(),
  '0x<leader_wallet>',
  '0x<leader_proxy>',
  'Test Leader',
  true
);
```

### Create Follower A ($10 allocation)
```sql
-- 1. Create user
INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'follower_a@test.com');

-- 2. Create wallet
INSERT INTO wallets (id, user_id, wallet_address, wallet_type)
VALUES (gen_random_uuid(), '<user_id_a>', '0x<follower_a_wallet>', 'EOA');

-- 3. Create session key
INSERT INTO session_keys (
  id, wallet_id, public_key, expires_at,
  max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc
) VALUES (
  gen_random_uuid(), '<wallet_id_a>', '0x<session_key_a_pubkey>',
  NOW() + INTERVAL '30 days',
  10.00, 10.00, 5.00
);

-- 4. Create copy relationship
INSERT INTO copy_relationships (
  id, follower_user_id, follower_wallet_id, leader_id,
  allocation_usdc, leader_reference_usdc, status
) VALUES (
  gen_random_uuid(), '<user_id_a>', '<wallet_id_a>', '<leader_id>',
  10.00, 1000.00, 'ACTIVE'  -- 1% scale
);
```

### Create Follower B ($30 allocation)
```sql
-- 1. Create user
INSERT INTO users (id, email) VALUES (gen_random_uuid(), 'follower_b@test.com');

-- 2. Create wallet
INSERT INTO wallets (id, user_id, wallet_address, wallet_type)
VALUES (gen_random_uuid(), '<user_id_b>', '0x<follower_b_wallet>', 'EOA');

-- 3. Create session key
INSERT INTO session_keys (
  id, wallet_id, public_key, expires_at,
  max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc
) VALUES (
  gen_random_uuid(), '<wallet_id_b>', '0x<session_key_b_pubkey>',
  NOW() + INTERVAL '30 days',
  30.00, 30.00, 15.00
);

-- 4. Create copy relationship
INSERT INTO copy_relationships (
  id, follower_user_id, follower_wallet_id, leader_id,
  allocation_usdc, leader_reference_usdc, status
) VALUES (
  gen_random_uuid(), '<user_id_b>', '<wallet_id_b>', '<leader_id>',
  30.00, 1000.00, 'ACTIVE'  -- 3% scale
);
```

---

## Monitoring Commands

### Service Logs
```bash
# Run with debug logging
RUST_LOG=debug cargo run -p <service>
```

### Redis Monitoring
```bash
# Watch all streams
redis-cli MONITOR

# Stream lengths
redis-cli XLEN leader.delta.v1
redis-cli XLEN portfolio.rebalance_plan.v1
redis-cli XLEN execution.order_intent.v1

# Read recent messages
redis-cli XREVRANGE leader.delta.v1 + - COUNT 5
```

### Database Queries
```sql
-- Recent orders
SELECT * FROM orders ORDER BY created_at DESC LIMIT 10;

-- Recent fills
SELECT * FROM fills ORDER BY created_at DESC LIMIT 10;

-- Active relationships
SELECT cr.*, l.name as leader_name, w.wallet_address as follower_addr
FROM copy_relationships cr
JOIN leaders l ON l.id = cr.leader_id
JOIN wallets w ON w.id = cr.follower_wallet_id
WHERE cr.status = 'ACTIVE';
```

---

## Rollback & Safety

### Emergency Stop
```bash
# Stop all services
pkill -f "target/debug"

# Or individually
pkill -f chain_watcher
pkill -f portfolio_engine
pkill -f execution_engine
pkill -f order_router
```

### Pause Relationship
```sql
UPDATE copy_relationships
SET status = 'PAUSED'
WHERE id = '<relationship_id>';
```

### Cancel Pending Orders
```bash
# Via CLOB API
curl -X DELETE "https://clob.polymarket.com/orders/<order_id>" \
  -H "Authorization: Bearer <api_key>"
```

---

## Success Metrics

| Metric | Target | Measurement |
|--------|--------|-------------|
| Detection Latency | < 2s | Time from on-chain tx to LeaderDeltaV1 |
| E2E Latency | < 5s | Time from leader trade to follower order |
| Order Success Rate | > 95% | Submitted orders that fill |
| Drift Correction | < 1% | Position deviation after reconciliation |
| Uptime | > 99% | Service availability |

---

## Checklist

### Pre-Test
- [ ] All services compile without errors
- [ ] Unit tests pass (737/739)
- [ ] Redis running
- [ ] Database accessible
- [ ] Leader wallet identified and added to DB
- [ ] Follower A wallet funded (~$10 USDC)
- [ ] Follower B wallet funded (~$30 USDC)
- [ ] Session keys configured for both followers
- [ ] Copy relationships created in DB

### During Test
- [ ] Monitor service logs for errors
- [ ] Track Redis stream message flow
- [ ] Verify database state changes
- [ ] Check on-chain transactions

### Post-Test
- [ ] Collect latency metrics
- [ ] Document any failures
- [ ] Update test data if needed
- [ ] Clean up test orders/positions
