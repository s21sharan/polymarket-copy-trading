//! Risk checker for the Execution Engine service.

use chrono::Utc;
use rust_decimal::Decimal;
use sqlx::PgPool;
use std::collections::HashMap;
use uuid::Uuid;

use crate::db::{get_current_exposure, get_daily_realized_pnl, get_relationship_status, get_risk_limits, get_session_key_validity, is_mock_relationship, RiskLimits};
use crate::error::Result;
use crate::types::BookCache;
use portfolio::{Outcome, PositionDelta};
use redis::aio::MultiplexedConnection;
use risk::{check_risk, RiskCheckContext, RiskCheckResult, RiskLimits as RiskLimitsType};

/// Precomputed exposure and token prices for a plan (built once per plan, reused for each target).
pub struct PrecomputedExposure<'a> {
    pub token_prices: &'a HashMap<String, Decimal>,
    pub current_exposure_per_market: &'a HashMap<String, Decimal>,
    pub current_total_exposure: Decimal,
}

/// Check risk for a target position from a rebalance plan.
///
/// When `precomputed` is `Some`, uses the provided token_prices and exposure (computed once per
/// plan) so exposure is correct for all follower positions. When `None`, falls back to building
/// a single-token price map and querying exposure (legacy; undercounts other positions).
pub async fn check_risk_for_target(
    db_pool: &PgPool,
    _redis_conn: &mut MultiplexedConnection,
    relationship_id: Uuid,
    token_id: &str,
    market_id: &str,
    outcome: Outcome,
    desired_delta: Decimal,
    book: &BookCache,
    precomputed: Option<&PrecomputedExposure<'_>>,
) -> Result<RiskCheckResult> {
    // 1. Fetch relationship status
    let relationship_status = get_relationship_status(db_pool, relationship_id).await?;

    // 2. Fetch session key validity (mock relationships always pass; they don't use real signer)
    let mut session_key_valid = get_session_key_validity(db_pool, relationship_id).await?;
    if !session_key_valid && is_mock_relationship(db_pool, relationship_id).await? {
        session_key_valid = true;
    }

    // 3. Fetch risk limits
    let db_risk_limits = get_risk_limits(db_pool, relationship_id).await?;

    // 4. Current exposure and price for this token
    let (current_exposure_per_market, current_total_exposure, token_price) = match precomputed {
        Some(p) => {
            let price = p.token_prices.get(token_id).copied().or_else(|| book.mid_price());
            let price = price.ok_or_else(|| {
                crate::error::ExecutionEngineError::InvalidBookCache(
                    format!("Cannot determine token price for {}", token_id)
                )
            })?;
            (
                p.current_exposure_per_market.clone(),
                p.current_total_exposure,
                price,
            )
        }
        None => {
            let token_price = book.mid_price().ok_or_else(|| {
                crate::error::ExecutionEngineError::InvalidBookCache(
                    format!("Cannot determine token price for {}", token_id)
                )
            })?;
            let mut token_prices = HashMap::new();
            token_prices.insert(token_id.to_string(), token_price);
            let (per_market, total) =
                get_current_exposure(db_pool, relationship_id, &token_prices).await?;
            (per_market, total, token_price)
        }
    };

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

