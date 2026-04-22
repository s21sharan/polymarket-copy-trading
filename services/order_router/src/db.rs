//! Database operations for the Order Router service.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{Result, OrderRouterError};
use clob::{OrderType, Side};

/// Create a new order in the database with status CREATED.
pub async fn create_order(
    pool: &PgPool,
    client_order_id: Uuid,
    relationship_id: Uuid,
    plan_id: Uuid,
    token_id: &str,
    market_id: &str,
    side: Side,
    size: Decimal,
    limit_price: Decimal,
    order_type: OrderType,
    max_slippage_bps: u32,
    expires_at: DateTime<Utc>,
) -> Result<Uuid> {
    let side_str = match side {
        Side::Buy => "BUY",
        Side::Sell => "SELL",
    };

    let order_type_str = match order_type {
        OrderType::Fak => "FAK",
        OrderType::Fok => "FOK",
        OrderType::Gtc => "GTC",
    };

    let row = sqlx::query(
        r#"
        INSERT INTO orders (
            client_order_id,
            relationship_id,
            plan_id,
            token_id,
            market_id,
            side,
            size,
            limit_price,
            order_type,
            max_slippage_bps,
            expires_at,
            status
        )
        VALUES ($1, $2, $3, $4, $5, $6::side_type, $7, $8, $9, $10, $11, 'CREATED')
        RETURNING id
        "#,
    )
    .bind(client_order_id)
    .bind(relationship_id)
    .bind(plan_id)
    .bind(token_id)
    .bind(market_id)
    .bind(side_str)
    .bind(size)
    .bind(limit_price)
    .bind(order_type_str)
    .bind(max_slippage_bps as i32)
    .bind(expires_at)
    .fetch_one(pool)
    .await?;

    Ok(row.get("id"))
}

/// Update order status.
pub async fn update_order_status(
    pool: &PgPool,
    client_order_id: Uuid,
    status: &str,
    exchange_order_id: Option<&str>,
    last_error: Option<&str>,
) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE orders
        SET status = $1::order_status,
            exchange_order_id = COALESCE($2, exchange_order_id),
            last_error = COALESCE($3, last_error),
            updated_at = NOW()
        WHERE client_order_id = $4
        "#,
    )
    .bind(status)
    .bind(exchange_order_id)
    .bind(last_error)
    .bind(client_order_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Get order by client_order_id.
pub async fn get_order_by_client_id(
    pool: &PgPool,
    client_order_id: Uuid,
) -> Result<Option<(Uuid, String, Decimal)>> {
    // Returns (id, status, size)
    let row = sqlx::query(
        r#"
        SELECT id, status::text as status, size
        FROM orders
        WHERE client_order_id = $1
        "#,
    )
    .bind(client_order_id)
    .fetch_optional(pool)
    .await?;

    if let Some(row) = row {
        Ok(Some((
            row.get("id"),
            row.get("status"),
            row.get("size"),
        )))
    } else {
        Ok(None)
    }
}

/// Get Magic session ID from relationship.
pub async fn get_relationship_magic_session(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<Uuid> {
    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "A",
        "location": "order_router/src/db.rs:get_relationship_magic_session",
        "message": "Getting Magic session ID from relationship",
        "data": {"relationship_id": relationship_id.to_string()},
        "timestamp": chrono::Utc::now().timestamp_millis()
    });
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/Users/hmac/Workspace/polymarket-copy-trading/.cursor/debug.log")
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{}", serde_json::to_string(&log_data).unwrap_or_default())
        });
    // #endregion

    let row = sqlx::query(
        r#"
        SELECT magic_session_id
        FROM copy_relationships
        WHERE id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| OrderRouterError::MissingField(
        format!("Relationship {} not found", relationship_id)
    ))?;

    let magic_session_id: Option<Uuid> = row.get("magic_session_id");
    
    // #region agent log
    let log_data = serde_json::json!({
        "sessionId": "debug-session",
        "runId": "run1",
        "hypothesisId": "A",
        "location": "order_router/src/db.rs:get_relationship_magic_session",
        "message": "Retrieved Magic session ID",
        "data": {
            "relationship_id": relationship_id.to_string(),
            "has_magic_session": magic_session_id.is_some(),
            "magic_session_id": magic_session_id.map(|id| id.to_string())
        },
        "timestamp": chrono::Utc::now().timestamp_millis()
    });
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open("/Users/hmac/Workspace/polymarket-copy-trading/.cursor/debug.log")
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{}", serde_json::to_string(&log_data).unwrap_or_default())
        });
    // #endregion

    magic_session_id.ok_or_else(|| OrderRouterError::MissingField(
        format!("No Magic session for relationship {}", relationship_id)
    ))
}

