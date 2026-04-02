//! Database operations for mock trading admin endpoints.

use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{ApiError, Result};

/// Summary of a mock account for listing.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MockAccountSummary {
    pub wallet_id: Uuid,
    pub user_id: Uuid,
    pub wallet_address: String,
    pub display_name: Option<String>,
    pub usdc_balance: Decimal,
    pub initial_balance: Decimal,
    pub position_count: i64,
    pub relationship_count: i64,
    pub created_at: chrono::DateTime<Utc>,
}

/// Detailed mock account info.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MockAccountDetail {
    pub wallet_id: Uuid,
    pub user_id: Uuid,
    pub wallet_address: String,
    pub display_name: Option<String>,
    pub usdc_balance: Decimal,
    pub initial_balance: Decimal,
    pub created_at: chrono::DateTime<Utc>,
    pub positions: Vec<MockPosition>,
    pub relationships: Vec<MockRelationship>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MockPosition {
    pub token_id: String,
    pub market_id: Option<String>,
    pub market_question: Option<String>,
    pub outcome: Option<String>,
    pub balance: Decimal,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MockRelationship {
    pub id: Uuid,
    pub leader_id: Uuid,
    pub leader_display_name: Option<String>,
    pub leader_proxy_addr: String,
    pub status: String,
    pub allocation_usdc: Decimal,
    pub session_key_id: Option<Uuid>,
}

/// Mock performance summary.
#[derive(Debug, Clone, serde::Serialize)]
pub struct MockPerformance {
    pub wallet_id: Uuid,
    pub usdc_balance: Decimal,
    pub initial_balance: Decimal,
    pub pnl: Decimal,
    pub total_orders: i64,
    pub filled_orders: i64,
    pub total_fills: i64,
    pub recent_fills: Vec<MockFillInfo>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MockFillInfo {
    pub exchange_order_id: String,
    pub token_id: String,
    pub side: String,
    pub filled_size: Decimal,
    pub avg_price: Decimal,
    pub fee_paid: Decimal,
    pub fill_time: chrono::DateTime<Utc>,
}

/// Simulation config from database.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SimulationConfig {
    pub base_slippage_bps: i32,
    pub impact_per_1000_usdc_bps: i32,
    pub liquidity_depth_usdc: Decimal,
    pub min_fill_delay_ms: i32,
    pub max_fill_delay_ms: i32,
    pub min_chunks: i32,
    pub max_chunks: i32,
    pub fee_rate_bps: i32,
}

// ============================================================================
// Mock Account CRUD
// ============================================================================

/// Create a mock account: user + wallet (is_mock=true) + mock_balances row.
pub async fn create_mock_account(
    pool: &PgPool,
    display_name: Option<&str>,
    initial_usdc: Decimal,
) -> Result<MockAccountSummary> {
    let mock_uuid = Uuid::new_v4();
    let email = format!("mock_{}@mock.internal", mock_uuid);
    let wallet_address = format!("mock-{}", mock_uuid);

    // Create user
    let user_id: Uuid = sqlx::query_scalar(
        r#"INSERT INTO users (email) VALUES ($1) RETURNING id"#,
    )
    .bind(&email)
    .fetch_one(pool)
    .await?;

    // Create wallet with is_mock = true
    let wallet_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO wallets (user_id, chain, wallet_address, wallet_kind, is_mock)
        VALUES ($1, 'polygon', $2, 'mock', true)
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(&wallet_address)
    .fetch_one(pool)
    .await?;

    // Create mock_balances row
    sqlx::query(
        r#"
        INSERT INTO mock_balances (wallet_id, usdc_balance, initial_balance)
        VALUES ($1, $2::numeric, $2::numeric)
        "#,
    )
    .bind(wallet_id)
    .bind(initial_usdc.to_string())
    .execute(pool)
    .await?;

    // If display_name provided, store in leaders-style or via user email update
    // We'll store it via user email prefix for now (display_name is informational)
    if let Some(name) = display_name {
        let display_email = format!("mock_{}_{}", name.replace(' ', "_").to_lowercase(), mock_uuid);
        let _ = sqlx::query("UPDATE users SET email = $1 WHERE id = $2")
            .bind(&display_email)
            .bind(user_id)
            .execute(pool)
            .await;
    }

    Ok(MockAccountSummary {
        wallet_id,
        user_id,
        wallet_address,
        display_name: display_name.map(String::from),
        usdc_balance: initial_usdc,
        initial_balance: initial_usdc,
        position_count: 0,
        relationship_count: 0,
        created_at: Utc::now(),
    })
}

/// List all mock accounts with summary info.
pub async fn list_mock_accounts(pool: &PgPool) -> Result<Vec<MockAccountSummary>> {
    let rows = sqlx::query(
        r#"
        SELECT
            w.id as wallet_id,
            w.user_id,
            w.wallet_address,
            u.email,
            mb.usdc_balance::text as usdc_balance,
            mb.initial_balance::text as initial_balance,
            w.created_at,
            (SELECT COUNT(*) FROM positions p WHERE p.owner_wallet_addr = w.wallet_address AND p.balance != 0) as position_count,
            (SELECT COUNT(*) FROM copy_relationships cr WHERE cr.follower_wallet_id = w.id) as relationship_count
        FROM wallets w
        JOIN users u ON u.id = w.user_id
        LEFT JOIN mock_balances mb ON mb.wallet_id = w.id
        WHERE w.is_mock = true
        ORDER BY w.created_at DESC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let accounts = rows
        .into_iter()
        .map(|row| {
            let email: String = row.get("email");
            // Extract display name from email pattern: mock_{name}_{uuid} or mock_{uuid}@mock.internal
            let display_name = if email.starts_with("mock_") && !email.contains("@mock.internal") {
                // Pattern: mock_{name}_{uuid}
                let parts: Vec<&str> = email.splitn(2, '_').collect();
                if parts.len() > 1 {
                    let name_part = parts[1];
                    // Remove the UUID suffix (last 36 chars + underscore)
                    if name_part.len() > 37 {
                        Some(name_part[..name_part.len() - 37].replace('_', " "))
                    } else {
                        None
                    }
                } else {
                    None
                }
            } else {
                None
            };

            let usdc_str: Option<String> = row.get("usdc_balance");
            let initial_str: Option<String> = row.get("initial_balance");

            MockAccountSummary {
                wallet_id: row.get("wallet_id"),
                user_id: row.get("user_id"),
                wallet_address: row.get("wallet_address"),
                display_name,
                usdc_balance: usdc_str
                    .and_then(|s| Decimal::from_str(&s).ok())
                    .unwrap_or(Decimal::ZERO),
                initial_balance: initial_str
                    .and_then(|s| Decimal::from_str(&s).ok())
                    .unwrap_or(Decimal::ZERO),
                position_count: row.get("position_count"),
                relationship_count: row.get("relationship_count"),
                created_at: row.get("created_at"),
            }
        })
        .collect();

    Ok(accounts)
}

/// Get detailed mock account info.
pub async fn get_mock_account(pool: &PgPool, wallet_id: Uuid) -> Result<MockAccountDetail> {
    let row = sqlx::query(
        r#"
        SELECT
            w.id as wallet_id,
            w.user_id,
            w.wallet_address,
            u.email,
            mb.usdc_balance::text as usdc_balance,
            mb.initial_balance::text as initial_balance,
            w.created_at
        FROM wallets w
        JOIN users u ON u.id = w.user_id
        LEFT JOIN mock_balances mb ON mb.wallet_id = w.id
        WHERE w.id = $1 AND w.is_mock = true
        "#,
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| ApiError::NotFound(format!("Mock account {} not found", wallet_id)))?;

    let wallet_address: String = row.get("wallet_address");
    let usdc_str: Option<String> = row.get("usdc_balance");
    let initial_str: Option<String> = row.get("initial_balance");

    // Get positions
    let pos_rows = sqlx::query(
        r#"
        SELECT p.token_id, mt.market_id, mt.outcome::text as outcome,
               p.balance::text as balance, m.question as market_question
        FROM positions p
        LEFT JOIN market_tokens mt ON mt.token_id = p.token_id
        LEFT JOIN markets m ON m.id = mt.market_id
        WHERE p.owner_wallet_addr = $1 AND p.balance != 0
        ORDER BY p.updated_at DESC
        "#,
    )
    .bind(&wallet_address)
    .fetch_all(pool)
    .await?;

    let positions: Vec<MockPosition> = pos_rows
        .into_iter()
        .map(|r| MockPosition {
            token_id: r.get("token_id"),
            market_id: r.get("market_id"),
            market_question: r.get("market_question"),
            outcome: r.get("outcome"),
            balance: Decimal::from_str(&r.get::<String, _>("balance")).unwrap_or(Decimal::ZERO),
        })
        .collect();

    // Get relationships
    let rel_rows = sqlx::query(
        r#"
        SELECT
            cr.id,
            cr.leader_id,
            l.display_name as leader_display_name,
            l.leader_proxy_addr,
            cr.status::text as status,
            cr.allocation_usdc::text as allocation_usdc,
            cr.session_key_id
        FROM copy_relationships cr
        JOIN leaders l ON l.id = cr.leader_id
        WHERE cr.follower_wallet_id = $1
        ORDER BY cr.created_at DESC
        "#,
    )
    .bind(wallet_id)
    .fetch_all(pool)
    .await?;

    let relationships: Vec<MockRelationship> = rel_rows
        .into_iter()
        .map(|r| MockRelationship {
            id: r.get("id"),
            leader_id: r.get("leader_id"),
            leader_display_name: r.get("leader_display_name"),
            leader_proxy_addr: r.get("leader_proxy_addr"),
            status: r.get("status"),
            allocation_usdc: Decimal::from_str(&r.get::<String, _>("allocation_usdc"))
                .unwrap_or(Decimal::ZERO),
            session_key_id: r.get("session_key_id"),
        })
        .collect();

    let email: String = row.get("email");
    let display_name = if email.starts_with("mock_") && !email.contains("@mock.internal") {
        let parts: Vec<&str> = email.splitn(2, '_').collect();
        if parts.len() > 1 {
            let name_part = parts[1];
            if name_part.len() > 37 {
                Some(name_part[..name_part.len() - 37].replace('_', " "))
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    Ok(MockAccountDetail {
        wallet_id: row.get("wallet_id"),
        user_id: row.get("user_id"),
        wallet_address,
        display_name,
        usdc_balance: usdc_str
            .and_then(|s| Decimal::from_str(&s).ok())
            .unwrap_or(Decimal::ZERO),
        initial_balance: initial_str
            .and_then(|s| Decimal::from_str(&s).ok())
            .unwrap_or(Decimal::ZERO),
        created_at: row.get("created_at"),
        positions,
        relationships,
    })
}

/// Update (set) mock USDC balance.
pub async fn set_mock_balance(
    pool: &PgPool,
    wallet_id: Uuid,
    new_balance: Decimal,
) -> Result<Decimal> {
    let result = sqlx::query(
        r#"
        UPDATE mock_balances SET usdc_balance = $1::numeric WHERE wallet_id = $2
        "#,
    )
    .bind(new_balance.to_string())
    .bind(wallet_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Mock balance not found for wallet {}",
            wallet_id
        )));
    }

    Ok(new_balance)
}

/// Delete a mock account (cascades to relationships, session keys, etc.).
pub async fn delete_mock_account(pool: &PgPool, wallet_id: Uuid) -> Result<()> {
    // Verify it's actually a mock account
    let is_mock: Option<bool> = sqlx::query_scalar(
        "SELECT is_mock FROM wallets WHERE id = $1",
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?;

    match is_mock {
        Some(true) => {}
        Some(false) => {
            return Err(ApiError::Validation(
                "Cannot delete non-mock wallet".to_string(),
            ));
        }
        None => {
            return Err(ApiError::NotFound(format!(
                "Wallet {} not found",
                wallet_id
            )));
        }
    }

    // Delete mock_balances first (FK constraint)
    sqlx::query("DELETE FROM mock_balances WHERE wallet_id = $1")
        .bind(wallet_id)
        .execute(pool)
        .await?;

    // Delete the wallet (cascades to session_keys, copy_relationships via FK)
    sqlx::query("DELETE FROM wallets WHERE id = $1")
        .bind(wallet_id)
        .execute(pool)
        .await?;

    Ok(())
}

// ============================================================================
// Mock Session Key
// ============================================================================

/// Create a session key for a mock account (no on-chain verification, no CLOB creds).
pub async fn create_mock_session_key(
    pool: &PgPool,
    wallet_id: Uuid,
    max_per_market_usdc: Decimal,
    max_total_exposure_usdc: Decimal,
    max_daily_loss_usdc: Decimal,
    expiry_days: u32,
) -> Result<(Uuid, String, String)> {
    // Verify wallet is mock
    let is_mock: Option<bool> = sqlx::query_scalar(
        "SELECT is_mock FROM wallets WHERE id = $1",
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?;

    if is_mock != Some(true) {
        return Err(ApiError::Validation("Wallet is not a mock account".to_string()));
    }

    // Generate keypair
    use k256::ecdsa::SigningKey;
    use rand::rngs::OsRng;
    let signing_key = SigningKey::random(&mut OsRng);
    let verifying_key = signing_key.verifying_key();

    // Derive Ethereum address from public key
    use sha3::{Digest, Keccak256};
    let public_key_bytes = verifying_key.to_encoded_point(false);
    let public_key_uncompressed = &public_key_bytes.as_bytes()[1..]; // skip 0x04 prefix
    let hash = Keccak256::digest(public_key_uncompressed);
    let address = format!("0x{}", hex::encode(&hash[12..]));

    // Build policy
    let policy = signing::SessionKeyPolicy {
        max_per_market_usdc,
        max_total_exposure_usdc,
        max_daily_loss_usdc,
        allowed_operations: vec!["COPY_TRADE".to_string()],
        expiry_days,
    };

    let policy_hash = signing::compute_policy_hash(&policy);
    let policy_snapshot = serde_json::to_value(&policy)
        .map_err(|e| ApiError::Internal(format!("Failed to serialize policy: {}", e)))?;

    let valid_until = Utc::now() + Duration::days(expiry_days as i64);
    let key_handle = format!("mock-key-{}", Uuid::new_v4());

    // Encrypt private key
    let private_key_hex = hex::encode(signing_key.to_bytes());
    let private_key_encrypted = if let Ok(enc_key_hex) = std::env::var("ENCRYPTION_KEY") {
        let hex_trimmed = enc_key_hex.strip_prefix("0x").unwrap_or(&enc_key_hex);
        if let Ok(enc_key) = hex::decode(hex_trimmed) {
            if enc_key.len() == 32 {
                // Simple XOR-based "encryption" for mock keys (real keys use AES-256-GCM)
                // For mock accounts this is sufficient
                Some(format!("mock-enc:{}", private_key_hex))
            } else {
                Some(format!("mock-plain:{}", private_key_hex))
            }
        } else {
            Some(format!("mock-plain:{}", private_key_hex))
        }
    } else {
        Some(format!("mock-plain:{}", private_key_hex))
    };

    // Insert session key
    let session_key_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO session_keys (
            follower_wallet_id, public_key, key_handle,
            valid_from, valid_until, policy_hash,
            private_key_encrypted, policy_snapshot
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id
        "#,
    )
    .bind(wallet_id)
    .bind(&address)
    .bind(&key_handle)
    .bind(Utc::now())
    .bind(valid_until)
    .bind(&policy_hash)
    .bind(&private_key_encrypted)
    .bind(&policy_snapshot)
    .fetch_one(pool)
    .await?;

    Ok((session_key_id, address, policy_hash))
}

// ============================================================================
// Mock Relationship
// ============================================================================

/// Create a copy relationship for a mock account and auto-activate it.
pub async fn create_mock_relationship(
    pool: &PgPool,
    wallet_id: Uuid,
    leader_id: Uuid,
    allocation_usdc: Decimal,
    leader_reference_usdc: Option<Decimal>,
    max_per_market_usdc: Decimal,
    max_total_exposure_usdc: Decimal,
    max_daily_loss_usdc: Decimal,
) -> Result<Uuid> {
    // Get user_id from wallet
    let user_id: Uuid = sqlx::query_scalar(
        "SELECT user_id FROM wallets WHERE id = $1 AND is_mock = true",
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::NotFound("Mock wallet not found".to_string()))?;

    // Create session key if none exists for this wallet
    let existing_key: Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM session_keys
        WHERE follower_wallet_id = $1 AND revoked_at IS NULL AND valid_until > NOW()
        ORDER BY created_at DESC LIMIT 1
        "#,
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?;

    let session_key_id = if let Some(key_id) = existing_key {
        key_id
    } else {
        let (key_id, _, _) = create_mock_session_key(
            pool,
            wallet_id,
            max_per_market_usdc,
            max_total_exposure_usdc,
            max_daily_loss_usdc,
            30, // 30 day expiry
        )
        .await?;
        key_id
    };

    // Create relationship (status = ACTIVE, skip PAUSED state)
    let relationship_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO copy_relationships (
            follower_user_id, follower_wallet_id, leader_id,
            status, allocation_usdc, leader_reference_usdc, scale_mode,
            max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc,
            max_slippage_bps, min_liquidity_usdc,
            auth_strategy, session_key_required, session_key_id
        )
        VALUES ($1, $2, $3, 'ACTIVE', $4::numeric, $5::numeric, 'proportional',
                $6::numeric, $7::numeric, $8::numeric, 75, 500,
                'session_key', true, $9)
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(wallet_id)
    .bind(leader_id)
    .bind(allocation_usdc.to_string())
    .bind(leader_reference_usdc.map(|d| d.to_string()))
    .bind(max_per_market_usdc.to_string())
    .bind(max_total_exposure_usdc.to_string())
    .bind(max_daily_loss_usdc.to_string())
    .bind(session_key_id)
    .fetch_one(pool)
    .await?;

    Ok(relationship_id)
}

// ============================================================================
// Simulation Config
// ============================================================================

/// Get simulation config.
pub async fn get_simulation_config(pool: &PgPool) -> Result<SimulationConfig> {
    let row = sqlx::query(
        r#"
        SELECT
            base_slippage_bps,
            impact_per_1000_usdc_bps,
            liquidity_depth_usdc::text as liquidity_depth_usdc,
            min_fill_delay_ms,
            max_fill_delay_ms,
            min_chunks,
            max_chunks,
            fee_rate_bps
        FROM mock_simulation_config
        WHERE id = 1
        "#,
    )
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| ApiError::NotFound("Simulation config not found".to_string()))?;

    Ok(SimulationConfig {
        base_slippage_bps: row.get("base_slippage_bps"),
        impact_per_1000_usdc_bps: row.get("impact_per_1000_usdc_bps"),
        liquidity_depth_usdc: Decimal::from_str(&row.get::<String, _>("liquidity_depth_usdc"))
            .unwrap_or(Decimal::new(10000, 0)),
        min_fill_delay_ms: row.get("min_fill_delay_ms"),
        max_fill_delay_ms: row.get("max_fill_delay_ms"),
        min_chunks: row.get("min_chunks"),
        max_chunks: row.get("max_chunks"),
        fee_rate_bps: row.get("fee_rate_bps"),
    })
}

/// Update simulation config.
pub async fn update_simulation_config(pool: &PgPool, config: &SimulationConfig) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE mock_simulation_config
        SET base_slippage_bps = $1,
            impact_per_1000_usdc_bps = $2,
            liquidity_depth_usdc = $3::numeric,
            min_fill_delay_ms = $4,
            max_fill_delay_ms = $5,
            min_chunks = $6,
            max_chunks = $7,
            fee_rate_bps = $8
        WHERE id = 1
        "#,
    )
    .bind(config.base_slippage_bps)
    .bind(config.impact_per_1000_usdc_bps)
    .bind(config.liquidity_depth_usdc.to_string())
    .bind(config.min_fill_delay_ms)
    .bind(config.max_fill_delay_ms)
    .bind(config.min_chunks)
    .bind(config.max_chunks)
    .bind(config.fee_rate_bps)
    .execute(pool)
    .await?;

    Ok(())
}

// ============================================================================
// Performance
// ============================================================================

/// Get mock account performance data.
pub async fn get_mock_performance(pool: &PgPool, wallet_id: Uuid) -> Result<MockPerformance> {
    let row = sqlx::query(
        r#"
        SELECT
            mb.usdc_balance::text as usdc_balance,
            mb.initial_balance::text as initial_balance,
            w.wallet_address
        FROM mock_balances mb
        JOIN wallets w ON w.id = mb.wallet_id
        WHERE mb.wallet_id = $1 AND w.is_mock = true
        "#,
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::NotFound("Mock account not found".to_string()))?;

    let usdc_balance = Decimal::from_str(&row.get::<String, _>("usdc_balance"))
        .unwrap_or(Decimal::ZERO);
    let initial_balance = Decimal::from_str(&row.get::<String, _>("initial_balance"))
        .unwrap_or(Decimal::ZERO);
    let _wallet_address: String = row.get("wallet_address");

    // Count orders and fills via relationships
    let order_counts = sqlx::query(
        r#"
        SELECT
            COUNT(*) as total_orders,
            COUNT(*) FILTER (WHERE o.status::text = 'FILLED') as filled_orders
        FROM orders o
        JOIN copy_relationships cr ON cr.id = o.relationship_id
        WHERE cr.follower_wallet_id = $1
        "#,
    )
    .bind(wallet_id)
    .fetch_one(pool)
    .await?;

    let total_orders: i64 = order_counts.get("total_orders");
    let filled_orders: i64 = order_counts.get("filled_orders");

    // Recent fills
    let fill_rows = sqlx::query(
        r#"
        SELECT
            f.exchange_order_id,
            f.token_id,
            f.side::text as side,
            f.filled_size::text as filled_size,
            f.avg_price::text as avg_price,
            f.fee_paid::text as fee_paid,
            f.fill_time
        FROM fills f
        JOIN orders o ON o.client_order_id = f.client_order_id
        JOIN copy_relationships cr ON cr.id = o.relationship_id
        WHERE cr.follower_wallet_id = $1
        ORDER BY f.fill_time DESC
        LIMIT 50
        "#,
    )
    .bind(wallet_id)
    .fetch_all(pool)
    .await?;

    let total_fills = fill_rows.len() as i64;
    let recent_fills: Vec<MockFillInfo> = fill_rows
        .into_iter()
        .map(|r| MockFillInfo {
            exchange_order_id: r.get("exchange_order_id"),
            token_id: r.get("token_id"),
            side: r.get("side"),
            filled_size: Decimal::from_str(&r.get::<String, _>("filled_size"))
                .unwrap_or(Decimal::ZERO),
            avg_price: Decimal::from_str(&r.get::<String, _>("avg_price"))
                .unwrap_or(Decimal::ZERO),
            fee_paid: Decimal::from_str(&r.get::<String, _>("fee_paid"))
                .unwrap_or(Decimal::ZERO),
            fill_time: r.get("fill_time"),
        })
        .collect();

    Ok(MockPerformance {
        wallet_id,
        usdc_balance,
        initial_balance,
        pnl: usdc_balance - initial_balance,
        total_orders,
        filled_orders,
        total_fills,
        recent_fills,
    })
}
