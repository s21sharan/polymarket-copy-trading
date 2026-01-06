//! Types for the Reconciler service.

use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ============================================================================
// Outcome Type (matches portfolio_engine)
// ============================================================================

/// Outcome type for positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Outcome {
    Yes,
    No,
    Other,
}

impl From<portfolio::Outcome> for Outcome {
    fn from(o: portfolio::Outcome) -> Self {
        match o {
            portfolio::Outcome::Yes => Outcome::Yes,
            portfolio::Outcome::No => Outcome::No,
            portfolio::Outcome::Other => Outcome::Other,
        }
    }
}

impl From<Outcome> for portfolio::Outcome {
    fn from(o: Outcome) -> Self {
        match o {
            Outcome::Yes => portfolio::Outcome::Yes,
            Outcome::No => portfolio::Outcome::No,
            Outcome::Other => portfolio::Outcome::Other,
        }
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Outcome::Yes => write!(f, "YES"),
            Outcome::No => write!(f, "NO"),
            Outcome::Other => write!(f, "OTHER"),
        }
    }
}

// ============================================================================
// Drift Types
// ============================================================================

/// Reason for triggering a reconciliation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReconcileReason {
    /// Periodic drift check.
    PeriodicDriftCheck,
    /// Startup resync.
    StartupResync,
    /// Missed log recovery (catchup).
    MissedLogRecovery,
    /// Manual trigger via API.
    ManualTrigger,
}

impl std::fmt::Display for ReconcileReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReconcileReason::PeriodicDriftCheck => write!(f, "periodic_drift_check"),
            ReconcileReason::StartupResync => write!(f, "startup_resync"),
            ReconcileReason::MissedLogRecovery => write!(f, "missed_log_recovery"),
            ReconcileReason::ManualTrigger => write!(f, "manual_trigger"),
        }
    }
}

/// A single position drift detected during reconciliation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDrift {
    /// Token ID (Polymarket token identifier).
    pub token_id: String,

    /// Market ID this token belongs to.
    pub market_id: String,

    /// Outcome type (YES/NO/OTHER).
    pub outcome: Outcome,

    /// Expected position (based on proportional scaling).
    #[serde(with = "rust_decimal::serde::str")]
    pub expected_position: Decimal,

    /// Actual on-chain position.
    #[serde(with = "rust_decimal::serde::str")]
    pub actual_position: Decimal,

    /// Drift amount (expected - actual). Positive = need to buy, negative = need to sell.
    #[serde(with = "rust_decimal::serde::str")]
    pub drift_amount: Decimal,

    /// Drift as percentage of expected position.
    #[serde(with = "rust_decimal::serde::str")]
    pub drift_percent: Decimal,
}

impl PositionDrift {
    /// Create a new position drift.
    pub fn new(
        token_id: String,
        market_id: String,
        outcome: Outcome,
        expected_position: Decimal,
        actual_position: Decimal,
    ) -> Self {
        let drift_amount = expected_position - actual_position;
        let drift_percent = if expected_position.is_zero() {
            if actual_position.is_zero() {
                Decimal::ZERO
            } else {
                // If expected is 0 but actual is not, drift is 100% (or -100%)
                Decimal::from(-100)
            }
        } else {
            (drift_amount / expected_position) * Decimal::from(100)
        };

        Self {
            token_id,
            market_id,
            outcome,
            expected_position,
            actual_position,
            drift_amount,
            drift_percent,
        }
    }

    /// Check if this drift represents under-positioning (need to buy).
    pub fn is_under_positioned(&self) -> bool {
        self.drift_amount > Decimal::ZERO
    }

    /// Check if this drift represents over-positioning (need to sell).
    pub fn is_over_positioned(&self) -> bool {
        self.drift_amount < Decimal::ZERO
    }
}

/// Report of all drifts detected for a single copy relationship.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriftReport {
    /// Copy relationship ID.
    pub relationship_id: Uuid,

    /// Leader ID.
    pub leader_id: Uuid,

    /// Follower user ID.
    pub follower_id: Uuid,

    /// Follower wallet address.
    pub follower_wallet_addr: String,

    /// All detected position drifts.
    pub drifts: Vec<PositionDrift>,

    /// Reason for this reconciliation run.
    pub reason: ReconcileReason,

    /// When this report was computed.
    pub computed_at: DateTime<Utc>,
}

impl DriftReport {
    /// Create a new drift report.
    pub fn new(
        relationship_id: Uuid,
        leader_id: Uuid,
        follower_id: Uuid,
        follower_wallet_addr: String,
        drifts: Vec<PositionDrift>,
        reason: ReconcileReason,
    ) -> Self {
        Self {
            relationship_id,
            leader_id,
            follower_id,
            follower_wallet_addr,
            drifts,
            reason,
            computed_at: Utc::now(),
        }
    }

