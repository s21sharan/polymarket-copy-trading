# E2E Test Plan: Mocked Order Submission

## Overview

This plan outlines the implementation of an end-to-end test that validates the complete order flow from `OrderIntentV1` to order submission, using mocked external dependencies.

## Goals

1. Validate the entire order pipeline works correctly
2. Test without requiring real Polymarket CLOB or blockchain connections
3. Catch integration bugs between services early
4. Provide a fast, reliable test that can run in CI

## Architecture

### Data Flow Under Test

```
OrderIntentV1 (Redis Stream)
    ↓
Order Router
    ├── Read from execution.order_intent.v1
    ├── Create order in DB
    ├── Sign via Signer Service (mocked)
    ├── Submit to CLOB (mocked)
    ├── Update order status in DB
    └── Publish to execution.order_submit_result.v1
    ↓
OrderSubmitResultV1 (Redis Stream)
```

### Components to Mock

| Component | Mock Strategy | Reason |
|-----------|--------------|--------|
| CLOB Client | `MockClobClient` (exists) | Avoid real API calls |
| Signer Service | `MockSignerClient` (create) | Avoid real key operations |
| Database | Test DB with migrations | Need real persistence for order tracking |
| Redis | Real Redis (local/testcontainers) | Stream operations need real Redis |

## Implementation Plan

### Phase 1: Test Infrastructure Setup

**Location:** `tests/e2e/` (workspace root) or `services/order_router/tests/`

**Tasks:**

1. **Create test harness module** (`test_harness.rs`)
   - Setup/teardown functions for test database
   - Redis stream initialization helpers
   - Test data factories

2. **Create MockSignerClient** (`mock_signer.rs`)
   ```rust
   pub struct MockSignerClient {
       signatures: Arc<Mutex<Vec<SignRequest>>>,
       response: SignResponse,
   }

   impl MockSignerClient {
       pub fn new() -> Self { ... }
       pub fn with_signature(mut self, sig: &str) -> Self { ... }
       pub fn with_error(mut self, err: SignerError) -> Self { ... }
       pub fn get_sign_requests(&self) -> Vec<SignRequest> { ... }
   }
   ```

3. **Create test database utilities** (`test_db.rs`)
   - Run migrations on test database
   - Seed required data (users, wallets, leaders, relationships, session keys)
   - Cleanup after tests

### Phase 2: Test Data Factories

**Tasks:**

1. **OrderIntentV1 factory**
   ```rust
   pub fn create_test_order_intent() -> OrderIntentV1 {
       OrderIntentV1 {
           client_order_id: Uuid::new_v4(),
           relationship_id: TEST_RELATIONSHIP_ID,
           plan_id: Uuid::new_v4(),
           token_id: "test_token_123".to_string(),
           market_id: "test_market_456".to_string(),
           side: Side::Buy,
           size: dec!(100),
           limit_price: dec!(0.65),
           order_type: OrderType::Fak,
           expires_at_ms: chrono::Utc::now().timestamp_millis() + 1500,
           max_slippage_bps: 50,
       }
   }
   ```

2. **Database seed data factory**
   - Test user with wallet
   - Test leader
   - Active copy relationship
   - Valid session key (not expired)

### Phase 3: E2E Test Implementation

**File:** `tests/e2e_order_flow.rs`

**Test Cases:**

#### 3.1 Happy Path: Successful Order Submission
```rust
#[tokio::test]
async fn test_e2e_order_intent_to_submission_success() {
    // Setup
    let test_db = TestDb::setup().await;
    let redis = TestRedis::setup().await;
    let mock_clob = MockClobClient::new()
        .with_post_order_response(OrderResponse { id: "order_123", ... });
    let mock_signer = MockSignerClient::new()
        .with_signature("0xabcd...");

    // Seed database
    let relationship_id = test_db.seed_copy_relationship().await;

    // Publish OrderIntentV1 to Redis stream
    let intent = create_test_order_intent_with_relationship(relationship_id);
    redis.publish_order_intent(&intent).await;

    // Process (call order router logic directly or run service briefly)
    let processor = OrderProcessor::new(
        test_db.pool(),
        Arc::new(mock_clob),
        Arc::new(mock_signer),
    );
    processor.process_pending_orders().await.unwrap();

    // Assertions
    // 1. Order created in DB with correct status
    let order = test_db.get_order_by_client_id(intent.client_order_id).await;
    assert_eq!(order.status, OrderStatus::Accepted);

    // 2. CLOB was called with correct parameters
    assert_eq!(mock_clob.get_submitted_orders().len(), 1);

    // 3. Signer was called
    assert_eq!(mock_signer.get_sign_requests().len(), 1);

    // 4. Result published to output stream
    let result = redis.read_order_result().await;
    assert!(result.success);
    assert_eq!(result.order_id, "order_123");

    // Cleanup
    test_db.cleanup().await;
}
```

