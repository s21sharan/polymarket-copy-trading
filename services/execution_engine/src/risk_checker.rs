//! Risk checker for the Execution Engine service.

use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

use crate::db::{get_current_exposure, get_daily_realized_pnl, get_relationship_status, get_risk_limits, get_session_key_validity, RiskLimits};
use crate::error::Result;
use crate::redis_ops::get_book_cache;
use crate::types::BookCache;
use portfolio::{Outcome, PositionDelta};
use redis::aio::MultiplexedConnection;
use risk::{check_risk, RiskCheckContext, RiskCheckResult, RiskLimits as RiskLimitsType};

/// Check risk for a target position from a rebalance plan.
///
/// This function:
/// 1. Fetches relationship status and session key validity
/// 2. Fetches risk limits from database
/// 3. Calculates current exposure (per-market and total)
/// 4. Fetches daily realized PnL
/// 5. Gets market liquidity from book cache
/// 6. Builds risk check context and calls risk::check_risk()
pub async fn check_risk_for_target(
    db_pool: &PgPool,
    redis_conn: &mut MultiplexedConnection,
    relationship_id: Uuid,
    token_id: &str,
    market_id: &str,
    outcome: Outcome,
    desired_delta: Decimal,
    book: &BookCache,
) -> Result<RiskCheckResult> {
    // 1. Fetch relationship status
    let relationship_status = get_relationship_status(db_pool, relationship_id).await?;

    // 2. Fetch session key validity
    let session_key_valid = get_session_key_validity(db_pool, relationship_id).await?;

    // 3. Fetch risk limits
    let db_risk_limits = get_risk_limits(db_pool, relationship_id).await?;

    // 4. Calculate current exposure
    // First, we need token prices for all positions
    // For now, we'll use the current token's price from the book
    // In a full implementation, you'd fetch prices for all tokens
    let token_price = book.mid_price().ok_or_else(|| {
        crate::error::ExecutionEngineError::InvalidBookCache(
            format!("Cannot determine token price for {}", token_id)
        )
    })?;

    // Build token prices map (just this token for now)
    let mut token_prices = HashMap::new();
    token_prices.insert(token_id.to_string(), token_price);

    let (current_exposure_per_market, current_total_exposure) =
        get_current_exposure(db_pool, relationship_id, &token_prices).await?;

    // 5. Fetch daily realized PnL
    let today = Utc::now().date_naive();
    let daily_realized_pnl = get_daily_realized_pnl(db_pool, relationship_id, today).await?;

    // 6. Get market liquidity from book cache
    let market_liquidity = book.liquidity_usdc().unwrap_or(Decimal::ZERO);

    // 7. Build risk check context
    let context = RiskCheckContext {
        relationship_id,
        relationship_status,
        session_key_valid,
        current_exposure_per_market,
        current_total_exposure,
        daily_realized_pnl,
        market_liquidity,
    };

    // 8. Build risk limits
    let limits = RiskLimitsType {
        max_per_market_usdc: db_risk_limits.max_per_market_usdc,
        max_total_exposure_usdc: db_risk_limits.max_total_exposure_usdc,
        max_daily_loss_usdc: db_risk_limits.max_daily_loss_usdc,
        min_liquidity_usdc: db_risk_limits.min_liquidity_usdc,
    };

    // 9. Convert to PositionDelta
    let proposed_delta = PositionDelta {
        token_id: token_id.to_string(),
        market_id: market_id.to_string(),
        outcome,
        amount_delta: desired_delta,
    };

    // 10. Call risk check
    check_risk(&context, &limits, &proposed_delta, token_price)
        .map_err(|e| crate::error::ExecutionEngineError::RiskCheck(e))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // Note: These tests require database and Redis connections.
    // They are marked as #[ignore] by default.

    #[test]
    fn test_position_delta_conversion() {
        let delta = PositionDelta {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            amount_delta: dec!(10),
        };

        assert_eq!(delta.token_id, "token_123");
        assert_eq!(delta.amount_delta, dec!(10));
    }
}