    /// Check if there are any significant drifts.
    pub fn has_drifts(&self) -> bool {
        !self.drifts.is_empty()
    }

    /// Get the total number of drifts.
    pub fn drift_count(&self) -> usize {
        self.drifts.len()
    }

    /// Get drifts that require buying (under-positioned).
    pub fn buy_drifts(&self) -> Vec<&PositionDrift> {
        self.drifts.iter().filter(|d| d.is_under_positioned()).collect()
    }

    /// Get drifts that require selling (over-positioned).
    pub fn sell_drifts(&self) -> Vec<&PositionDrift> {
        self.drifts.iter().filter(|d| d.is_over_positioned()).collect()
    }
}

// ============================================================================
// Reconcile Run Report
// ============================================================================

/// Summary of a reconciliation run across multiple relationships.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileReport {
    /// Number of relationships checked.
    pub checked_relationships: usize,

    /// Number of relationships with drifts found.
    pub drifts_found: usize,

    /// Number of rebalance plans emitted.
    pub plans_emitted: usize,

    /// Errors encountered during reconciliation.
    pub errors: Vec<ReconcileRunError>,

    /// Duration of the reconciliation run in milliseconds.
    pub duration_ms: u64,

    /// Reason for this reconciliation run.
    pub reason: ReconcileReason,

    /// When this run started.
    pub started_at: DateTime<Utc>,

    /// When this run completed.
    pub completed_at: DateTime<Utc>,
}

impl ReconcileReport {
    /// Create a new reconcile report builder.
    pub fn builder(reason: ReconcileReason) -> ReconcileReportBuilder {
        ReconcileReportBuilder::new(reason)
    }
}

/// Builder for ReconcileReport.
pub struct ReconcileReportBuilder {
    reason: ReconcileReason,
    started_at: DateTime<Utc>,
    checked_relationships: usize,
    drifts_found: usize,
    plans_emitted: usize,
    errors: Vec<ReconcileRunError>,
}

impl ReconcileReportBuilder {
    pub fn new(reason: ReconcileReason) -> Self {
        Self {
            reason,
            started_at: Utc::now(),
            checked_relationships: 0,
            drifts_found: 0,
            plans_emitted: 0,
            errors: Vec::new(),
        }
    }

    pub fn increment_checked(&mut self) {
        self.checked_relationships += 1;
    }

    pub fn increment_drifts(&mut self) {
        self.drifts_found += 1;
    }

    pub fn increment_plans(&mut self) {
        self.plans_emitted += 1;
    }

    pub fn add_error(&mut self, relationship_id: Uuid, error: String) {
        self.errors.push(ReconcileRunError {
            relationship_id,
            error,
        });
    }

    pub fn build(self) -> ReconcileReport {
        let completed_at = Utc::now();
        let duration_ms = (completed_at - self.started_at).num_milliseconds() as u64;

        ReconcileReport {
            checked_relationships: self.checked_relationships,
            drifts_found: self.drifts_found,
            plans_emitted: self.plans_emitted,
            errors: self.errors,
            duration_ms,
            reason: self.reason,
            started_at: self.started_at,
            completed_at,
        }
    }
}

/// Error encountered during a reconcile run for a specific relationship.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileRunError {
    /// Relationship that had the error.
    pub relationship_id: Uuid,

    /// Error message.
    pub error: String,
}

// ============================================================================
// Block Gap Types (for catchup)
// ============================================================================

/// Represents a gap in block processing for a leader.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockGap {
    /// Leader ID.
    pub leader_id: Uuid,

    /// Last processed block number.
    pub last_processed: u64,

    /// Current block number on chain.
    pub current_block: u64,

    /// Gap size (current - last_processed).
    pub gap: u64,
}

impl BlockGap {
    /// Create a new block gap.
    pub fn new(leader_id: Uuid, last_processed: u64, current_block: u64) -> Self {
        Self {
            leader_id,
            last_processed,
            current_block,
            gap: current_block.saturating_sub(last_processed),
        }
    }

    /// Check if there's actually a gap.
    pub fn has_gap(&self) -> bool {
        self.gap > 0
    }
}

/// Report of a catchup run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatchupReport {
    /// Number of leaders checked.
    pub leaders_checked: usize,

    /// Number of gaps found.
    pub gaps_found: usize,

    /// Number of events recovered.
    pub events_recovered: usize,

    /// Total blocks scanned.
    pub blocks_scanned: u64,

    /// Duration in milliseconds.
    pub duration_ms: u64,
}

// ============================================================================
// Database Record Types
// ============================================================================

/// Copy relationship record from the database.
#[derive(Debug, Clone)]
pub struct CopyRelationship {
    /// Relationship ID.
    pub id: Uuid,

