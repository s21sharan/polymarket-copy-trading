//! Message types for the Portfolio Engine service.

use chrono::Utc;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ============================================================================
// LeaderDeltaV1 - Consumed from chain_watcher
// ============================================================================

/// Outcome type for position deltas.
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

/// A single position delta within a leader delta message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDeltaItem {
    /// Token ID (Polymarket token identifier).
    pub token_id: String,

    /// Market ID this token belongs to.
    pub market_id: String,

    /// Outcome type (YES/NO/OTHER).
    pub outcome: Outcome,

    /// Amount change (positive = buy, negative = sell).
    #[serde(with = "rust_decimal::serde::str")]
    pub amount_delta: Decimal,
}

/// Leader delta message consumed from chain_watcher.
/// Stream: `leader.delta.v1`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LeaderDeltaV1 {
    /// Schema identifier, always "LeaderDeltaV1".
    pub schema: String,

    /// Leader's unique ID from the database.
    pub leader_id: Uuid,

    /// Leader's proxy wallet address (0x-prefixed).
    pub leader_proxy_wallet: String,

    /// Block number where the transfer occurred.
    pub block_number: u64,

    /// Transaction hash (0x-prefixed).
    pub tx_hash: String,

    /// Log index within the transaction.
    pub log_index: u64,

    /// Position changes for this event.
    pub deltas: Vec<PositionDeltaItem>,

    /// Observation timestamp in milliseconds since Unix epoch.
    pub observed_at_ms: i64,
}

impl LeaderDeltaV1 {
    /// Get the idempotency key for this delta.
    pub fn idempotency_key(&self) -> String {
        format!("{}:{}", self.tx_hash, self.log_index)
    }
}

// ============================================================================
// RebalancePlanV1 - Emitted to execution_engine
// ============================================================================

/// Reason for creating a rebalance plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanReason {
    /// Triggered by a leader position change.
    LeaderDelta,
    /// Triggered by drift correction.
    DriftCorrection,
    /// Triggered by manual rebalance request.
    ManualRebalance,
    /// Triggered by startup resync.
    StartupResync,
}

impl std::fmt::Display for PlanReason {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanReason::LeaderDelta => write!(f, "leader_delta"),
            PlanReason::DriftCorrection => write!(f, "drift_correction"),
            PlanReason::ManualRebalance => write!(f, "manual_rebalance"),
            PlanReason::StartupResync => write!(f, "startup_resync"),
        }
    }
}

/// A single target position within a rebalance plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetPositionItem {
    /// Token ID (Polymarket token identifier).
    pub token_id: String,

    /// Market ID this token belongs to.
    pub market_id: String,

    /// Outcome type.
    pub outcome: Outcome,

    /// Target position after rebalance.
    #[serde(with = "rust_decimal::serde::str")]
    pub target_position: Decimal,

    /// Current follower position.
    #[serde(with = "rust_decimal::serde::str")]
    pub current_position: Decimal,

    /// Desired delta (target - current).
    #[serde(with = "rust_decimal::serde::str")]
    pub desired_delta: Decimal,
}

/// Rebalance plan message emitted to execution engine.
/// Stream: `portfolio.rebalance_plan.v1`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RebalancePlanV1 {
    /// Schema identifier, always "RebalancePlanV1".
    pub schema: String,

    /// Unique plan ID.
    pub plan_id: Uuid,

    /// Copy relationship ID.
    pub relationship_id: Uuid,

    /// Leader ID.
    pub leader_id: Uuid,

    /// Follower user ID.
    pub follower_id: Uuid,

    /// Scale factor (follower_allocation / leader_reference).
    #[serde(with = "rust_decimal::serde::str")]
    pub scale: Decimal,

    /// Target positions to achieve.
    pub targets: Vec<TargetPositionItem>,

    /// Reason for this plan.
    pub reason: PlanReason,

    /// Source transaction hash (for tracking).
    pub source_tx_hash: Option<String>,

    /// Source log index (for tracking).
    pub source_log_index: Option<u64>,

    /// Plan creation timestamp in milliseconds.
    pub created_at_ms: i64,
}

