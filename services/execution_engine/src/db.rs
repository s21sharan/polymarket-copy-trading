//! Database operations for the Execution Engine service.

use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use rust_decimal::MathematicalOps;
use sqlx::{PgPool, Row};
use std::collections::HashMap;
use std::str::FromStr;
use uuid::Uuid;

use crate::error::Result;
use risk::RelationshipStatus;

/// Risk limits for a relationship.
#[derive(Debug, Clone)]
pub struct RiskLimits {
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub min_liquidity_usdc: Decimal,
}

/// Get relationship status from database.
pub async fn get_relationship_status(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<RelationshipStatus> {
    let row = sqlx::query(
        r#"
        SELECT status::text as status
        FROM copy_relationships
        WHERE id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let status_str: String = row
        .ok_or_else(|| crate::error::ExecutionEngineError::MissingField(
            format!("Relationship {} not found", relationship_id)
        ))?
        .get("status");

    match status_str.as_str() {
        "ACTIVE" => Ok(RelationshipStatus::Active),
        "PAUSED" => Ok(RelationshipStatus::Paused),
        "STOPPED" => Ok(RelationshipStatus::Stopped),
        _ => Ok(RelationshipStatus::Paused), // Default to paused for unknown status
    }
}

/// Check if session key is valid for a relationship.
pub async fn get_session_key_validity(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT 
            cr.session_key_id,
            cr.session_key_required,
            cr.auth_strategy,
            cr.magic_session_id,
            sk.id as key_exists,
            sk.valid_until,
            sk.revoked_at,
            ms.revoked_at as magic_revoked_at
        FROM copy_relationships cr
        LEFT JOIN session_keys sk ON sk.id = cr.session_key_id
        LEFT JOIN magic_sessions ms ON ms.id = cr.magic_session_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| crate::error::ExecutionEngineError::MissingField(
        format!("Relationship {} not found", relationship_id)
    ))?;

    let auth_strategy: String = row.get("auth_strategy");
    let _session_key_required: bool = row.get("session_key_required");

    if auth_strategy == "magic_safe" {
        let magic_session_id: Option<Uuid> = row.get("magic_session_id");
        if magic_session_id.is_none() {
            return Ok(false);
        }
        let magic_revoked_at: Option<chrono::DateTime<Utc>> = row.get("magic_revoked_at");
        if let Some(revoked) = magic_revoked_at {
            if revoked <= Utc::now() {
                return Ok(false);
            }
        }
        return Ok(true);
    }

    let session_key_id: Option<Uuid> = row.get("session_key_id");
    
    // If session key is required but not set, return false
    if session_key_id.is_none() {
        return Ok(false);
    }

    let key_exists: Option<Uuid> = row.get("key_exists");
    
    // If session key doesn't exist, return false
    if key_exists.is_none() {
        return Ok(false);
    }

    // Check if key is expired or revoked
    let valid_until: Option<chrono::DateTime<Utc>> = row.get("valid_until");
    let revoked_at: Option<chrono::DateTime<Utc>> = row.get("revoked_at");
    let now = Utc::now();

    if let Some(revoked) = revoked_at {
        if revoked <= now {
            return Ok(false);
        }
    }

    if let Some(valid_until) = valid_until {
        if valid_until < now {
            return Ok(false);
        }
    }

    Ok(true)
}

/// Get risk limits for a relationship.
pub async fn get_risk_limits(pool: &PgPool, relationship_id: Uuid) -> Result<RiskLimits> {
    let row = sqlx::query(
        r#"
        SELECT
            max_per_market_usdc::text as max_per_market_usdc,
            max_total_exposure_usdc::text as max_total_exposure_usdc,
            max_daily_loss_usdc::text as max_daily_loss_usdc,
            min_liquidity_usdc::text as min_liquidity_usdc
        FROM copy_relationships
        WHERE id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| crate::error::ExecutionEngineError::MissingField(
        format!("Relationship {} not found", relationship_id)
    ))?;

    let max_per_market_str: String = row.get("max_per_market_usdc");
    let max_total_str: String = row.get("max_total_exposure_usdc");
    let max_daily_loss_str: String = row.get("max_daily_loss_usdc");
    let min_liquidity_str: String = row.get("min_liquidity_usdc");

    Ok(RiskLimits {
        max_per_market_usdc: Decimal::from_str(&max_per_market_str)
            .unwrap_or(Decimal::ZERO),
        max_total_exposure_usdc: Decimal::from_str(&max_total_str)
            .unwrap_or(Decimal::ZERO),
        max_daily_loss_usdc: Decimal::from_str(&max_daily_loss_str)
            .unwrap_or(Decimal::ZERO),
        min_liquidity_usdc: Decimal::from_str(&min_liquidity_str)
            .unwrap_or(Decimal::ZERO),
    })
}

/// Row from positions + market_tokens for a follower's positions (raw balance, for exposure).
#[derive(Debug, Clone)]
pub struct FollowerPositionRow {
    pub token_id: String,
    pub balance_raw: String,
    pub market_id: String,
    pub decimals: i32,
}

/// Get all position rows (token_id, balance_raw, market_id, decimals) for the relationship's follower.
/// Used to build token_prices and compute exposure once per plan without re-querying per target.
pub async fn get_follower_position_rows(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<Vec<FollowerPositionRow>> {
    let wallet_addr = get_follower_wallet_address(pool, relationship_id).await?;

    let rows = sqlx::query(
        r#"
        SELECT
            p.token_id,
            p.balance::text as balance,
            mt.market_id,
            mt.decimals
        FROM positions p
        JOIN market_tokens mt ON mt.token_id = p.token_id
        WHERE p.owner_wallet_addr = $1
          AND p.balance != 0
        "#,
    )
    .bind(wallet_addr.to_lowercase())
    .fetch_all(pool)
    .await?;

    let out: Vec<FollowerPositionRow> = rows
        .into_iter()
        .map(|row| FollowerPositionRow {
            token_id: row.get("token_id"),
            balance_raw: row.get("balance"),
            market_id: row.get("market_id"),
            decimals: row.get::<i32, _>("decimals"),
        })
        .collect();

    Ok(out)
}

/// Compute (per_market_exposure, total_exposure) from position rows and token prices.
/// Same formula as get_current_exposure: exposure = abs(balance_human * price) per position.
pub fn compute_exposure_from_rows(
    rows: &[FollowerPositionRow],
    token_prices: &HashMap<String, Decimal>,
) -> (HashMap<String, Decimal>, Decimal) {
    let mut per_market: HashMap<String, Decimal> = HashMap::new();
    let mut total = Decimal::ZERO;

    for row in rows {
        let balance_raw = Decimal::from_str(&row.balance_raw).unwrap_or(Decimal::ZERO);
        let divisor = Decimal::from(10i64).powi(row.decimals as i64);
        let balance_human = balance_raw / divisor;

        let price = token_prices.get(&row.token_id).copied().unwrap_or(Decimal::ZERO);
        let exposure = balance_human.abs() * price;

        *per_market.entry(row.market_id.clone()).or_insert(Decimal::ZERO) += exposure;
        total += exposure;
    }

    (per_market, total)
}

/// Get follower wallet address for a relationship.
pub async fn get_follower_wallet_address(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<String> {
    let row = sqlx::query(
        r#"
        SELECT w.wallet_address
        FROM copy_relationships cr
        JOIN wallets w ON w.id = cr.follower_wallet_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let wallet_addr: String = row
        .ok_or_else(|| crate::error::ExecutionEngineError::MissingField(
            format!("Relationship {} not found", relationship_id)
        ))?
        .get("wallet_address");

    Ok(wallet_addr)
}

/// Calculate current exposure per market and total for a relationship.
/// Returns (per_market_exposure, total_exposure).
/// Exposure = abs(balance_human * token_price) in USDC. Position balance is stored in raw
/// token units (on-chain), so we scale by 10^-decimals from market_tokens.
pub async fn get_current_exposure(
    pool: &PgPool,
    relationship_id: Uuid,
    token_prices: &HashMap<String, Decimal>, // token_id -> price_usdc
) -> Result<(HashMap<String, Decimal>, Decimal)> {
    let wallet_addr = get_follower_wallet_address(pool, relationship_id).await?;

    let rows = sqlx::query(
        r#"
        SELECT
            p.token_id,
            p.balance::text as balance,
            mt.market_id,
            mt.decimals
        FROM positions p
        JOIN market_tokens mt ON mt.token_id = p.token_id
        WHERE p.owner_wallet_addr = $1
          AND p.balance != 0
        "#,
    )
    .bind(wallet_addr.to_lowercase())
    .fetch_all(pool)
    .await?;

    let mut per_market: HashMap<String, Decimal> = HashMap::new();
    let mut total = Decimal::ZERO;

    for row in rows {
        let token_id: String = row.get("token_id");
        let balance_str: String = row.get("balance");
        let market_id: String = row.get("market_id");
        let decimals: i32 = row.get::<i32, _>("decimals");

        let balance_raw = Decimal::from_str(&balance_str).unwrap_or(Decimal::ZERO);
        let divisor = Decimal::from(10i64).powi(decimals as i64);
        let balance_human = balance_raw / divisor;

        // Get token price, default to 0 if not found
        let price = token_prices.get(&token_id).copied().unwrap_or(Decimal::ZERO);

        // Exposure in USDC = abs(balance_human * price)
        let exposure = balance_human.abs() * price;

        // Add to per-market exposure
        *per_market.entry(market_id).or_insert(Decimal::ZERO) += exposure;

        // Add to total exposure
        total += exposure;
    }

    Ok((per_market, total))
}

/// Get daily realized PnL for a relationship from the daily_risk table.
/// This is the single source of truth for daily PnL - the daily_risk table
/// should be maintained by other services (e.g., portfolio_engine processing fills).
pub async fn get_daily_realized_pnl(
    pool: &PgPool,
    relationship_id: Uuid,
    date: NaiveDate,
) -> Result<Decimal> {
    let row = sqlx::query(
        r#"
        SELECT realized_pnl_usdc::text as realized_pnl_usdc
        FROM daily_risk
        WHERE relationship_id = $1
          AND day = $2
        "#,
    )
    .bind(relationship_id)
    .bind(date)
    .fetch_optional(pool)
    .await?;

    // If not found in daily_risk, return zero (no trades yet today)
    // The daily_risk table should be maintained by other services for consistency
    if let Some(row) = row {
        let pnl_str: String = row.get("realized_pnl_usdc");
        Ok(Decimal::from_str(&pnl_str).unwrap_or(Decimal::ZERO))
    } else {
        // No entry in daily_risk means no trades today, so PnL is zero
        Ok(Decimal::ZERO)
    }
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

    Ok(row.map(|r| r.get::<bool, _>("is_mock")).unwrap_or(false))
}

/// Get mock USDC balance for a relationship's follower wallet.
/// Returns None if not a mock account.
pub async fn get_mock_usdc_balance(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<Option<Decimal>> {
    let row = sqlx::query(
        r#"
        SELECT mb.usdc_balance::text as usdc_balance
        FROM mock_balances mb
        JOIN wallets w ON w.id = mb.wallet_id
        JOIN copy_relationships cr ON cr.follower_wallet_id = w.id
        WHERE cr.id = $1 AND w.is_mock = true
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.and_then(|r| {
        let s: String = r.get("usdc_balance");
        Decimal::from_str(&s).ok()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: These tests require a database connection.
    // They are marked as #[ignore] by default.
    // Run with: cargo test --package execution_engine -- --ignored

    fn get_direct_database_url() -> String {
        // Load .env from project root
        dotenv::dotenv().ok();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        std::env::var("DATABASE_URL_DIRECT")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL_DIRECT or DATABASE_URL must be set")
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_relationship_status_not_found() {
        let pool = sqlx::PgPool::connect(&get_direct_database_url()).await.unwrap();
        let result = get_relationship_status(&pool, Uuid::new_v4()).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_session_key_validity_not_found() {
        let pool = sqlx::PgPool::connect(&get_direct_database_url()).await.unwrap();
        let result = get_session_key_validity(&pool, Uuid::new_v4()).await;
        assert!(result.is_err());
    }
}
