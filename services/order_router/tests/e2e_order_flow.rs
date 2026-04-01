//! End-to-end tests for the order router service.
//!
//! These tests validate the complete order flow from OrderIntentV1 to order submission
//! using mocked CLOB client and real database operations.

use chrono::{Duration, Utc};
use clob::mock::MockClobClient;
use clob::{ClobError, OrderIntentV1, OrderType, Side};
use order_router::order_processor::process_order_intent;
use order_router::redis_ops::OrderIntentMessage;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use signer::SignerService;
use std::str::FromStr;
use signing::{compute_policy_hash, SessionKeyPolicy};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use std::sync::Arc;
use uuid::Uuid;

// ==================== Test Helpers ====================

/// Test context containing all resources needed for e2e tests.
struct TestContext {
    db: Arc<PgPool>,
    signer: Arc<SignerService>,
    user_id: Uuid,
    follower_wallet_id: Uuid,
    leader_id: Uuid,
    relationship_id: Uuid,
    session_key_id: Uuid,
}

impl TestContext {
    /// Create a new test context with seeded database data.
    async fn setup() -> Self {
        dotenv::dotenv().ok();

        // Use TEST_DATABASE_URL if set, otherwise fall back to DATABASE_URL
        // Tests should use direct postgres connection (port 5432), not PgBouncer (port 6543)
        let mut database_url = std::env::var("TEST_DATABASE_URL")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL or TEST_DATABASE_URL must be set for e2e tests");

        // Replace PgBouncer port (6543) with direct Postgres port (5432) for tests
        // PgBouncer transaction mode doesn't handle prepared statements well
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        // Disable statement cache to be extra safe
        let connection_opts = database_url
            .parse::<sqlx::postgres::PgConnectOptions>()
            .expect("Invalid database URL")
            .statement_cache_capacity(0);

        let pool = PgPoolOptions::new()
            .max_connections(5)
            .connect_with(connection_opts)
            .await
            .expect("Failed to connect to test database");

        let db = Arc::new(pool);

        // Create test user
        let user_id = Uuid::new_v4();
        sqlx::query(
            r#"
            INSERT INTO users (id, email, created_at)
            VALUES ($1, $2, NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(user_id)
        .bind(format!("test_{}@example.com", user_id))
        .execute(db.as_ref())
        .await
        .expect("Failed to create test user");

        // Create follower wallet
        let follower_wallet_id = Uuid::new_v4();
        let follower_wallet_address = format!("0x{:040x}", follower_wallet_id.as_u128());
        sqlx::query(
            r#"
            INSERT INTO wallets (id, user_id, chain, wallet_address, wallet_kind, created_at)
            VALUES ($1, $2, 'polygon', $3, 'follower', NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(follower_wallet_id)
        .bind(user_id)
        .bind(&follower_wallet_address)
        .execute(db.as_ref())
        .await
        .expect("Failed to create follower wallet");

        // Create leader
        let leader_id = Uuid::new_v4();
        let leader_proxy_addr = format!("0x{:040x}", leader_id.as_u128());
        sqlx::query(
            r#"
            INSERT INTO leaders (id, leader_proxy_addr, display_name, source, is_active, created_at)
            VALUES ($1, $2, $3, 'onchain', true, NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(leader_id)
        .bind(&leader_proxy_addr)
        .bind("Test Leader")
        .execute(db.as_ref())
        .await
        .expect("Failed to create leader");

        // Create session key with valid policy
        // Note: Policy values must match what will be retrieved from the database
        // Postgres numeric(38, 8) stores values with 8 decimal places, so we use
        // string parsing to ensure consistent precision
        // Using $20 allocation with matching risk limits
        let session_key_id = Uuid::new_v4();
        let max_per_market = Decimal::from_str("20.00000000").unwrap();
        let max_total_exposure = Decimal::from_str("20.00000000").unwrap();
        let max_daily_loss = Decimal::from_str("10.00000000").unwrap();

        let policy = SessionKeyPolicy {
            max_per_market_usdc: max_per_market,
            max_total_exposure_usdc: max_total_exposure,
            max_daily_loss_usdc: max_daily_loss,
            allowed_operations: vec!["trade".to_string()],
            expiry_days: 7,
        };
        let policy_hash = compute_policy_hash(&policy);
        let now = Utc::now();
        let valid_from = now - Duration::hours(1);
        let valid_until = now + Duration::days(7);

        sqlx::query(
            r#"
            INSERT INTO session_keys (
                id, follower_wallet_id, public_key, key_handle,
                valid_from, valid_until, policy_hash, created_at
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(session_key_id)
        .bind(follower_wallet_id)
        .bind(format!("0xpubkey_{}", session_key_id))
        .bind(format!("handle_{}", session_key_id))
        .bind(valid_from)
        .bind(valid_until)
        .bind(&policy_hash)
        .execute(db.as_ref())
        .await
        .expect("Failed to create session key");

        // Create test market and token (needed for order FK constraints)
        let test_market_id = "test_market_123";
        let test_token_id = "test_token_456";
        sqlx::query(
            r#"
            INSERT INTO markets (id, question, is_active, created_at)
            VALUES ($1, 'Test market question', true, NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(test_market_id)
        .execute(db.as_ref())
        .await
        .expect("Failed to create test market");

        sqlx::query(
            r#"
            INSERT INTO market_tokens (token_id, market_id, outcome, decimals)
            VALUES ($1, $2, 'YES'::outcome_type, 6)
            ON CONFLICT (token_id) DO NOTHING
            "#,
        )
        .bind(test_token_id)
        .bind(test_market_id)
        .execute(db.as_ref())
        .await
        .expect("Failed to create test market token");

        // Create copy relationship
        let relationship_id = Uuid::new_v4();
        sqlx::query(
            r#"
            INSERT INTO copy_relationships (
                id, follower_user_id, leader_id, follower_wallet_id, session_key_id,
                status, allocation_usdc, leader_reference_usdc,
                max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc,
                created_at
            )
            VALUES ($1, $2, $3, $4, $5, 'ACTIVE', $6, $7, $8, $9, $10, NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(relationship_id)
        .bind(user_id)
        .bind(leader_id)
        .bind(follower_wallet_id)
        .bind(session_key_id)
        .bind(dec!(20)) // allocation (~$20 USDC)
        .bind(dec!(1000)) // leader_reference_usdc (2% scale)
        .bind(max_per_market) // max_per_market - same as policy
        .bind(max_total_exposure) // max_total_exposure - same as policy
        .bind(max_daily_loss)  // max_daily_loss - same as policy
        .execute(db.as_ref())
        .await
        .expect("Failed to create copy relationship");

        let signer = Arc::new(SignerService::new(db.as_ref().clone()));

        Self {
            db,
            signer,
            user_id,
            follower_wallet_id,
            leader_id,
            relationship_id,
            session_key_id,
        }
    }

    /// Clean up test data.
    async fn cleanup(&self) {
        // Delete in reverse order of dependencies
        let _ = sqlx::query("DELETE FROM fills WHERE client_order_id IN (SELECT client_order_id FROM orders WHERE relationship_id = $1)")
            .bind(self.relationship_id)
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM orders WHERE relationship_id = $1")
            .bind(self.relationship_id)
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM positions WHERE owner_wallet_addr LIKE $1")
            .bind(format!("0x{:040x}%", self.follower_wallet_id.as_u128()))
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM copy_relationships WHERE id = $1")
            .bind(self.relationship_id)
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM session_keys WHERE id = $1")
            .bind(self.session_key_id)
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM leaders WHERE id = $1")
            .bind(self.leader_id)
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM wallets WHERE id = $1")
            .bind(self.follower_wallet_id)
            .execute(self.db.as_ref())
            .await;

        let _ = sqlx::query("DELETE FROM users WHERE id = $1")
            .bind(self.user_id)
            .execute(self.db.as_ref())
            .await;
    }

    /// Create a test OrderIntentV1 message.
    async fn create_order_intent(&self) -> OrderIntentMessage {
        let now = Utc::now();

        // Create a rebalance plan (needed for FK constraint)
        let plan_id = Uuid::new_v4();
        sqlx::query(
            r#"
            INSERT INTO rebalance_plans (id, relationship_id, reason, payload, created_at)
            VALUES ($1, $2, 'leader_delta'::plan_reason, '{}'::jsonb, NOW())
            ON CONFLICT (id) DO NOTHING
            "#,
        )
        .bind(plan_id)
        .bind(self.relationship_id)
        .execute(self.db.as_ref())
        .await
        .expect("Failed to create rebalance plan");

        OrderIntentMessage {
            id: format!("{}-0", now.timestamp_millis()),
            intent: OrderIntentV1 {
                schema: "OrderIntentV1".to_string(),
                plan_id,
                relationship_id: self.relationship_id,
                client_order_id: Uuid::new_v4(),
                market_id: "test_market_123".to_string(),
                token_id: "test_token_456".to_string(),
                side: Side::Buy,
                size: dec!(10), // ~$6.50 at 0.65 price, within $20 limit
                order_type: OrderType::Fak,
                limit_price: dec!(0.65),
                max_slippage_bps: 50,
                expires_at_ms: (now + Duration::seconds(60)).timestamp_millis(),
            },
        }
    }

    /// Get order status from database.
    async fn get_order_status(&self, client_order_id: Uuid) -> Option<String> {
        let row = sqlx::query("SELECT status::text as status FROM orders WHERE client_order_id = $1")
            .bind(client_order_id)
            .fetch_optional(self.db.as_ref())
            .await
            .ok()?;

        row.map(|r| r.get("status"))
    }
}

// ==================== Happy Path Tests ====================

#[tokio::test]
async fn test_e2e_order_intent_to_submission_success() {
    let ctx = TestContext::setup().await;

    // Create mock CLOB client that returns success
    let mock_clob = MockClobClient::new();

    // Create order intent
    let message = ctx.create_order_intent().await;
    let client_order_id = message.intent.client_order_id;

    // Process the order
    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // Assertions
    assert!(result.is_ok(), "Order processing should succeed: {:?}", result.err());

    let submit_result = result.unwrap();
    assert_eq!(submit_result.client_order_id, client_order_id);
    assert!(
        matches!(submit_result.status, clob::OrderStatus::Accepted),
        "Order should be accepted"
    );
    assert!(submit_result.exchange_order_id.is_some(), "Should have exchange order ID");
    assert!(submit_result.error.is_none(), "Should have no error");

    // Verify CLOB was called
    assert_eq!(mock_clob.order_count(), 1, "Should have submitted 1 order to CLOB");

    // Verify order status in database
    let db_status = ctx.get_order_status(client_order_id).await;
    assert_eq!(db_status, Some("ACCEPTED".to_string()), "DB status should be ACCEPTED");

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_with_sell_side() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    // Create sell order
    let mut message = ctx.create_order_intent().await;
    message.intent.side = Side::Sell;
    let client_order_id = message.intent.client_order_id;

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    assert!(result.is_ok());
    let submit_result = result.unwrap();
    assert!(matches!(submit_result.status, clob::OrderStatus::Accepted));

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_with_different_order_types() {
    let ctx = TestContext::setup().await;

    for order_type in [OrderType::Fak, OrderType::Fok, OrderType::Gtc] {
        let mock_clob = MockClobClient::new();

        let mut message = ctx.create_order_intent().await;
        message.intent.order_type = order_type.clone();
        message.intent.client_order_id = Uuid::new_v4(); // New ID for each

        let result = process_order_intent(
            ctx.db.clone(),
            ctx.signer.clone(),
            &mock_clob,
            message,
            "",
            "",
        )
        .await;

        assert!(result.is_ok(), "Order type {:?} should succeed", order_type);
    }

    ctx.cleanup().await;
}

// ==================== Error Path Tests ====================

#[tokio::test]
async fn test_e2e_order_clob_rejection() {
    let ctx = TestContext::setup().await;

    // Create mock CLOB client that returns an error
    let mock_clob = MockClobClient::new()
        .with_error(ClobError::Api {
            code: 400,
            message: "Insufficient balance".to_string(),
        });

    let message = ctx.create_order_intent().await;
    let client_order_id = message.intent.client_order_id;

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // The CLOB error should propagate
    assert!(result.is_err(), "Should fail when CLOB rejects");

    // Order should still be created in DB (status may be SIGNED before CLOB call)
    let db_status = ctx.get_order_status(client_order_id).await;
    assert!(db_status.is_some(), "Order should exist in DB");

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_invalid_relationship() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    // Create order with non-existent relationship
    let mut message = ctx.create_order_intent().await;
    message.intent.relationship_id = Uuid::new_v4(); // Non-existent

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // Should fail due to missing relationship (FK constraint or session key not found)
    assert!(result.is_err(), "Should fail with invalid relationship");
    let err = result.unwrap_err();
    let err_str = err.to_string().to_lowercase();
    assert!(
        err_str.contains("session key")
            || err_str.contains("not found")
            || err_str.contains("relationship")
            || err_str.contains("foreign key"),
        "Error should mention relationship, session key, or not found: {}",
        err
    );

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_expired_session_key() {
    let ctx = TestContext::setup().await;

    // Create an expired session key
    let expired_key_id = Uuid::new_v4();
    let now = Utc::now();
    let policy = SessionKeyPolicy {
        max_per_market_usdc: dec!(20),
        max_total_exposure_usdc: dec!(20),
        max_daily_loss_usdc: dec!(10),
        allowed_operations: vec!["trade".to_string()],
        expiry_days: 7,
    };
    let policy_hash = compute_policy_hash(&policy);

    sqlx::query(
        r#"
        INSERT INTO session_keys (
            id, follower_wallet_id, public_key, key_handle,
            valid_from, valid_until, policy_hash, created_at
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, NOW())
        "#,
    )
    .bind(expired_key_id)
    .bind(ctx.follower_wallet_id)
    .bind(format!("0xpubkey_expired_{}", expired_key_id))
    .bind(format!("handle_expired_{}", expired_key_id))
    .bind(now - Duration::days(10)) // Started 10 days ago
    .bind(now - Duration::days(3))  // Expired 3 days ago
    .bind(&policy_hash)
    .execute(ctx.db.as_ref())
    .await
    .expect("Failed to create expired session key");

    // Create a new leader for this test (to avoid unique constraint on follower_wallet_id + leader_id)
    let expired_test_leader_id = Uuid::new_v4();
    let expired_leader_proxy = format!("0x{:040x}", expired_test_leader_id.as_u128());
    sqlx::query(
        r#"
        INSERT INTO leaders (id, leader_proxy_addr, display_name, source, is_active, created_at)
        VALUES ($1, $2, 'Expired Test Leader', 'onchain', true, NOW())
        "#,
    )
    .bind(expired_test_leader_id)
    .bind(&expired_leader_proxy)
    .execute(ctx.db.as_ref())
    .await
    .expect("Failed to create test leader for expired key test");

    // Create a relationship with expired key
    let expired_relationship_id = Uuid::new_v4();
    sqlx::query(
        r#"
        INSERT INTO copy_relationships (
            id, follower_user_id, leader_id, follower_wallet_id, session_key_id,
            status, allocation_usdc, leader_reference_usdc,
            max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc,
            created_at
        )
        VALUES ($1, $2, $3, $4, $5, 'ACTIVE', $6, $7, $8, $9, $10, NOW())
        "#,
    )
    .bind(expired_relationship_id)
    .bind(ctx.user_id)
    .bind(expired_test_leader_id) // Use the new leader
    .bind(ctx.follower_wallet_id)
    .bind(expired_key_id)
    .bind(dec!(20))    // allocation
    .bind(dec!(1000))  // leader_reference_usdc
    .bind(dec!(20))    // max_per_market
    .bind(dec!(20))    // max_total_exposure
    .bind(dec!(10))    // max_daily_loss
    .execute(ctx.db.as_ref())
    .await
    .expect("Failed to create relationship with expired key");

    let mock_clob = MockClobClient::new();

    let mut message = ctx.create_order_intent().await;
    message.intent.relationship_id = expired_relationship_id;

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // Should fail due to expired session key
    assert!(result.is_err(), "Should fail with expired session key");
    let err = result.unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("expired")
            || err.to_string().to_lowercase().contains("key"),
        "Error should mention expired key: {}",
        err
    );

    // Cleanup extra test data
    let _ = sqlx::query("DELETE FROM copy_relationships WHERE id = $1")
        .bind(expired_relationship_id)
        .execute(ctx.db.as_ref())
        .await;
    let _ = sqlx::query("DELETE FROM session_keys WHERE id = $1")
        .bind(expired_key_id)
        .execute(ctx.db.as_ref())
        .await;
    let _ = sqlx::query("DELETE FROM leaders WHERE id = $1")
        .bind(expired_test_leader_id)
        .execute(ctx.db.as_ref())
        .await;

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_duplicate_client_order_id() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    // First order
    let message1 = ctx.create_order_intent().await;
    let client_order_id = message1.intent.client_order_id;

    let result1 = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message1,
        "",
        "",
    )
    .await;

    assert!(result1.is_ok(), "First order should succeed");

    // Second order with same client_order_id (duplicate)
    let mut message2 = ctx.create_order_intent().await;
    message2.intent.client_order_id = client_order_id;
    message2.id = format!("{}-1", Utc::now().timestamp_millis()); // Different stream ID

    let result2 = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message2,
        "",
        "",
    )
    .await;

    // Should succeed but return "already exists" (idempotency)
    assert!(result2.is_ok(), "Duplicate should be handled gracefully");
    let submit_result = result2.unwrap();
    assert!(
        matches!(submit_result.status, clob::OrderStatus::Rejected),
        "Duplicate should be rejected"
    );
    assert!(
        submit_result.error.as_ref().map(|e| e.contains("already exists")).unwrap_or(false),
        "Error should mention already exists"
    );

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_invalid_expires_at() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    // Create order with invalid expiration (way in the past)
    let mut message = ctx.create_order_intent().await;
    message.intent.expires_at_ms = -1; // Invalid timestamp

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // Should fail due to invalid timestamp
    assert!(result.is_err(), "Should fail with invalid expires_at");

    ctx.cleanup().await;
}

// ==================== Edge Case Tests ====================

#[tokio::test]
async fn test_e2e_order_with_zero_size() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    let mut message = ctx.create_order_intent().await;
    message.intent.size = dec!(0);

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // Zero size orders might be accepted by our code but rejected by CLOB
    // The behavior depends on business rules
    // For now, we just verify it doesn't crash
    let _ = result;

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_with_large_size() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    let mut message = ctx.create_order_intent().await;
    message.intent.size = dec!(1000000); // 1 million

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    // Should process without overflow issues
    assert!(result.is_ok(), "Large size should be handled");

    ctx.cleanup().await;
}

#[tokio::test]
async fn test_e2e_order_with_precise_decimal_price() {
    let ctx = TestContext::setup().await;

    let mock_clob = MockClobClient::new();

    let mut message = ctx.create_order_intent().await;
    message.intent.limit_price = dec!(0.123456789);

    let result = process_order_intent(
        ctx.db.clone(),
        ctx.signer.clone(),
        &mock_clob,
        message,
        "",
        "",
    )
    .await;

    assert!(result.is_ok(), "Precise decimal price should be handled");

    ctx.cleanup().await;
}
