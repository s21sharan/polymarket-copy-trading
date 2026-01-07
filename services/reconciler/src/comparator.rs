//! Position comparator for detecting drift between expected and actual positions.
//!
//! The comparator calculates the expected follower position based on proportional
//! scaling from the leader, then compares it against the actual on-chain position
//! to detect drift.

use rust_decimal::Decimal;
use std::collections::HashSet;

use crate::types::{CopyRelationship, DriftReport, PositionDrift, PositionWithMarket, ReconcileReason};

/// Compares expected vs actual positions and generates drift reports.
#[derive(Debug, Clone)]
pub struct PositionComparator {
    /// Ignore drift below this percentage of expected position.
    drift_threshold_percent: Decimal,
    /// Minimum absolute drift size to correct.
    min_drift_size: Decimal,
}

impl PositionComparator {
    /// Create a new position comparator with the given thresholds.
    pub fn new(drift_threshold_percent: Decimal, min_drift_size: Decimal) -> Self {
        Self {
            drift_threshold_percent,
            min_drift_size,
        }
    }

    /// Compare leader positions with follower positions and generate a drift report.
    ///
    /// # Arguments
    /// * `relationship` - The copy relationship being checked
    /// * `leader_positions` - Current leader positions (from database)
    /// * `follower_actual` - Actual follower positions (from on-chain)
    /// * `reason` - The reason for this reconciliation
    ///
    /// # Returns
    /// A `DriftReport` containing all significant drifts found.
    pub fn compare(
        &self,
        relationship: &CopyRelationship,
        leader_positions: &[PositionWithMarket],
        follower_actual: &[PositionWithMarket],
        reason: ReconcileReason,
    ) -> DriftReport {
        let mut drifts = Vec::new();

        // Calculate the scale factor: follower_allocation / leader_reference
        let scale = self.calculate_scale(relationship);

        // Collect all unique token IDs from both leader and follower positions
        let all_token_ids = self.collect_all_token_ids(leader_positions, follower_actual);

        // For each token, calculate expected position and compare with actual
        for token_id in all_token_ids {
            if let Some(drift) = self.calculate_drift_for_token(
                &token_id,
                scale,
                leader_positions,
                follower_actual,
            ) {
                // Only include significant drifts
                if self.is_significant_drift(&drift) {
                    drifts.push(drift);
                }
            }
        }

        DriftReport::new(
            relationship.id,
            relationship.leader_id,
            relationship.follower_user_id,
            relationship.follower_wallet_addr.clone(),
            drifts,
            reason,
        )
    }

    /// Calculate the scale factor for proportional position sizing.
    ///
    /// scale = follower_allocation / leader_reference_bankroll
    fn calculate_scale(&self, relationship: &CopyRelationship) -> Decimal {
        if relationship.leader_reference_usdc.is_zero() {
            return Decimal::ZERO;
        }
        relationship.allocation_usdc / relationship.leader_reference_usdc
    }

    /// Collect all unique token IDs from both position sets.
    fn collect_all_token_ids(
        &self,
        leader_positions: &[PositionWithMarket],
        follower_positions: &[PositionWithMarket],
    ) -> HashSet<String> {
        let mut token_ids = HashSet::new();

        for pos in leader_positions {
            token_ids.insert(pos.token_id.clone());
        }

        for pos in follower_positions {
            token_ids.insert(pos.token_id.clone());
        }

        token_ids
    }

    /// Calculate drift for a single token.
    ///
    /// Returns `None` if there's no position data for the token.
    fn calculate_drift_for_token(
        &self,
        token_id: &str,
        scale: Decimal,
        leader_positions: &[PositionWithMarket],
        follower_actual: &[PositionWithMarket],
    ) -> Option<PositionDrift> {
        // Find leader position for this token
        let leader_pos = leader_positions.iter().find(|p| p.token_id == token_id);

        // Find actual follower position for this token
        let follower_pos = follower_actual.iter().find(|p| p.token_id == token_id);

        // Calculate expected follower position based on leader position and scale
        let expected_position = leader_pos
            .map(|p| p.balance * scale)
            .unwrap_or(Decimal::ZERO);

        // Get actual follower position
        let actual_position = follower_pos
            .map(|p| p.balance)
            .unwrap_or(Decimal::ZERO);

        // Skip if both expected and actual are zero
        if expected_position.is_zero() && actual_position.is_zero() {
            return None;
        }

        // Get market info from whichever position exists
        let (market_id, outcome) = if let Some(lp) = leader_pos {
            (lp.market_id.clone(), lp.outcome)
        } else if let Some(fp) = follower_pos {
            (fp.market_id.clone(), fp.outcome)
        } else {
            // This shouldn't happen since we check for zero positions above
            return None;
        };

        Some(PositionDrift::new(
            token_id.to_string(),
            market_id,
            outcome,
            expected_position,
            actual_position,
        ))
    }