impl RebalancePlanV1 {
    /// Create a new RebalancePlanV1.
    pub fn new(
        relationship_id: Uuid,
        leader_id: Uuid,
        follower_id: Uuid,
        scale: Decimal,
        targets: Vec<TargetPositionItem>,
        reason: PlanReason,
        source_tx_hash: Option<String>,
        source_log_index: Option<u64>,
    ) -> Self {
        Self {
            schema: "RebalancePlanV1".to_string(),
            plan_id: Uuid::new_v4(),
            relationship_id,
            leader_id,
            follower_id,
            scale,
            targets,
            reason,
            source_tx_hash,
            source_log_index,
            created_at_ms: Utc::now().timestamp_millis(),
        }
    }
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

    /// Follower wallet address.
    pub follower_wallet_addr: String,

    /// Leader ID.
    pub leader_id: Uuid,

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

    #[test]
    fn test_outcome_serialization() {
        assert_eq!(serde_json::to_string(&Outcome::Yes).unwrap(), "\"YES\"");
        assert_eq!(serde_json::to_string(&Outcome::No).unwrap(), "\"NO\"");
        assert_eq!(serde_json::to_string(&Outcome::Other).unwrap(), "\"OTHER\"");
    }

    #[test]
    fn test_outcome_deserialization() {
        assert_eq!(
            serde_json::from_str::<Outcome>("\"YES\"").unwrap(),
            Outcome::Yes
        );
        assert_eq!(
            serde_json::from_str::<Outcome>("\"NO\"").unwrap(),
            Outcome::No
        );
    }

    #[test]
    fn test_plan_reason_serialization() {
        assert_eq!(
            serde_json::to_string(&PlanReason::LeaderDelta).unwrap(),
            "\"leader_delta\""
        );
        assert_eq!(
            serde_json::to_string(&PlanReason::DriftCorrection).unwrap(),
            "\"drift_correction\""
        );
    }

    #[test]
    fn test_leader_delta_v1_idempotency_key() {
        let delta = LeaderDeltaV1 {
            schema: "LeaderDeltaV1".to_string(),
            leader_id: Uuid::new_v4(),
            leader_proxy_wallet: "0x123".to_string(),
            block_number: 1000,
            tx_hash: "0xabc".to_string(),
            log_index: 5,
            deltas: vec![],
            observed_at_ms: 1234567890,
        };
        assert_eq!(delta.idempotency_key(), "0xabc:5");
    }

    #[test]
    fn test_rebalance_plan_v1_new() {
        let plan = RebalancePlanV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            dec!(0.5),
            vec![],
            PlanReason::LeaderDelta,
            Some("0xabc".to_string()),
            Some(5),
        );
        assert_eq!(plan.schema, "RebalancePlanV1");
        assert_eq!(plan.scale, dec!(0.5));
        assert!(plan.created_at_ms > 0);
    }

    #[test]
    fn test_target_position_item_serialization() {
        let target = TargetPositionItem {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            target_position: dec!(100.5),
            current_position: dec!(50.0),
            desired_delta: dec!(50.5),
        };

        let json = serde_json::to_string(&target).unwrap();
        assert!(json.contains("\"target_position\":\"100.5\""));
        assert!(json.contains("\"desired_delta\":\"50.5\""));
    }

    #[test]
    fn test_rebalance_plan_v1_full_serialization() {
        let plan = RebalancePlanV1::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            dec!(0.37),
            vec![TargetPositionItem {
                token_id: "pm_token_987".to_string(),
                market_id: "mkt_555".to_string(),
                outcome: Outcome::Yes,
                target_position: dec!(4.625),
                current_position: dec!(3.1),
                desired_delta: dec!(1.525),
            }],
            PlanReason::LeaderDelta,
            Some("0x123".to_string()),
            Some(42),
        );

        let json = serde_json::to_string_pretty(&plan).unwrap();
        assert!(json.contains("\"schema\": \"RebalancePlanV1\""));
        assert!(json.contains("\"scale\": \"0.37\""));
        assert!(json.contains("\"reason\": \"leader_delta\""));
    }
}
