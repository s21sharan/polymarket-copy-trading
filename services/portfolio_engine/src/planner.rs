//! Planning logic for the Portfolio Engine.
//!
//! Wraps the `portfolio::compute_proportional_scaling` function and converts
//! between service types and portfolio crate types.

use portfolio::{compute_proportional_scaling, Position, ScalingInputs};
use rust_decimal::Decimal;

use crate::error::Result;
use crate::types::{
    CopyRelationship, LeaderDeltaV1, Outcome, PlanReason, PositionWithMarket, RebalancePlanV1,
    TargetPositionItem,
};

/// Compute a rebalance plan for a follower based on leader positions.
///
/// Returns `None` if all deltas are below min_trade_size.
pub fn compute_rebalance_plan(
    relationship: &CopyRelationship,
    leader_delta: &LeaderDeltaV1,
    leader_positions: &[PositionWithMarket],
    follower_positions: &[PositionWithMarket],
    min_trade_size: Decimal,
) -> Result<Option<RebalancePlanV1>> {
    // Convert leader positions to portfolio::Position
    let leader_pos: Vec<Position> = leader_positions
        .iter()
        .map(|p| {
            Position::new(
                portfolio::Address::ZERO, // We don't need the actual address for scaling
                p.token_id.clone(),
                p.balance,
            )
        })
        .collect();

    // Convert follower positions to portfolio::Position
    let follower_pos: Vec<Position> = follower_positions
        .iter()
        .map(|p| {
            Position::new(
                portfolio::Address::ZERO,
                p.token_id.clone(),
                p.balance,
            )
        })
        .collect();

    // Build scaling inputs
    let inputs = ScalingInputs {
        follower_allocation_usdc: relationship.allocation_usdc,
        leader_reference_usdc: relationship.leader_reference_usdc,
        leader_positions: leader_pos,
        follower_positions: follower_pos,
        min_trade_size,
    };

    // Compute proportional scaling
    let result = compute_proportional_scaling(inputs)?;

    // If no targets, return None
    if result.target_deltas.is_empty() {
        return Ok(None);
    }

    // Build market/outcome lookup from leader and follower positions
    let mut market_info: std::collections::HashMap<String, (String, Outcome)> =
        std::collections::HashMap::new();

    for p in leader_positions {
        market_info.insert(p.token_id.clone(), (p.market_id.clone(), p.outcome));
    }
    for p in follower_positions {
        market_info.insert(p.token_id.clone(), (p.market_id.clone(), p.outcome));
    }

    // Also add market info from the incoming delta
    for delta_item in &leader_delta.deltas {
        market_info.insert(
            delta_item.token_id.clone(),
            (delta_item.market_id.clone(), delta_item.outcome),
        );
    }

    // Convert deltas to TargetPositionItems
    let targets: Vec<TargetPositionItem> = result
        .target_deltas
        .iter()
        .map(|delta| {
            let (market_id, outcome) = market_info
                .get(&delta.token_id)
                .cloned()
                .unwrap_or_else(|| ("unknown".to_string(), Outcome::Other));

            // Find current follower position for this token
            let current_position = follower_positions
                .iter()
                .find(|p| p.token_id == delta.token_id)
                .map(|p| p.balance)
                .unwrap_or(Decimal::ZERO);

            // Target = current + delta
            let target_position = current_position + delta.amount_delta;

            TargetPositionItem {
                token_id: delta.token_id.clone(),
                market_id,
                outcome,
                target_position,
                current_position,
                desired_delta: delta.amount_delta,
            }
        })
        .collect();

    // Build the plan
    let source_token_id = leader_delta.deltas.first().map(|d| d.token_id.clone());
    let plan = RebalancePlanV1::new(
        relationship.id,
        relationship.leader_id,
        relationship.follower_user_id,
        result.scale,
        targets,
        PlanReason::LeaderDelta,
        Some(leader_delta.tx_hash.clone()),
        Some(leader_delta.log_index),
        source_token_id,
    );

    Ok(Some(plan))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    fn make_relationship(allocation: Decimal, reference: Decimal) -> CopyRelationship {
        CopyRelationship {
            id: Uuid::new_v4(),
            follower_user_id: Uuid::new_v4(),
            follower_wallet_id: Uuid::new_v4(),
            follower_wallet_addr: "0xfollower".to_string(),
            leader_id: Uuid::new_v4(),
            allocation_usdc: allocation,
            leader_reference_usdc: reference,
        }
    }

    fn make_leader_delta() -> LeaderDeltaV1 {
        LeaderDeltaV1 {
            schema: "LeaderDeltaV1".to_string(),
            leader_id: Uuid::new_v4(),
            leader_proxy_wallet: "0xleader".to_string(),
            block_number: 1000,
            tx_hash: "0xabc".to_string(),
            log_index: 5,
            deltas: vec![],
            observed_at_ms: 1234567890,
        }
    }

    fn make_position(token_id: &str, balance: Decimal) -> PositionWithMarket {
        PositionWithMarket {
            owner_wallet_addr: "0xwallet".to_string(),
            token_id: token_id.to_string(),
            balance,
            last_block: Some(1000),
            market_id: format!("market_{}", token_id),
            outcome: Outcome::Yes,
        }
    }

    #[test]
    fn test_compute_rebalance_plan_basic_scaling() {
        // 10% scale: follower has 100 USDC, leader has 1000 USDC reference
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        // Leader has 100 tokens
        let leader_positions = vec![make_position("token_1", dec!(100))];

        // Follower has 0 tokens (first trade)
        let follower_positions = vec![];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap();

        assert!(plan.is_some());
        let plan = plan.unwrap();

        // Should have 1 target
        assert_eq!(plan.targets.len(), 1);

        // Target should be 10% of 100 = 10
        assert_eq!(plan.targets[0].desired_delta, dec!(10));
        assert_eq!(plan.targets[0].target_position, dec!(10));
        assert_eq!(plan.targets[0].current_position, dec!(0));
    }

    #[test]
    fn test_compute_rebalance_plan_follower_has_partial_position() {
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_positions = vec![make_position("token_1", dec!(5))];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap();

        assert!(plan.is_some());
        let plan = plan.unwrap();

        // Target is 10, current is 5, delta should be 5
        assert_eq!(plan.targets[0].target_position, dec!(10));
        assert_eq!(plan.targets[0].current_position, dec!(5));
        assert_eq!(plan.targets[0].desired_delta, dec!(5));
    }

    #[test]
    fn test_compute_rebalance_plan_all_below_min_trade_size() {
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        // Leader has 1 token, follower would get 0.1 which equals min_trade_size
        let leader_positions = vec![make_position("token_1", dec!(1))];
        let follower_positions = vec![];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.2), // Min trade size higher than the 0.1 target
        )
        .unwrap();

        // Should return None since all deltas are below min_trade_size
        assert!(plan.is_none());
    }

    #[test]
    fn test_compute_rebalance_plan_leader_exited() {
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        // Leader has exited (0 tokens)
        let leader_positions = vec![];

        // Follower has 10 tokens
        let follower_positions = vec![make_position("token_1", dec!(10))];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap();

        assert!(plan.is_some());
        let plan = plan.unwrap();

        // Should sell all 10 tokens
        assert_eq!(plan.targets[0].desired_delta, dec!(-10));
        assert_eq!(plan.targets[0].target_position, dec!(0));
    }

    #[test]
    fn test_compute_rebalance_plan_uses_delta_market_info() {
        let relationship = make_relationship(dec!(100), dec!(1000));

        // Delta includes market info
        let mut delta = make_leader_delta();
        delta.deltas.push(crate::types::PositionDeltaItem {
            token_id: "token_1".to_string(),
            market_id: "special_market".to_string(),
            outcome: Outcome::No,
            amount_delta: dec!(10),
        });

        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_positions = vec![];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap()
        .unwrap();

        // Should use market info from delta
        assert_eq!(plan.targets[0].market_id, "special_market");
        assert_eq!(plan.targets[0].outcome, Outcome::No);
    }

    #[test]
    fn test_compute_rebalance_plan_zero_leader_reference() {
        // Test that zero leader reference is handled by portfolio crate
        let relationship = make_relationship(dec!(100), dec!(0));
        let delta = make_leader_delta();
        let leader_positions = vec![make_position("token_1", dec!(100))];
        let follower_positions = vec![];

        let result = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        );

        // Should return an error (division by zero)
        assert!(result.is_err());
    }

    #[test]
    fn test_compute_rebalance_plan_empty_positions() {
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        // Both leader and follower have no positions
        let leader_positions = vec![];
        let follower_positions = vec![];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap();

        // Should return None (no targets)
        assert!(plan.is_none());
    }

    #[test]
    fn test_compute_rebalance_plan_multiple_tokens() {
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        // Leader has multiple tokens
        let leader_positions = vec![
            make_position("token_1", dec!(100)),
            make_position("token_2", dec!(200)),
        ];
        let follower_positions = vec![];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap()
        .unwrap();

        // Should have 2 targets
        assert_eq!(plan.targets.len(), 2);

        // Verify scaling: 10% of 100 = 10, 10% of 200 = 20
        let target_1 = plan.targets.iter().find(|t| t.token_id == "token_1").unwrap();
        let target_2 = plan.targets.iter().find(|t| t.token_id == "token_2").unwrap();

        assert_eq!(target_1.desired_delta, dec!(10));
        assert_eq!(target_2.desired_delta, dec!(20));
    }

    #[test]
    fn test_compute_rebalance_plan_market_info_from_positions() {
        let relationship = make_relationship(dec!(100), dec!(1000));
        let delta = make_leader_delta();

        // Positions have market info
        let mut leader_pos = make_position("token_1", dec!(100));
        leader_pos.market_id = "market_from_position".to_string();
        leader_pos.outcome = Outcome::No;

        let leader_positions = vec![leader_pos];
        let follower_positions = vec![];

        let plan = compute_rebalance_plan(
            &relationship,
            &delta,
            &leader_positions,
            &follower_positions,
            dec!(0.1),
        )
        .unwrap()
        .unwrap();

        // Should use market info from position
        assert_eq!(plan.targets[0].market_id, "market_from_position");
        assert_eq!(plan.targets[0].outcome, Outcome::No);
    }
}