    /// Check if a drift is significant enough to warrant correction.
    ///
    /// A drift is significant if:
    /// 1. The absolute drift amount exceeds `min_drift_size`, AND
    /// 2. The drift percentage exceeds `drift_threshold_percent`
    fn is_significant_drift(&self, drift: &PositionDrift) -> bool {
        let abs_drift = drift.drift_amount.abs();
        let abs_percent = drift.drift_percent.abs();

        // Must exceed both thresholds
        abs_drift > self.min_drift_size && abs_percent > self.drift_threshold_percent
    }

    /// Get the drift threshold percentage.
    pub fn drift_threshold_percent(&self) -> Decimal {
        self.drift_threshold_percent
    }

    /// Get the minimum drift size.
    pub fn min_drift_size(&self) -> Decimal {
        self.min_drift_size
    }
}

impl Default for PositionComparator {
    fn default() -> Self {
        Self {
            drift_threshold_percent: Decimal::ONE, // 1%
            min_drift_size: Decimal::new(1, 1),    // 0.1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Outcome;
    use rust_decimal_macros::dec;
    use uuid::Uuid;

    // ==================== Test Helpers ====================

    fn make_comparator(threshold_pct: Decimal, min_size: Decimal) -> PositionComparator {
        PositionComparator::new(threshold_pct, min_size)
    }

    fn make_relationship(allocation: Decimal, leader_ref: Decimal) -> CopyRelationship {
        CopyRelationship {
            id: Uuid::new_v4(),
            follower_user_id: Uuid::new_v4(),
            follower_wallet_id: Uuid::new_v4(),
            follower_wallet_addr: "0xfollower".to_string(),
            leader_id: Uuid::new_v4(),
            leader_proxy_wallet_addr: "0xleader".to_string(),
            allocation_usdc: allocation,
            leader_reference_usdc: leader_ref,
        }
    }

    fn make_position(token_id: &str, balance: Decimal, market_id: &str, outcome: Outcome) -> PositionWithMarket {
        PositionWithMarket {
            owner_wallet_addr: "0xwallet".to_string(),
            token_id: token_id.to_string(),
            balance,
            last_block: Some(1000),
            market_id: market_id.to_string(),
            outcome,
        }
    }

    // ==================== Constructor Tests ====================

    #[test]
    fn test_comparator_new() {
        let comparator = PositionComparator::new(dec!(5), dec!(1));
        assert_eq!(comparator.drift_threshold_percent(), dec!(5));
        assert_eq!(comparator.min_drift_size(), dec!(1));
    }

    #[test]
    fn test_comparator_default() {
        let comparator = PositionComparator::default();
        assert_eq!(comparator.drift_threshold_percent(), dec!(1));
        assert_eq!(comparator.min_drift_size(), dec!(0.1));
    }

    // ==================== Scale Calculation Tests ====================

    #[test]
    fn test_calculate_scale_normal() {
        let comparator = PositionComparator::default();
        let relationship = make_relationship(dec!(1000), dec!(10000));
        let scale = comparator.calculate_scale(&relationship);
        assert_eq!(scale, dec!(0.1)); // 1000 / 10000 = 0.1 (10%)
    }

    #[test]
    fn test_calculate_scale_one_to_one() {
        let comparator = PositionComparator::default();
        let relationship = make_relationship(dec!(5000), dec!(5000));
        let scale = comparator.calculate_scale(&relationship);
        assert_eq!(scale, dec!(1)); // 100% scale
    }

    #[test]
    fn test_calculate_scale_zero_reference() {
        let comparator = PositionComparator::default();
        let relationship = make_relationship(dec!(1000), Decimal::ZERO);
        let scale = comparator.calculate_scale(&relationship);
        assert_eq!(scale, Decimal::ZERO);
    }

    // ==================== No Drift Tests ====================

    #[test]
    fn test_compare_no_drift_exact_match() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        let follower_actual = vec![
            make_position("token_1", dec!(10), "market_1", Outcome::Yes), // Expected: 100 * 0.1 = 10
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        assert!(!report.has_drifts());
        assert_eq!(report.drift_count(), 0);
    }

    #[test]
    fn test_compare_no_drift_empty_positions() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000));

        let report = comparator.compare(&relationship, &[], &[], ReconcileReason::PeriodicDriftCheck);