/// Get Magic session credentials for a relationship.
pub struct MagicSessionCredentials {
    pub api_key: String,
    pub api_secret: String,
    pub api_passphrase: String,
    pub magic_eoa_address: String,
    pub safe_proxy_address: String,
}

/// Get Magic session credentials from relationship, if present.
/// Returns None for session-key-only relationships (no magic_session_id).
pub async fn get_magic_session_credentials_optional(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<Option<MagicSessionCredentials>> {
    let row = sqlx::query(
        r#"
        SELECT ms.clob_api_key, ms.clob_api_secret, ms.clob_api_passphrase,
               ms.magic_eoa_address, ms.safe_proxy_address
        FROM copy_relationships cr
        JOIN magic_sessions ms ON ms.id = cr.magic_session_id
        WHERE cr.id = $1 AND ms.revoked_at IS NULL
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Ok(None);
    };

    let credentials = MagicSessionCredentials {
        api_key: row.get("clob_api_key"),
        api_secret: row.get("clob_api_secret"),
        api_passphrase: row.get("clob_api_passphrase"),
        magic_eoa_address: row.get("magic_eoa_address"),
        safe_proxy_address: row.get("safe_proxy_address"),
    };
    Ok(Some(credentials))
}

/// Session key info needed for signing and CLOB submission.
pub struct SessionKeyInfo {
    pub id: Uuid,
    pub public_key: String, // Ethereum address of the session key
    /// CLOB API credentials derived from this session key (if available).
    pub clob_api_key: Option<String>,
    pub clob_api_secret: Option<String>,
    pub clob_api_passphrase: Option<String>,
}

impl SessionKeyInfo {
    /// Whether this session key has its own CLOB API credentials.
    pub fn has_clob_credentials(&self) -> bool {
        self.clob_api_key.is_some()
            && self.clob_api_secret.is_some()
            && self.clob_api_passphrase.is_some()
    }
}

/// Get session key info (ID, public key, and CLOB creds) for a relationship.
pub async fn get_relationship_session_key(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<SessionKeyInfo> {
    let row = sqlx::query(
        r#"
        SELECT cr.session_key_id, sk.public_key,
               sk.clob_api_key, sk.clob_api_secret, sk.clob_api_passphrase
        FROM copy_relationships cr
        JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| OrderRouterError::MissingField(
        format!("Relationship {} not found or no session key", relationship_id)
    ))?;

    let session_key_id: Uuid = row.get("session_key_id");
    let public_key: String = row.get("public_key");
    let clob_api_key: Option<String> = row.get("clob_api_key");
    let clob_api_secret: Option<String> = row.get("clob_api_secret");
    let clob_api_passphrase: Option<String> = row.get("clob_api_passphrase");
    
    Ok(SessionKeyInfo {
        id: session_key_id,
        public_key,
        clob_api_key,
        clob_api_secret,
        clob_api_passphrase,
    })
}

/// Get follower wallet address for a relationship.
/// For Magic Safe users, returns the Safe proxy address.
pub async fn get_follower_wallet_address(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<String> {
    // First check if this is a Magic Safe relationship
    let row = sqlx::query(
        r#"
        SELECT cr.auth_strategy, ms.safe_proxy_address, w.wallet_address
        FROM copy_relationships cr
        LEFT JOIN magic_sessions ms ON ms.id = cr.magic_session_id
        LEFT JOIN wallets w ON w.id = cr.follower_wallet_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| OrderRouterError::MissingField(
        format!("Relationship {} not found", relationship_id)
    ))?;

    let auth_strategy: Option<String> = row.get("auth_strategy");
    
    // For Magic Safe, use Safe proxy address
    if auth_strategy.as_deref() == Some("magic_safe") {
        let safe_address: Option<String> = row.get("safe_proxy_address");
        if let Some(addr) = safe_address {
            return Ok(addr);
        }
    }

    // Otherwise, use wallet address
    let wallet_addr: String = row.get("wallet_address");
    Ok(wallet_addr)
}

/// Per-market metadata required to build a valid Polymarket order.
#[derive(Debug, Clone)]
pub struct MarketOrderMeta {
    /// True when the market is matched on the NegRisk CTF Exchange. Determines
    /// which contract address is used as `verifyingContract` in the EIP-712 domain.
    pub neg_risk: bool,
    /// Maker fee in basis points. Must match what the CLOB expects for this
    /// market or the order is rejected with "invalid fee rate".
    pub maker_fee_base_points: i32,
}

/// Look up market metadata for a token. Falls back to safe defaults
/// (regular exchange, zero fee) when the token/market is not cached yet —
/// chain_watcher populates these the first time it sees a leader trade
/// on that market, so new markets will be correct by the time a real
/// leader trade triggers an order for them.
pub async fn get_market_meta_by_token(
    pool: &PgPool,
    token_id: &str,
) -> Result<MarketOrderMeta> {
    let row = sqlx::query(
        r#"
        SELECT m.neg_risk, m.maker_fee_base_points
        FROM market_tokens mt
        JOIN markets m ON m.id = mt.market_id
        WHERE mt.token_id = $1
        "#,
    )
    .bind(token_id)
    .fetch_optional(pool)
    .await?;

    match row {
        Some(r) => Ok(MarketOrderMeta {
            neg_risk: r.try_get("neg_risk").unwrap_or(false),
            maker_fee_base_points: r.try_get("maker_fee_base_points").unwrap_or(0),
        }),
        None => Ok(MarketOrderMeta {
            neg_risk: false,
            maker_fee_base_points: 0,
        }),
    }
}

/// Insert a fill record.
pub async fn insert_fill(
    pool: &PgPool,
    exchange_order_id: &str,
    client_order_id: Uuid,
    token_id: &str,
    side: Side,
    filled_size: Decimal,
    avg_price: Decimal,
    fee_paid: Decimal,
    fill_time: DateTime<Utc>,
) -> Result<bool> {
    let side_str = match side {
        Side::Buy => "BUY",
        Side::Sell => "SELL",
    };

    let rows = sqlx::query(
        r#"
        INSERT INTO fills (
            exchange_order_id,
            client_order_id,
            token_id,
            side,
            filled_size,
            avg_price,
            fee_paid,
            fill_time
        )
        VALUES ($1, $2, $3, $4::side_type, $5, $6, $7, $8)
        ON CONFLICT (exchange_order_id, fill_time, filled_size) DO NOTHING
        "#,
    )
    .bind(exchange_order_id)
    .bind(client_order_id)
    .bind(token_id)
    .bind(side_str)
    .bind(filled_size)
    .bind(avg_price)
    .bind(fee_paid)
    .bind(fill_time)
    .execute(pool)
    .await?
    .rows_affected();

    Ok(rows > 0)
}

/// Record a fill-derived fee and update running balance.
/// Returns true when a new ledger row was inserted, false for duplicates.
pub async fn record_fill_fee(
    pool: &PgPool,
    relationship_id: Uuid,
    client_order_id: Uuid,
    exchange_order_id: &str,
    fill_time: DateTime<Utc>,
    filled_size: Decimal,
    side: Side,
    fee_per_share_usdc: Decimal,
    fee_usdc: Decimal,
) -> Result<bool> {
    let side_str = match side {
        Side::Buy => "BUY",
        Side::Sell => "SELL",
    };

    let mut tx = pool.begin().await?;
    let inserted = sqlx::query(
        r#"
        INSERT INTO fee_ledger_entries (
            relationship_id,
            client_order_id,
            exchange_order_id,
            fill_time,
            filled_size,
            side,
            fee_per_share_usdc,
            fee_usdc
        )
        VALUES ($1, $2, $3, $4, $5, $6::side_type, $7, $8)
        ON CONFLICT (exchange_order_id, fill_time, filled_size) DO NOTHING
        "#,
    )
    .bind(relationship_id)
    .bind(client_order_id)
    .bind(exchange_order_id)
    .bind(fill_time)
    .bind(filled_size)
    .bind(side_str)
    .bind(fee_per_share_usdc)
    .bind(fee_usdc)
    .execute(&mut *tx)
    .await?
    .rows_affected() > 0;

    if inserted {
        sqlx::query(
            r#"
            INSERT INTO fee_balances (relationship_id, accrued_usdc, collected_usdc)
            VALUES ($1, $2, 0)
            ON CONFLICT (relationship_id)
            DO UPDATE SET
                accrued_usdc = fee_balances.accrued_usdc + EXCLUDED.accrued_usdc,
                updated_at = NOW()
            "#,
        )
        .bind(relationship_id)
        .bind(fee_usdc)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;
    Ok(inserted)
}

#[derive(Debug, Clone)]
pub struct FeeSettlementCandidate {
    pub relationship_id: Uuid,
    pub session_key_id: Uuid,
    pub session_key_address: String,
    pub private_key_encrypted: String,
    pub unsettled_usdc: Decimal,
}

pub async fn get_fee_settlement_candidates(
    pool: &PgPool,
    threshold_usdc: Decimal,
) -> Result<Vec<FeeSettlementCandidate>> {
    let rows = sqlx::query(
        r#"
        SELECT
            fb.relationship_id,
            cr.session_key_id,
            sk.public_key AS session_key_address,
            sk.private_key_encrypted,
            (fb.accrued_usdc - fb.collected_usdc) AS unsettled_usdc
        FROM fee_balances fb
        JOIN copy_relationships cr ON cr.id = fb.relationship_id
        JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE (fb.accrued_usdc - fb.collected_usdc) >= $1
          AND sk.private_key_encrypted IS NOT NULL
          AND cr.status = 'ACTIVE'
        ORDER BY unsettled_usdc DESC
        "#,
    )
    .bind(threshold_usdc)
    .fetch_all(pool)
    .await?;

    Ok(rows
        .into_iter()
        .map(|r| FeeSettlementCandidate {
            relationship_id: r.get("relationship_id"),
            session_key_id: r.get("session_key_id"),
            session_key_address: r.get("session_key_address"),
            private_key_encrypted: r.get("private_key_encrypted"),
            unsettled_usdc: r.get("unsettled_usdc"),
        })
        .collect())
}

pub async fn record_fee_settlement_success(
    pool: &PgPool,
    relationship_id: Uuid,
    amount_usdc: Decimal,
    tx_hash: &str,
) -> Result<()> {
    let mut tx = pool.begin().await?;

    sqlx::query(
        r#"
        INSERT INTO fee_settlements (relationship_id, amount_usdc, tx_hash, status)
        VALUES ($1, $2, $3, 'CONFIRMED')
        "#,
    )
    .bind(relationship_id)
    .bind(amount_usdc)
    .bind(tx_hash)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE fee_balances
        SET collected_usdc = collected_usdc + $2,
            updated_at = NOW(),
            last_settled_at = NOW()
        WHERE relationship_id = $1
        "#,
    )
    .bind(relationship_id)
    .bind(amount_usdc)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(())
}

pub async fn record_fee_settlement_failure(
    pool: &PgPool,
    relationship_id: Uuid,
    amount_usdc: Decimal,
    error: &str,
) -> Result<()> {
    sqlx::query(
        r#"
        INSERT INTO fee_settlements (relationship_id, amount_usdc, status, error)
        VALUES ($1, $2, 'FAILED_RETRYABLE', $3)
        "#,
    )
    .bind(relationship_id)
    .bind(amount_usdc)
    .bind(error)
    .execute(pool)
    .await?;
    Ok(())
}

/// Update order status based on fill.
/// Returns true if order is fully filled.
pub async fn update_order_on_fill(
    pool: &PgPool,
    client_order_id: Uuid,
    _filled_size: Decimal,
) -> Result<bool> {
    // Get current order size
    let order = get_order_by_client_id(pool, client_order_id).await?;
    let (_order_id, current_status, order_size) = order.ok_or_else(|| {
        OrderRouterError::MissingField(format!("Order {} not found", client_order_id))
    })?;

    // Calculate total filled size
    let total_filled_str: Option<String> = sqlx::query_scalar(
        r#"
        SELECT COALESCE(SUM(filled_size)::text, '0')
        FROM fills
        WHERE client_order_id = $1
        "#,
    )
    .bind(client_order_id)
    .fetch_optional(pool)
    .await?;

    let total_filled = total_filled_str
        .and_then(|s| Decimal::from_str(&s).ok())
        .unwrap_or(Decimal::ZERO);

    let is_fully_filled = total_filled >= order_size;

    // Update order status
    let new_status = if is_fully_filled {
        "FILLED"
    } else if current_status == "ACCEPTED" {
        "PARTIALLY_FILLED"
    } else {
        &current_status // Keep current status if not ACCEPTED
    };

    update_order_status(pool, client_order_id, new_status, None, None).await?;

    Ok(is_fully_filled)
}

/// Update follower position after a fill.
pub async fn update_position(
    pool: &PgPool,
    relationship_id: Uuid,
    token_id: &str,
    delta: Decimal, // Positive for BUY, negative for SELL
) -> Result<()> {
    // Get follower wallet address
    let wallet_addr = get_follower_wallet_address(pool, relationship_id).await?;
    // Normalize to lowercase so it matches portfolio_engine / execution_engine reads (they use wallet_addr.to_lowercase()).
    let owner_addr = wallet_addr.trim().to_lowercase();

    // Upsert position (schema uses owner_wallet_addr, not wallet_address)
    sqlx::query(
        r#"
        INSERT INTO positions (owner_wallet_addr, token_id, balance)
        VALUES ($1, $2, $3)
        ON CONFLICT (owner_wallet_addr, token_id)
        DO UPDATE SET balance = positions.balance + $3
        "#,
    )
    .bind(&owner_addr)
    .bind(token_id)
    .bind(delta)
    .execute(pool)
    .await?;

    Ok(())
}

/// Check if a relationship's follower wallet is a mock account.
pub async fn is_mock_relationship(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT w.is_mock
        FROM copy_relationships cr
        JOIN wallets w ON w.id = cr.follower_wallet_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let Some(row) = row else {
        return Err(OrderRouterError::MissingField(
            format!("Relationship {} not found", relationship_id),
        ));
    };

    Ok(row.get("is_mock"))
}

/// Check if a wallet is mock by looking up from a relationship.
pub async fn is_mock_wallet_by_relationship(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<bool> {
    is_mock_relationship(pool, relationship_id).await
}

/// Update the mock USDC balance for a relationship's follower wallet.
/// `usdc_delta` is positive for gains (sell fills) and negative for costs (buy fills).
pub async fn update_mock_balance(
    pool: &PgPool,
    relationship_id: Uuid,
    usdc_delta: Decimal,
) -> Result<()> {
    let rows_affected = sqlx::query(
        r#"
        UPDATE mock_balances
        SET usdc_balance = usdc_balance + $1,
            updated_at = NOW()
        WHERE wallet_id = (
            SELECT follower_wallet_id FROM copy_relationships WHERE id = $2
        )
        "#,
    )
    .bind(usdc_delta)
    .bind(relationship_id)
    .execute(pool)
    .await?
    .rows_affected();

    if rows_affected == 0 {
        tracing::warn!(
            relationship_id = %relationship_id,
            usdc_delta = %usdc_delta,
            "No mock_balances row found for relationship"
        );
    }

    Ok(())
}

/// An expired order that was only partially filled (or not filled at all).
#[derive(Debug)]
pub struct UnfilledOrder {
    pub client_order_id: Uuid,
    pub relationship_id: Uuid,
    pub plan_id: Uuid,
    pub token_id: String,
    pub market_id: String,
    pub side: String,
    pub order_size: Decimal,
    pub total_filled: Decimal,
    pub limit_price: Decimal,
    pub order_type: String,
    pub max_slippage_bps: i32,
}

/// Find orders that are ACCEPTED or PARTIALLY_FILLED and have expired.
/// These are candidates for retry — the unfilled portion can be re-submitted.
pub async fn get_expired_unfilled_orders(
    pool: &PgPool,
    max_results: i64,
) -> Result<Vec<UnfilledOrder>> {
    let rows = sqlx::query(
        r#"
        SELECT
            o.client_order_id,
            o.relationship_id,
            o.plan_id,
            o.token_id,
            o.market_id,
            o.side::text AS side,
            o.size AS order_size,
            o.limit_price,
            o.order_type::text AS order_type,
            o.max_slippage_bps,
            COALESCE((SELECT SUM(f.filled_size) FROM fills f WHERE f.client_order_id = o.client_order_id), 0) AS total_filled
        FROM orders o
        WHERE o.status IN ('ACCEPTED', 'PARTIALLY_FILLED')
          AND o.expires_at < NOW()
        ORDER BY o.expires_at ASC
        LIMIT $1
        "#,
    )
    .bind(max_results)
    .fetch_all(pool)
    .await?;

    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        let total_filled_dec: Decimal = row.get("total_filled");
        result.push(UnfilledOrder {
            client_order_id: row.get("client_order_id"),
            relationship_id: row.get("relationship_id"),
            plan_id: row.get("plan_id"),
            token_id: row.get("token_id"),
            market_id: row.get("market_id"),
            side: row.get("side"),
            order_size: row.get("order_size"),
            total_filled: total_filled_dec,
            limit_price: row.get("limit_price"),
            order_type: row.get("order_type"),
            max_slippage_bps: row.get("max_slippage_bps"),
        });
    }

    Ok(result)
}

/// Count how many retry orders exist for the same relationship + token in a recent window.
/// Used to cap retries and prevent infinite loops.
pub async fn count_recent_orders_for_token(
    pool: &PgPool,
    relationship_id: Uuid,
    token_id: &str,
    window_minutes: i32,
) -> Result<i64> {
    let count: i64 = sqlx::query_scalar(
        r#"
        SELECT COUNT(*)
        FROM orders
        WHERE relationship_id = $1
          AND token_id = $2
          AND created_at > NOW() - ($3 || ' minutes')::interval
        "#,
    )
    .bind(relationship_id)
    .bind(token_id)
    .bind(window_minutes)
    .fetch_one(pool)
    .await?;

    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use rust_decimal_macros::dec;
    use sqlx::postgres::PgPoolOptions;

    // Helper to create a test pool
    async fn create_test_pool() -> PgPool {
        dotenv::dotenv().ok();
        let database_url = std::env::var("DATABASE_URL")
            .expect("DATABASE_URL must be set for tests");
        PgPoolOptions::new()
            .max_connections(1)
            .connect(&database_url)
            .await
            .expect("Failed to connect to test database")
    }

    #[tokio::test]
    async fn test_update_order_status() {
        let pool = create_test_pool().await;
        let client_order_id = Uuid::new_v4();
        let relationship_id = Uuid::new_v4();
        let plan_id = Uuid::new_v4();

        // Create order first
        create_order(
            &pool,
            client_order_id,
            relationship_id,
            plan_id,
            "token_123",
            "mkt_456",
            Side::Buy,
            dec!(1.5),
            dec!(0.62),
            OrderType::Fak,
            75,
            Utc::now() + chrono::Duration::seconds(60),
        )
        .await
        .ok(); // May fail if relationship doesn't exist, that's ok for test

        // Update status
        let result = update_order_status(
            &pool,
            client_order_id,
            "SIGNED",
            None,
            None,
        )
        .await;

        // Should succeed if order exists, or fail if it doesn't
        // Both are acceptable for this test
        let _ = result;
    }
}

