use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use thiserror::Error;
use uuid::Uuid;

// Re-export portfolio types used by risk checks
pub use portfolio::{Outcome, PositionDelta};

/// Relationship status enum
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum RelationshipStatus {
    Active,
    Paused,
    Stopped,
}

/// Risk check context - all the information needed to validate a trade
#[derive(Debug, Clone)]
pub struct RiskCheckContext {
    pub relationship_id: Uuid,
    pub relationship_status: RelationshipStatus,
    pub session_key_valid: bool,
    pub current_exposure_per_market: HashMap<String, Decimal>,
    pub current_total_exposure: Decimal,
    pub daily_realized_pnl: Decimal,
    pub market_liquidity: Decimal,
}

/// Risk limits - the constraints for a relationship
#[derive(Debug, Clone)]
pub struct RiskLimits {
    pub max_per_market_usdc: Decimal,
    pub max_total_exposure_usdc: Decimal,
    pub max_daily_loss_usdc: Decimal,
    pub min_liquidity_usdc: Decimal,
}

/// Result of a risk check
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RiskCheckResult {
    Approved,
    Rejected { reason: String },
}

/// Risk check errors
#[derive(Debug, Error)]
pub enum RiskError {
    #[error("Invalid relationship status: {0:?}")]
    InvalidStatus(RelationshipStatus),
    #[error("Session key invalid or expired")]
    InvalidSessionKey,
    #[error("Exposure limit exceeded: {0}")]
    ExposureLimitExceeded(String),
    #[error("Daily loss limit exceeded: {0}")]
    DailyLossExceeded(Decimal),
    #[error("Insufficient liquidity: {0}")]
    InsufficientLiquidity(Decimal),
    #[error("Invalid delta: {0}")]
    InvalidDelta(String),
}

/// Main risk check function
/// 
/// Validates a proposed position delta against risk limits and context.
/// Returns `RiskCheckResult::Approved` if the trade is safe, or `RiskCheckResult::Rejected`
/// with a reason if it violates any risk constraints.
pub fn check_risk(
    context: &RiskCheckContext,
    limits: &RiskLimits,
    proposed_delta: &PositionDelta,
    token_price_usdc: Decimal, // Token price in USDC needed to calculate exposure
) -> Result<RiskCheckResult, RiskError> {
    // Check relationship status
    if context.relationship_status != RelationshipStatus::Active {
        return Ok(RiskCheckResult::Rejected {
            reason: format!("Relationship is not active: {:?}", context.relationship_status),
        });
    }

    // Check session key
    if !context.session_key_valid {
        return Ok(RiskCheckResult::Rejected {
            reason: "Session key is invalid or expired".to_string(),
        });
    }

    // Check daily loss limit
    if context.daily_realized_pnl < -limits.max_daily_loss_usdc {
        return Ok(RiskCheckResult::Rejected {
            reason: format!(
                "Daily loss limit exceeded: {} < {}",
                context.daily_realized_pnl, -limits.max_daily_loss_usdc
            ),
        });
    }

    // Check market liquidity
    if context.market_liquidity < limits.min_liquidity_usdc {
        return Ok(RiskCheckResult::Rejected {
            reason: format!(
                "Insufficient market liquidity: {} < {}",
                context.market_liquidity, limits.min_liquidity_usdc
            ),
        });
    }

    // Check per-market exposure
    // Calculate USD value of proposed delta: abs(amount_delta) * token_price
    let proposed_exposure_usdc = proposed_delta.amount_delta.abs() * token_price_usdc;
    
    // Get current exposure for this market (defaults to 0 if not found)
    let current_market_exposure = context
        .current_exposure_per_market
        .get(&proposed_delta.market_id)
        .copied()
        .unwrap_or(Decimal::ZERO);
    
    let new_market_exposure = current_market_exposure + proposed_exposure_usdc;
    
    if new_market_exposure > limits.max_per_market_usdc {
        return Ok(RiskCheckResult::Rejected {
            reason: format!(
                "Per-market exposure limit exceeded: {} > {} for market {}",
                new_market_exposure, limits.max_per_market_usdc, proposed_delta.market_id
            ),
        });
    }
    
    // Check total exposure
    let new_total_exposure = context.current_total_exposure + proposed_exposure_usdc;
    if new_total_exposure > limits.max_total_exposure_usdc {
        return Ok(RiskCheckResult::Rejected {
            reason: format!(
                "Total exposure limit exceeded: {} > {} after adding proposed delta for market {}",
                new_total_exposure, limits.max_total_exposure_usdc, proposed_delta.market_id
            ),
        });
    }

    Ok(RiskCheckResult::Approved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_risk_check_active_relationship() {
        let context = RiskCheckContext {
            relationship_id: Uuid::new_v4(),
            relationship_status: RelationshipStatus::Active,
            session_key_valid: true,
            current_exposure_per_market: HashMap::new(),
            current_total_exposure: dec!(0),
            daily_realized_pnl: dec!(0),
            market_liquidity: dec!(1000),
        };

        let limits = RiskLimits {
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            min_liquidity_usdc: dec!(500),
        };

        let delta = PositionDelta {
            token_id: "test_token".to_string(),
            market_id: "test_market".to_string(),
            outcome: Outcome::Yes,
            amount_delta: dec!(10),
        };

        let token_price = dec!(0.5); // $0.50 per token
        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_paused_relationship() {
        let context = RiskCheckContext {
            relationship_id: Uuid::new_v4(),
            relationship_status: RelationshipStatus::Paused,
            session_key_valid: true,
            current_exposure_per_market: HashMap::new(),
            current_total_exposure: dec!(0),
            daily_realized_pnl: dec!(0),
            market_liquidity: dec!(1000),
        };

        let limits = RiskLimits {
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            min_liquidity_usdc: dec!(500),
        };

        let delta = PositionDelta {
            token_id: "test_token".to_string(),
            market_id: "test_market".to_string(),
            outcome: Outcome::Yes,
            amount_delta: dec!(10),
        };

        let token_price = dec!(0.5); // $0.50 per token
        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }
}