        assert!(!report.has_drifts());
    }

    // ==================== Drift Below Threshold Tests ====================

    #[test]
    fn test_compare_drift_below_percent_threshold() {
        let comparator = make_comparator(dec!(5), dec!(0.01)); // 5% threshold, tiny min size
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        // Expected: 10, Actual: 9.8 => 2% drift (below 5% threshold)
        let follower_actual = vec![
            make_position("token_1", dec!(9.8), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // 2% drift is below 5% threshold
        assert!(!report.has_drifts());
    }

    #[test]
    fn test_compare_drift_below_min_size() {
        let comparator = make_comparator(dec!(0.1), dec!(1)); // 0.1% threshold, 1.0 min size
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        // Expected: 10, Actual: 9.5 => 0.5 drift (below 1.0 min size)
        let follower_actual = vec![
            make_position("token_1", dec!(9.5), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // 0.5 drift is below 1.0 min size
        assert!(!report.has_drifts());
    }

    // ==================== Significant Drift Tests ====================

    #[test]
    fn test_compare_significant_positive_drift() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        // Expected: 10, Actual: 8 => drift of +2 (under-positioned, need to buy)
        let follower_actual = vec![
            make_position("token_1", dec!(8), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        assert!(report.has_drifts());
        assert_eq!(report.drift_count(), 1);
        assert_eq!(report.drifts[0].drift_amount, dec!(2));
        assert_eq!(report.drifts[0].expected_position, dec!(10));
        assert_eq!(report.drifts[0].actual_position, dec!(8));
        assert!(report.drifts[0].is_under_positioned());
    }

    #[test]
    fn test_compare_significant_negative_drift() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        // Expected: 10, Actual: 15 => drift of -5 (over-positioned, need to sell)
        let follower_actual = vec![
            make_position("token_1", dec!(15), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        assert!(report.has_drifts());
        assert_eq!(report.drift_count(), 1);
        assert_eq!(report.drifts[0].drift_amount, dec!(-5));
        assert!(report.drifts[0].is_over_positioned());
    }

    // ==================== New/Exited Position Tests ====================

    #[test]
    fn test_compare_new_position_leader_only() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        // Leader has position, follower doesn't
        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        let follower_actual = vec![];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        assert!(report.has_drifts());
        assert_eq!(report.drift_count(), 1);
        assert_eq!(report.drifts[0].expected_position, dec!(10));
        assert_eq!(report.drifts[0].actual_position, dec!(0));
        assert_eq!(report.drifts[0].drift_amount, dec!(10));
    }

    #[test]
    fn test_compare_exited_position_follower_still_has() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        // Leader exited, follower still has position
        let leader_positions = vec![];
        let follower_actual = vec![
            make_position("token_1", dec!(10), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        assert!(report.has_drifts());
        assert_eq!(report.drift_count(), 1);
        assert_eq!(report.drifts[0].expected_position, dec!(0));
        assert_eq!(report.drifts[0].actual_position, dec!(10));
        assert_eq!(report.drifts[0].drift_amount, dec!(-10)); // Need to sell all
    }

    // ==================== Multiple Positions Tests ====================

    #[test]
    fn test_compare_multiple_positions_mixed_drift() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
            make_position("token_2", dec!(200), "market_2", Outcome::Yes),
            make_position("token_3", dec!(50), "market_3", Outcome::No),
        ];
        let follower_actual = vec![
            make_position("token_1", dec!(10), "market_1", Outcome::Yes),  // No drift (expected 10)
            make_position("token_2", dec!(15), "market_2", Outcome::Yes),  // Under by 5 (expected 20)
            make_position("token_3", dec!(8), "market_3", Outcome::No),    // Over by 3 (expected 5)
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // token_1 has no drift, token_2 and token_3 have drift
        assert_eq!(report.drift_count(), 2);

        let token_2_drift = report.drifts.iter().find(|d| d.token_id == "token_2").unwrap();
        assert_eq!(token_2_drift.drift_amount, dec!(5)); // Need to buy 5

        let token_3_drift = report.drifts.iter().find(|d| d.token_id == "token_3").unwrap();
        assert_eq!(token_3_drift.drift_amount, dec!(-3)); // Need to sell 3
    }

    #[test]
    fn test_compare_multiple_positions_all_drifted() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
            make_position("token_2", dec!(200), "market_2", Outcome::No),
        ];
        let follower_actual = vec![
            make_position("token_1", dec!(5), "market_1", Outcome::Yes),   // Under by 5
            make_position("token_2", dec!(25), "market_2", Outcome::No),   // Over by 5
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        assert_eq!(report.drift_count(), 2);
        assert_eq!(report.buy_drifts().len(), 1);
        assert_eq!(report.sell_drifts().len(), 1);
    }

    // ==================== Edge Cases ====================

    #[test]
    fn test_compare_zero_scale() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(Decimal::ZERO, dec!(1000)); // 0% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        let follower_actual = vec![
            make_position("token_1", dec!(5), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // With 0 scale, expected is 0, so follower should sell all
        assert!(report.has_drifts());
        assert_eq!(report.drifts[0].expected_position, dec!(0));
        assert_eq!(report.drifts[0].drift_amount, dec!(-5));
    }

    #[test]
    fn test_compare_large_scale() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(10000), dec!(1000)); // 1000% scale (10x)

        let leader_positions = vec![
            make_position("token_1", dec!(10), "market_1", Outcome::Yes),
        ];
        let follower_actual = vec![
            make_position("token_1", dec!(50), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // Expected: 10 * 10 = 100, Actual: 50 => drift +50
        assert!(report.has_drifts());
        assert_eq!(report.drifts[0].expected_position, dec!(100));
        assert_eq!(report.drifts[0].drift_amount, dec!(50));
    }

    #[test]
    fn test_compare_preserves_relationship_info() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000));

        let report = comparator.compare(&relationship, &[], &[], ReconcileReason::StartupResync);

        assert_eq!(report.relationship_id, relationship.id);
        assert_eq!(report.leader_id, relationship.leader_id);
        assert_eq!(report.follower_id, relationship.follower_user_id);
        assert_eq!(report.follower_wallet_addr, relationship.follower_wallet_addr);
        assert_eq!(report.reason, ReconcileReason::StartupResync);
    }

    #[test]
    fn test_compare_different_reasons() {
        let comparator = make_comparator(dec!(1), dec!(0.1));
        let relationship = make_relationship(dec!(100), dec!(1000));

        let reasons = vec![
            ReconcileReason::PeriodicDriftCheck,
            ReconcileReason::StartupResync,
            ReconcileReason::MissedLogRecovery,
            ReconcileReason::ManualTrigger,
        ];

        for reason in reasons {
            let report = comparator.compare(&relationship, &[], &[], reason);
            assert_eq!(report.reason, reason);
        }
    }

    // ==================== Threshold Boundary Tests ====================

    #[test]
    fn test_compare_drift_at_exact_threshold_not_significant() {
        // Using > comparison, drift at exactly threshold should NOT be significant
        let comparator = make_comparator(dec!(10), dec!(1)); // 10% threshold, 1.0 min
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        // Expected: 10, Actual: 9 => drift of 1 (exactly 10% and exactly 1.0)
        let follower_actual = vec![
            make_position("token_1", dec!(9), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // At exact threshold, should NOT be significant (using > not >=)
        assert!(!report.has_drifts());
    }

    #[test]
    fn test_compare_drift_just_above_threshold() {
        let comparator = make_comparator(dec!(10), dec!(1)); // 10% threshold, 1.0 min
        let relationship = make_relationship(dec!(100), dec!(1000)); // 10% scale

        let leader_positions = vec![
            make_position("token_1", dec!(100), "market_1", Outcome::Yes),
        ];
        // Expected: 10, Actual: 8.89 => drift of 1.11 (11.1% > 10%)
        let follower_actual = vec![
            make_position("token_1", dec!(8.89), "market_1", Outcome::Yes),
        ];

        let report = comparator.compare(&relationship, &leader_positions, &follower_actual, ReconcileReason::PeriodicDriftCheck);

        // Just above threshold, should be significant
        assert!(report.has_drifts());
    }

    // ==================== is_significant_drift Tests ====================

    #[test]
    fn test_is_significant_drift_both_conditions_met() {
        let comparator = make_comparator(dec!(5), dec!(1));
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(90), // 10% drift, 10 amount
        );
        assert!(comparator.is_significant_drift(&drift));
    }

    #[test]
    fn test_is_significant_drift_percent_not_met() {
        let comparator = make_comparator(dec!(20), dec!(0.1)); // 20% threshold
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(90), // 10% drift (below 20%)
        );
        assert!(!comparator.is_significant_drift(&drift));
    }

    #[test]
    fn test_is_significant_drift_size_not_met() {
        let comparator = make_comparator(dec!(1), dec!(100)); // 100 min size
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(90), // 10 amount (below 100)
        );
        assert!(!comparator.is_significant_drift(&drift));
    }

    #[test]
    fn test_is_significant_drift_negative_drift() {
        let comparator = make_comparator(dec!(5), dec!(1));
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(120), // -20% drift, -20 amount
        );
        // Should use absolute values
        assert!(comparator.is_significant_drift(&drift));
    }
}