#### 3.2 Error Path: CLOB Rejection
```rust
#[tokio::test]
async fn test_e2e_order_clob_rejection() {
    // Setup with CLOB returning error
    let mock_clob = MockClobClient::new()
        .with_error(ClobError::OrderRejected("insufficient_funds"));

    // ... setup and process ...

    // Assertions
    let order = test_db.get_order_by_client_id(intent.client_order_id).await;
    assert_eq!(order.status, OrderStatus::Rejected);
    assert!(order.rejection_reason.contains("insufficient_funds"));
}
```

#### 3.3 Error Path: Signer Failure
```rust
#[tokio::test]
async fn test_e2e_order_signer_failure() {
    let mock_signer = MockSignerClient::new()
        .with_error(SignerError::KeyNotFound);

    // ... process should fail gracefully ...

    let order = test_db.get_order_by_client_id(intent.client_order_id).await;
    assert_eq!(order.status, OrderStatus::Failed);
}
```

#### 3.4 Error Path: Expired Session Key
```rust
#[tokio::test]
async fn test_e2e_order_expired_session_key() {
    // Seed with expired session key
    test_db.seed_expired_session_key().await;

    // ... order should be rejected before signing ...
}
```

#### 3.5 Full Pipeline Test (Optional - More Complex)
```rust
#[tokio::test]
async fn test_e2e_full_pipeline_leader_delta_to_order() {
    // This tests chain_watcher → portfolio_engine → execution_engine → order_router
    // More complex, may want to implement after basic e2e works
}
```

### Phase 4: CI Integration

**Tasks:**

1. **Add test database configuration**
   - Environment variable: `TEST_DATABASE_URL`
   - Separate test database from dev

2. **Add Redis test configuration**
   - Environment variable: `TEST_REDIS_URL`
   - Or use testcontainers for isolation

3. **Update CI workflow**
   ```yaml
   e2e-tests:
     services:
       postgres:
         image: postgres:15
       redis:
         image: redis:7
     steps:
       - run: cargo test --test e2e_order_flow
   ```

## File Structure

```
tests/
└── e2e/
    ├── mod.rs
    ├── test_harness.rs      # Setup/teardown utilities
    ├── mock_signer.rs       # MockSignerClient implementation
    ├── test_db.rs           # Database utilities
    ├── test_redis.rs        # Redis stream utilities
    ├── factories.rs         # Test data factories
    └── e2e_order_flow.rs    # Main e2e tests
```

Or alternatively in `services/order_router/tests/`:
```
services/order_router/
├── src/
└── tests/
    ├── e2e_order_flow.rs
    └── helpers/
        ├── mod.rs
        ├── mock_signer.rs
        └── test_data.rs
```

## Dependencies to Add

```toml
[dev-dependencies]
testcontainers = "0.15"  # Optional: for isolated Redis/Postgres
tokio-test = "0.4"
```

## Estimated Effort

| Phase | Tasks | Complexity |
|-------|-------|------------|
| Phase 1 | Test infrastructure | Medium |
| Phase 2 | Data factories | Low |
| Phase 3 | E2E tests | Medium |
| Phase 4 | CI integration | Low |

## Success Criteria

1. E2E test passes locally with `cargo test --test e2e_order_flow`
2. Test completes in < 5 seconds
3. No flaky tests (deterministic mocks)
4. CI pipeline runs tests on every PR

## Risks & Mitigations

| Risk | Mitigation |
|------|------------|
| Test database conflicts | Use unique test DB per test run or transactions with rollback |
| Redis stream pollution | Use unique stream names per test or cleanup |
| Slow tests | Use mocks extensively, avoid network calls |
| Flaky async tests | Use proper async test patterns, avoid race conditions |

## Next Steps

1. Review and approve this plan
2. Create `MockSignerClient` (if not exists)
3. Set up test database utilities
4. Implement happy path test first
5. Add error path tests
6. Integrate with CI
