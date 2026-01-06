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

    // Helper to create a default valid context
    fn default_context() -> RiskCheckContext {
        RiskCheckContext {
            relationship_id: Uuid::new_v4(),
            relationship_status: RelationshipStatus::Active,
            session_key_valid: true,
            current_exposure_per_market: HashMap::new(),
            current_total_exposure: dec!(0),
            daily_realized_pnl: dec!(0),
            market_liquidity: dec!(1000),
        }
    }

    // Helper to create default limits
    fn default_limits() -> RiskLimits {
        RiskLimits {
            max_per_market_usdc: dec!(100),
            max_total_exposure_usdc: dec!(1000),
            max_daily_loss_usdc: dec!(50),
            min_liquidity_usdc: dec!(500),
        }
    }

    // Helper to create a default delta
    fn default_delta() -> PositionDelta {
        PositionDelta {
            token_id: "test_token".to_string(),
            market_id: "test_market".to_string(),
            outcome: Outcome::Yes,
            amount_delta: dec!(10),
        }
    }

    // ==================== Relationship Status Tests ====================

    #[test]
    fn test_risk_check_active_relationship() {
        let context = default_context();
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_paused_relationship() {
        let context = RiskCheckContext {
            relationship_status: RelationshipStatus::Paused,
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("not active"));
            assert!(reason.contains("Paused"));
        }
    }

    #[test]
    fn test_risk_check_stopped_relationship() {
        let context = RiskCheckContext {
            relationship_status: RelationshipStatus::Stopped,
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("not active"));
            assert!(reason.contains("Stopped"));
        }
    }

    // ==================== Session Key Tests ====================

    #[test]
    fn test_risk_check_invalid_session_key() {
        let context = RiskCheckContext {
            session_key_valid: false,
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("Session key"));
            assert!(reason.contains("invalid") || reason.contains("expired"));
        }
    }

    // ==================== Daily Loss Limit Tests ====================

    #[test]
    fn test_risk_check_daily_loss_exceeded() {
        let context = RiskCheckContext {
            daily_realized_pnl: dec!(-100), // Lost $100, limit is $50
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("Daily loss limit"));
        }
    }

    #[test]
    fn test_risk_check_daily_loss_at_limit() {
        // Exactly at the limit should still pass (limit is -50, PnL is -50)
        let context = RiskCheckContext {
            daily_realized_pnl: dec!(-50),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_daily_loss_just_over_limit() {
        // Just over the limit should fail
        let context = RiskCheckContext {
            daily_realized_pnl: dec!(-50.01),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }

    #[test]
    fn test_risk_check_positive_pnl() {
        // Positive PnL should always pass daily loss check
        let context = RiskCheckContext {
            daily_realized_pnl: dec!(500),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    // ==================== Market Liquidity Tests ====================

    #[test]
    fn test_risk_check_insufficient_liquidity() {
        let context = RiskCheckContext {
            market_liquidity: dec!(100), // Below min of 500
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("liquidity"));
        }
    }

    #[test]
    fn test_risk_check_liquidity_at_minimum() {
        // Exactly at minimum should pass
        let context = RiskCheckContext {
            market_liquidity: dec!(500),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_liquidity_just_below_minimum() {
        let context = RiskCheckContext {
            market_liquidity: dec!(499.99),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }

    // ==================== Per-Market Exposure Tests ====================

    #[test]
    fn test_risk_check_per_market_exposure_exceeded() {
        let context = default_context();
        let limits = default_limits(); // max_per_market_usdc = 100
        let delta = PositionDelta {
            amount_delta: dec!(300), // 300 tokens * $0.5 = $150 > $100 limit
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("Per-market exposure"));
        }
    }

    #[test]
    fn test_risk_check_per_market_exposure_at_limit() {
        let context = default_context();
        let limits = default_limits(); // max_per_market_usdc = 100
        let delta = PositionDelta {
            amount_delta: dec!(200), // 200 tokens * $0.5 = $100 exactly at limit
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_per_market_exposure_with_existing() {
        // Already have $50 exposure in this market
        let mut exposure_map = HashMap::new();
        exposure_map.insert("test_market".to_string(), dec!(50));

        let context = RiskCheckContext {
            current_exposure_per_market: exposure_map,
            ..default_context()
        };
        let limits = default_limits(); // max_per_market_usdc = 100
        let delta = PositionDelta {
            amount_delta: dec!(150), // 150 tokens * $0.5 = $75, total = $125 > $100
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }

    #[test]
    fn test_risk_check_per_market_different_market_ok() {
        // Have exposure in a different market
        let mut exposure_map = HashMap::new();
        exposure_map.insert("other_market".to_string(), dec!(90));

        let context = RiskCheckContext {
            current_exposure_per_market: exposure_map,
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta(); // 10 tokens * $0.5 = $5 in test_market
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    // ==================== Total Exposure Tests ====================

    #[test]
    fn test_risk_check_total_exposure_exceeded() {
        let context = RiskCheckContext {
            current_total_exposure: dec!(980),
            ..default_context()
        };
        let limits = default_limits(); // max_total_exposure_usdc = 1000
        let delta = PositionDelta {
            amount_delta: dec!(100), // 100 tokens * $0.5 = $50, total = $1030 > $1000
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("Total exposure"));
        }
    }

    #[test]
    fn test_risk_check_total_exposure_at_limit() {
        let context = RiskCheckContext {
            current_total_exposure: dec!(950),
            ..default_context()
        };
        let limits = default_limits(); // max_total_exposure_usdc = 1000
        let delta = PositionDelta {
            amount_delta: dec!(100), // 100 tokens * $0.5 = $50, total = $1000 exactly
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_total_exposure_just_over() {
        let context = RiskCheckContext {
            current_total_exposure: dec!(950.01),
            ..default_context()
        };
        let limits = default_limits(); // max_total_exposure_usdc = 1000
        let delta = PositionDelta {
            amount_delta: dec!(100), // 100 tokens * $0.5 = $50, total = $1000.01 > $1000
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }

    // ==================== Delta Direction Tests ====================

    #[test]
    fn test_risk_check_negative_delta_sell() {
        // Selling tokens (negative delta) should still calculate exposure correctly
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            amount_delta: dec!(-10), // Selling 10 tokens
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_large_sell_exposure() {
        // Large sell should also be checked against exposure limits
        let context = default_context();
        let limits = default_limits(); // max_per_market_usdc = 100
        let delta = PositionDelta {
            amount_delta: dec!(-300), // Selling 300 tokens * $0.5 = $150 > $100
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }

    #[test]
    fn test_risk_check_zero_delta() {
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            amount_delta: dec!(0),
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    // ==================== Token Price Tests ====================

    #[test]
    fn test_risk_check_high_token_price() {
        let context = default_context();
        let limits = default_limits(); // max_per_market_usdc = 100
        let delta = PositionDelta {
            amount_delta: dec!(10), // 10 tokens * $15 = $150 > $100
            ..default_delta()
        };
        let token_price = dec!(15);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Rejected { .. }));
    }

    #[test]
    fn test_risk_check_low_token_price() {
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            amount_delta: dec!(1000), // 1000 tokens * $0.01 = $10 well under limits
            ..default_delta()
        };
        let token_price = dec!(0.01);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_zero_token_price() {
        // Edge case: zero price means zero exposure
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            amount_delta: dec!(1000000),
            ..default_delta()
        };
        let token_price = dec!(0);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    // ==================== Outcome Type Tests ====================

    #[test]
    fn test_risk_check_outcome_yes() {
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            outcome: Outcome::Yes,
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_outcome_no() {
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            outcome: Outcome::No,
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    #[test]
    fn test_risk_check_outcome_other() {
        let context = default_context();
        let limits = default_limits();
        let delta = PositionDelta {
            outcome: Outcome::Other,
            ..default_delta()
        };
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        assert!(matches!(result, RiskCheckResult::Approved));
    }

    // ==================== Multiple Failure Conditions ====================

    #[test]
    fn test_risk_check_multiple_failures_status_checked_first() {
        // When multiple conditions fail, status should be checked first
        let context = RiskCheckContext {
            relationship_status: RelationshipStatus::Paused,
            session_key_valid: false,
            daily_realized_pnl: dec!(-100),
            market_liquidity: dec!(0),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("not active"));
        } else {
            panic!("Expected rejection");
        }
    }

    #[test]
    fn test_risk_check_session_key_checked_second() {
        // Status is OK but session key is invalid
        let context = RiskCheckContext {
            relationship_status: RelationshipStatus::Active,
            session_key_valid: false,
            daily_realized_pnl: dec!(-100),
            market_liquidity: dec!(0),
            ..default_context()
        };
        let limits = default_limits();
        let delta = default_delta();
        let token_price = dec!(0.5);

        let result = check_risk(&context, &limits, &delta, token_price).unwrap();
        if let RiskCheckResult::Rejected { reason } = result {
            assert!(reason.contains("Session key"));
        } else {
            panic!("Expected rejection");
        }
    }

    // ==================== Serialization Tests ====================

    #[test]
    fn test_relationship_status_serialization() {
        let active = RelationshipStatus::Active;
        let json = serde_json::to_string(&active).unwrap();
        assert_eq!(json, "\"Active\"");

        let paused = RelationshipStatus::Paused;
        let json = serde_json::to_string(&paused).unwrap();
        assert_eq!(json, "\"Paused\"");

        let stopped = RelationshipStatus::Stopped;
        let json = serde_json::to_string(&stopped).unwrap();
        assert_eq!(json, "\"Stopped\"");
    }

    #[test]
    fn test_relationship_status_deserialization() {
        let active: RelationshipStatus = serde_json::from_str("\"Active\"").unwrap();
        assert_eq!(active, RelationshipStatus::Active);

        let paused: RelationshipStatus = serde_json::from_str("\"Paused\"").unwrap();
        assert_eq!(paused, RelationshipStatus::Paused);

        let stopped: RelationshipStatus = serde_json::from_str("\"Stopped\"").unwrap();
        assert_eq!(stopped, RelationshipStatus::Stopped);
    }

    #[test]
    fn test_risk_check_result_equality() {
        let approved1 = RiskCheckResult::Approved;
        let approved2 = RiskCheckResult::Approved;
        assert_eq!(approved1, approved2);

        let rejected1 = RiskCheckResult::Rejected { reason: "test".to_string() };
        let rejected2 = RiskCheckResult::Rejected { reason: "test".to_string() };
        assert_eq!(rejected1, rejected2);

        let rejected3 = RiskCheckResult::Rejected { reason: "different".to_string() };
        assert_ne!(rejected1, rejected3);
    }
}