    /// Follower user ID.
    pub follower_user_id: Uuid,

    /// Follower wallet ID.
    pub follower_wallet_id: Uuid,

    /// Follower wallet address (checksummed).
    pub follower_wallet_addr: String,

    /// Leader ID.
    pub leader_id: Uuid,

    /// Leader proxy wallet address.
    pub leader_proxy_wallet_addr: String,

    /// Follower's USDC allocation.
    pub allocation_usdc: Decimal,

    /// Leader's reference bankroll.
    pub leader_reference_usdc: Decimal,
}

/// Position record with market info.
#[derive(Debug, Clone)]
pub struct PositionWithMarket {
    /// Owner wallet address.
    pub owner_wallet_addr: String,

    /// Token ID.
    pub token_id: String,

    /// Current balance.
    pub balance: Decimal,

    /// Last block updated.
    pub last_block: Option<i64>,

    /// Market ID.
    pub market_id: String,

    /// Outcome type.
    pub outcome: Outcome,
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== Outcome Tests ====================

    #[test]
    fn test_outcome_serialization() {
        assert_eq!(serde_json::to_string(&Outcome::Yes).unwrap(), "\"YES\"");
        assert_eq!(serde_json::to_string(&Outcome::No).unwrap(), "\"NO\"");
        assert_eq!(serde_json::to_string(&Outcome::Other).unwrap(), "\"OTHER\"");
    }

    #[test]
    fn test_outcome_deserialization() {
        assert_eq!(serde_json::from_str::<Outcome>("\"YES\"").unwrap(), Outcome::Yes);
        assert_eq!(serde_json::from_str::<Outcome>("\"NO\"").unwrap(), Outcome::No);
        assert_eq!(serde_json::from_str::<Outcome>("\"OTHER\"").unwrap(), Outcome::Other);
    }

    #[test]
    fn test_outcome_display() {
        assert_eq!(Outcome::Yes.to_string(), "YES");
        assert_eq!(Outcome::No.to_string(), "NO");
        assert_eq!(Outcome::Other.to_string(), "OTHER");
    }

    #[test]
    fn test_outcome_from_portfolio() {
        assert_eq!(Outcome::from(portfolio::Outcome::Yes), Outcome::Yes);
        assert_eq!(Outcome::from(portfolio::Outcome::No), Outcome::No);
        assert_eq!(Outcome::from(portfolio::Outcome::Other), Outcome::Other);
    }

    #[test]
    fn test_outcome_to_portfolio() {
        assert_eq!(portfolio::Outcome::from(Outcome::Yes), portfolio::Outcome::Yes);
        assert_eq!(portfolio::Outcome::from(Outcome::No), portfolio::Outcome::No);
        assert_eq!(portfolio::Outcome::from(Outcome::Other), portfolio::Outcome::Other);
    }

    // ==================== ReconcileReason Tests ====================

    #[test]
    fn test_reconcile_reason_serialization() {
        assert_eq!(
            serde_json::to_string(&ReconcileReason::PeriodicDriftCheck).unwrap(),
            "\"periodic_drift_check\""
        );
        assert_eq!(
            serde_json::to_string(&ReconcileReason::StartupResync).unwrap(),
            "\"startup_resync\""
        );
        assert_eq!(
            serde_json::to_string(&ReconcileReason::MissedLogRecovery).unwrap(),
            "\"missed_log_recovery\""
        );
        assert_eq!(
            serde_json::to_string(&ReconcileReason::ManualTrigger).unwrap(),
            "\"manual_trigger\""
        );
    }

    #[test]
    fn test_reconcile_reason_display() {
        assert_eq!(ReconcileReason::PeriodicDriftCheck.to_string(), "periodic_drift_check");
        assert_eq!(ReconcileReason::StartupResync.to_string(), "startup_resync");
        assert_eq!(ReconcileReason::MissedLogRecovery.to_string(), "missed_log_recovery");
        assert_eq!(ReconcileReason::ManualTrigger.to_string(), "manual_trigger");
    }

    // ==================== PositionDrift Tests ====================

