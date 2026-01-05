//! Proportional scaling algorithm for copy trading.

use std::collections::{HashMap, HashSet};

use rust_decimal::Decimal;

use crate::error::PortfolioError;
use crate::types::{Outcome, Position, PositionDelta};

/// Inputs for proportional scaling calculation.
#[derive(Debug, Clone)]
pub struct ScalingInputs {
    /// Follower's USDC allocation for copy trading.
    pub follower_allocation_usdc: Decimal,
    /// Leader's reference bankroll in USDC.
    pub leader_reference_usdc: Decimal,
    /// Current leader positions.
    pub leader_positions: Vec<Position>,
    /// Current follower positions.
    pub follower_positions: Vec<Position>,
    /// Minimum trade size (deltas below this are ignored).
    pub min_trade_size: Decimal,
}

/// Result of proportional scaling calculation.
#[derive(Debug, Clone)]
pub struct ScalingResult {
    /// Scale factor (follower_allocation / leader_reference).
    pub scale: Decimal,
    /// Target position deltas for the follower.
    pub target_deltas: Vec<PositionDelta>,
}

/// Compute proportional scaling for follower positions.
///
/// Algorithm (from PLAN.md section 8.1):
/// 1. scale = follower_allocation / leader_reference (with epsilon guard)
/// 2. For each leader position:
///    - target = scale * leader_balance
///    - current = follower_balance for same token (or 0)
///    - delta = target - current
/// 3. Clamp: never sell more than follower owns
/// 4. Filter: ignore deltas below min_trade_size
pub fn compute_proportional_scaling(
    inputs: ScalingInputs,
) -> Result<ScalingResult, PortfolioError> {
    // Guard against division by zero
    if inputs.leader_reference_usdc.is_zero() {
        return Err(PortfolioError::ScalingError(
            "leader reference USDC cannot be zero".to_string(),
        ));
    }

    // Compute scale factor
    let scale = inputs.follower_allocation_usdc / inputs.leader_reference_usdc;

    // Build a map of follower positions for quick lookup
    let follower_map: HashMap<String, Decimal> = inputs
        .follower_positions
        .iter()
        .map(|p| (p.token_id.clone(), p.balance))
        .collect();

    // Track all tokens (both leader and follower)
    let mut all_tokens: HashSet<String> = inputs
        .leader_positions
        .iter()
        .map(|p| p.token_id.clone())
        .collect();

    all_tokens.extend(
        inputs
            .follower_positions
            .iter()
            .map(|p| p.token_id.clone()),
    );

    // Build leader position map
    let leader_map: HashMap<String, Decimal> = inputs
        .leader_positions
        .iter()
        .map(|p| (p.token_id.clone(), p.balance))
        .collect();

    let mut target_deltas = Vec::new();

    for token_id in all_tokens {
        let leader_balance = leader_map.get(&token_id).copied().unwrap_or(Decimal::ZERO);

        let follower_balance = follower_map.get(&token_id).copied().unwrap_or(Decimal::ZERO);

        // Compute target position
        let target_position = scale * leader_balance;

        // Compute desired delta
        let mut desired_delta = target_position - follower_balance;

        // Clamp: cannot sell more than follower owns
        if desired_delta < -follower_balance {
            desired_delta = -follower_balance;
        }

        // Filter: ignore if below min trade size
        if desired_delta.abs() < inputs.min_trade_size {
            continue;
        }

        // TODO: Get market_id and outcome from market_tokens table
        let market_id = format!("market_{}", token_id);
        let outcome = Outcome::Other;

        target_deltas.push(PositionDelta {
            token_id,
            market_id,
            outcome,
            amount_delta: desired_delta,
        });
    }

    Ok(ScalingResult {
        scale,
        target_deltas,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::Address;
    use std::str::FromStr;

    fn make_position(token_id: &str, balance: i64) -> Position {
        Position {
            owner_wallet: Address::ZERO,
            token_id: token_id.to_string(),
            balance: Decimal::from(balance),
            last_block: Some(100),
        }
    }

    fn make_position_dec(token_id: &str, balance: &str) -> Position {
        Position {
            owner_wallet: Address::ZERO,
            token_id: token_id.to_string(),
            balance: Decimal::from_str(balance).unwrap(),
            last_block: Some(100),
        }
    }

    // ==================== ScalingInputs Tests ====================

    #[test]
    fn test_scaling_inputs_creation() {
        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![],
            follower_positions: vec![],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        assert_eq!(inputs.follower_allocation_usdc, Decimal::from(1000));
        assert!(inputs.leader_positions.is_empty());
    }

    #[test]
    fn test_scaling_result_creation() {
        let result = ScalingResult {
            scale: Decimal::from_str("0.1").unwrap(),
            target_deltas: vec![],
        };

        assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
        assert!(result.target_deltas.is_empty());
    }

    #[test]
    fn test_scaling_inputs_with_positions() {
        let leader_pos = make_position("token_1", 100);
        let follower_pos = make_position("token_1", 10);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![follower_pos],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        assert_eq!(inputs.leader_positions.len(), 1);
        assert_eq!(inputs.follower_positions.len(), 1);
    }

    // ==================== Scaling Algorithm Tests ====================

    #[test]
    fn test_scaling_basic_10_percent() {
        // Leader has 10000 USDC, follower has 1000 USDC = 10% scale
        // Leader has 100 tokens, follower should target 10 tokens
        let leader_pos = make_position("token_1", 100);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![], // Follower has no position
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.scale, Decimal::from_str("0.1").unwrap());
        assert_eq!(result.target_deltas.len(), 1);
        assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(10));
    }

    #[test]
    fn test_scaling_follower_has_partial_position() {
        // Leader: 100 tokens, Follower: 5 tokens, Scale: 10%
        // Target: 10 tokens, Delta: +5
        let leader_pos = make_position("token_1", 100);
        let follower_pos = make_position("token_1", 5);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![follower_pos],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.target_deltas.len(), 1);
        assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(5));
    }

    #[test]
    fn test_scaling_follower_over_target() {
        // Leader: 100 tokens, Follower: 15 tokens, Scale: 10%
        // Target: 10 tokens, Delta: -5 (sell)
        let leader_pos = make_position("token_1", 100);
        let follower_pos = make_position("token_1", 15);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![follower_pos],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.target_deltas.len(), 1);
        assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(-5));
        assert!(result.target_deltas[0].is_sell());
    }

    #[test]
    fn test_scaling_zero_leader_reference() {
        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::ZERO,
            leader_positions: vec![],
            follower_positions: vec![],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs);
        assert!(result.is_err());
    }

    #[test]
    fn test_scaling_below_min_trade_size_ignored() {
        // Delta would be 0.05, but min_trade_size is 0.1
        let leader_pos = make_position_dec("token_1", "0.5");

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        // Delta of 0.05 < min_trade_size of 0.1, should be ignored
        assert!(result.target_deltas.is_empty());
    }

    #[test]
    fn test_scaling_cannot_sell_more_than_owned() {
        // Leader sold all, but follower can only sell what they have
        let follower_pos = make_position("token_1", 5);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![], // Leader has no position (sold all)
            follower_positions: vec![follower_pos],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        // Follower should sell all 5, not more
        assert_eq!(result.target_deltas.len(), 1);
        assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(-5));
    }

    #[test]
    fn test_scaling_multiple_positions() {
        let leader_positions = vec![make_position("token_1", 100), make_position("token_2", 200)];

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions,
            follower_positions: vec![],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.target_deltas.len(), 2);

        let delta_1 = result
            .target_deltas
            .iter()
            .find(|d| d.token_id == "token_1")
            .unwrap();
        let delta_2 = result
            .target_deltas
            .iter()
            .find(|d| d.token_id == "token_2")
            .unwrap();

        assert_eq!(delta_1.amount_delta, Decimal::from(10)); // 100 * 0.1
        assert_eq!(delta_2.amount_delta, Decimal::from(20)); // 200 * 0.1
    }

    #[test]
    fn test_scaling_no_change_needed() {
        // Follower already at target
        let leader_pos = make_position("token_1", 100);
        let follower_pos = make_position("token_1", 10); // Exactly at target (100 * 0.1)

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![follower_pos],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        // No delta needed (delta is 0, below min_trade_size)
        assert!(result.target_deltas.is_empty());
    }

    #[test]
    fn test_scaling_50_percent() {
        let leader_pos = make_position("token_1", 100);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(5000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.scale, Decimal::from_str("0.5").unwrap());
        assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(50));
    }

    #[test]
    fn test_scaling_200_percent() {
        // Follower has more capital than leader
        let leader_pos = make_position("token_1", 100);

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(20000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions: vec![leader_pos],
            follower_positions: vec![],
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.scale, Decimal::from(2));
        assert_eq!(result.target_deltas[0].amount_delta, Decimal::from(200));
    }

    #[test]
    fn test_scaling_mixed_buy_sell() {
        // Leader has token_1 but not token_2
        // Follower has token_2 but not token_1
        let leader_positions = vec![make_position("token_1", 100)];
        let follower_positions = vec![make_position("token_2", 20)];

        let inputs = ScalingInputs {
            follower_allocation_usdc: Decimal::from(1000),
            leader_reference_usdc: Decimal::from(10000),
            leader_positions,
            follower_positions,
            min_trade_size: Decimal::from_str("0.1").unwrap(),
        };

        let result = compute_proportional_scaling(inputs).unwrap();

        assert_eq!(result.target_deltas.len(), 2);

        let buy = result
            .target_deltas
            .iter()
            .find(|d| d.token_id == "token_1")
            .unwrap();
        let sell = result
            .target_deltas
            .iter()
            .find(|d| d.token_id == "token_2")
            .unwrap();

        assert!(buy.is_buy());
        assert_eq!(buy.amount_delta, Decimal::from(10));

        assert!(sell.is_sell());
        assert_eq!(sell.amount_delta, Decimal::from(-20));
    }
}