    #[test]
    fn test_position_drift_new_under_positioned() {
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),  // expected
            dec!(90),   // actual
        );

        assert_eq!(drift.drift_amount, dec!(10));
        assert_eq!(drift.drift_percent, dec!(10));
        assert!(drift.is_under_positioned());
        assert!(!drift.is_over_positioned());
    }

    #[test]
    fn test_position_drift_new_over_positioned() {
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),  // expected
            dec!(110),  // actual
        );

        assert_eq!(drift.drift_amount, dec!(-10));
        assert_eq!(drift.drift_percent, dec!(-10));
        assert!(!drift.is_under_positioned());
        assert!(drift.is_over_positioned());
    }

    #[test]
    fn test_position_drift_no_drift() {
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(100),
        );

        assert_eq!(drift.drift_amount, dec!(0));
        assert_eq!(drift.drift_percent, dec!(0));
        assert!(!drift.is_under_positioned());
        assert!(!drift.is_over_positioned());
    }

    #[test]
    fn test_position_drift_zero_expected() {
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(0),   // expected is 0
            dec!(10),  // but has 10
        );

        assert_eq!(drift.drift_amount, dec!(-10));
        assert_eq!(drift.drift_percent, dec!(-100));
    }

    #[test]
    fn test_position_drift_both_zero() {
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(0),
            dec!(0),
        );

        assert_eq!(drift.drift_amount, dec!(0));
        assert_eq!(drift.drift_percent, dec!(0));
    }

    #[test]
    fn test_position_drift_serialization() {
        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(95),
        );

        let json = serde_json::to_string(&drift).unwrap();
        assert!(json.contains("\"token_id\":\"token_1\""));
        assert!(json.contains("\"drift_amount\":\"5\""));
        assert!(json.contains("\"outcome\":\"YES\""));

        // Round-trip
        let parsed: PositionDrift = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.token_id, drift.token_id);
        assert_eq!(parsed.drift_amount, drift.drift_amount);
    }

    // ==================== DriftReport Tests ====================

    #[test]
    fn test_drift_report_new() {
        let report = DriftReport::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "0xfollower".to_string(),
            vec![],
            ReconcileReason::PeriodicDriftCheck,
        );

        assert!(!report.has_drifts());
        assert_eq!(report.drift_count(), 0);
    }

    #[test]
    fn test_drift_report_with_drifts() {
        let drift1 = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100),
            dec!(90),  // Under-positioned
        );
        let drift2 = PositionDrift::new(
            "token_2".to_string(),
            "market_2".to_string(),
            Outcome::No,
            dec!(50),
            dec!(60),  // Over-positioned
        );

        let report = DriftReport::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "0xfollower".to_string(),
            vec![drift1, drift2],
            ReconcileReason::PeriodicDriftCheck,
        );

        assert!(report.has_drifts());
        assert_eq!(report.drift_count(), 2);
        assert_eq!(report.buy_drifts().len(), 1);
        assert_eq!(report.sell_drifts().len(), 1);
    }

    #[test]
    fn test_drift_report_serialization() {
        let report = DriftReport::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            "0xfollower".to_string(),
            vec![PositionDrift::new(
                "token_1".to_string(),
                "market_1".to_string(),
                Outcome::Yes,
                dec!(100),
                dec!(95),
            )],
            ReconcileReason::StartupResync,
        );

        let json = serde_json::to_string(&report).unwrap();
        let parsed: DriftReport = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.drifts.len(), 1);
        assert_eq!(parsed.reason, ReconcileReason::StartupResync);
    }

    // ==================== ReconcileReport Tests ====================

    #[test]
    fn test_reconcile_report_builder() {
        let mut builder = ReconcileReport::builder(ReconcileReason::PeriodicDriftCheck);

        builder.increment_checked();
        builder.increment_checked();
        builder.increment_drifts();
        builder.increment_plans();
        builder.add_error(Uuid::nil(), "test error".to_string());

        let report = builder.build();

        assert_eq!(report.checked_relationships, 2);
        assert_eq!(report.drifts_found, 1);
        assert_eq!(report.plans_emitted, 1);
        assert_eq!(report.errors.len(), 1);
        assert_eq!(report.reason, ReconcileReason::PeriodicDriftCheck);
        // duration_ms is u64, so we just verify the report was built correctly
        // (no need to check >= 0 as u64 is always non-negative)
    }

    // ==================== BlockGap Tests ====================

    #[test]
    fn test_block_gap_new() {
        let gap = BlockGap::new(Uuid::new_v4(), 1000, 1500);

        assert_eq!(gap.last_processed, 1000);
        assert_eq!(gap.current_block, 1500);
        assert_eq!(gap.gap, 500);
        assert!(gap.has_gap());
    }

    #[test]
    fn test_block_gap_no_gap() {
        let gap = BlockGap::new(Uuid::new_v4(), 1500, 1500);

        assert_eq!(gap.gap, 0);
        assert!(!gap.has_gap());
    }

    #[test]
    fn test_block_gap_current_behind() {
        // Edge case: current block is behind last processed (shouldn't happen but handle it)
        let gap = BlockGap::new(Uuid::new_v4(), 1500, 1000);

        assert_eq!(gap.gap, 0);  // saturating_sub prevents underflow
        assert!(!gap.has_gap());
    }

    #[test]
    fn test_block_gap_serialization() {
        let gap = BlockGap::new(Uuid::nil(), 1000, 1500);

        let json = serde_json::to_string(&gap).unwrap();
        let parsed: BlockGap = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.gap, 500);
    }
}
