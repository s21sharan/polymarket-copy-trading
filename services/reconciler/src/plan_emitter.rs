//! Plan emitter for publishing rebalance plans to Redis streams.
//!
//! Converts drift reports to RebalancePlanV1 messages and emits them
//! to the portfolio.rebalance_plan.v1 stream for the execution engine.

use chrono::Utc;
use redis::aio::MultiplexedConnection;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use tracing::{debug, info};
use uuid::Uuid;

use crate::error::{ReconcilerError, Result};
use crate::types::{CopyRelationship, DriftReport, Outcome, ReconcileReason};

/// Redis stream for rebalance plans (same as portfolio_engine).
pub const REBALANCE_PLAN_STREAM: &str = "portfolio.rebalance_plan.v1";

/// Consumer group for downstream consumption.
pub const DOWNSTREAM_CONSUMER_GROUP: &str = "execution_engine_cg";

// ============================================================================
// RebalancePlanV1 Message Types (compatible with portfolio_engine)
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

impl From<ReconcileReason> for PlanReason {
    fn from(reason: ReconcileReason) -> Self {
        match reason {
            ReconcileReason::PeriodicDriftCheck => PlanReason::DriftCorrection,
            ReconcileReason::StartupResync => PlanReason::StartupResync,
            ReconcileReason::MissedLogRecovery => PlanReason::DriftCorrection,
            ReconcileReason::ManualTrigger => PlanReason::ManualRebalance,
        }
    }
}

/// Outcome type for serialization (compatible with portfolio_engine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OutcomeV1 {
    Yes,
    No,
    Other,
}

impl From<Outcome> for OutcomeV1 {
    fn from(o: Outcome) -> Self {
        match o {
            Outcome::Yes => OutcomeV1::Yes,
            Outcome::No => OutcomeV1::No,
            Outcome::Other => OutcomeV1::Other,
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
    pub outcome: OutcomeV1,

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

    /// Source token ID (for Data API dedup when log_index not available).
    pub source_token_id: Option<String>,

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
            source_tx_hash: None,
            source_log_index: None,
            source_token_id: None,
            created_at_ms: Utc::now().timestamp_millis(),
        }
    }
}

// ============================================================================
// PlanEmitter
// ============================================================================

/// Emits rebalance plans to Redis streams.
pub struct PlanEmitter {
    conn: MultiplexedConnection,
    stream_name: String,
}

impl PlanEmitter {
    /// Create a new plan emitter.
    pub fn new(conn: MultiplexedConnection) -> Self {
        Self {
            conn,
            stream_name: REBALANCE_PLAN_STREAM.to_string(),
        }
    }

    /// Create with a custom stream name (for testing).
    pub fn with_stream_name(conn: MultiplexedConnection, stream_name: String) -> Self {
        Self { conn, stream_name }
    }

    /// Ensure the downstream consumer group exists.
    pub async fn ensure_consumer_group(&mut self) -> Result<()> {
        let result: redis::RedisResult<()> = redis::cmd("XGROUP")
            .arg("CREATE")
            .arg(&self.stream_name)
            .arg(DOWNSTREAM_CONSUMER_GROUP)
            .arg("0")
            .arg("MKSTREAM")
            .query_async(&mut self.conn)
            .await;

        match result {
            Ok(()) => {
                info!(
                    stream = %self.stream_name,
                    group = DOWNSTREAM_CONSUMER_GROUP,
                    "Created consumer group"
                );
            }
            Err(e) => {
                if e.to_string().contains("BUSYGROUP") {
                    debug!(
                        stream = %self.stream_name,
                        group = DOWNSTREAM_CONSUMER_GROUP,
                        "Consumer group already exists"
                    );
                } else {
                    return Err(ReconcilerError::RedisError(e));
                }
            }
        }

        Ok(())
    }

    /// Convert a drift report to a rebalance plan.
    pub fn drift_report_to_plan(
        &self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> RebalancePlanV1 {
        // Calculate scale
        let scale = if relationship.leader_reference_usdc.is_zero() {
            Decimal::ZERO
        } else {
            relationship.allocation_usdc / relationship.leader_reference_usdc
        };

        // Convert drifts to target positions
        let targets: Vec<TargetPositionItem> = drift_report
            .drifts
            .iter()
            .map(|drift| TargetPositionItem {
                token_id: drift.token_id.clone(),
                market_id: drift.market_id.clone(),
                outcome: drift.outcome.into(),
                target_position: drift.expected_position,
                current_position: drift.actual_position,
                desired_delta: drift.drift_amount,
            })
            .collect();

        RebalancePlanV1::new(
            drift_report.relationship_id,
            drift_report.leader_id,
            drift_report.follower_id,
            scale,
            targets,
            drift_report.reason.into(),
        )
    }

    /// Emit a drift correction plan to the Redis stream.
    ///
    /// Returns the plan ID on success.
    pub async fn emit_drift_correction(
        &mut self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> Result<Uuid> {
        let plan = self.drift_report_to_plan(drift_report, relationship);
        let plan_id = plan.plan_id;

        self.emit_plan(&plan).await?;

        info!(
            plan_id = %plan_id,
            relationship_id = %plan.relationship_id,
            targets_count = plan.targets.len(),
            reason = %plan.reason,
            "Emitted drift correction plan"
        );

        Ok(plan_id)
    }

    /// Emit a single rebalance plan to the Redis stream.
    pub async fn emit_plan(&mut self, plan: &RebalancePlanV1) -> Result<String> {
        let payload = serde_json::to_string(plan)?;

        let stream_id: String = redis::cmd("XADD")
            .arg(&self.stream_name)
            .arg("*")
            .arg("payload")
            .arg(&payload)
            .query_async(&mut self.conn)
            .await
            .map_err(ReconcilerError::RedisError)?;

        debug!(
            stream = %self.stream_name,
            stream_id = %stream_id,
            plan_id = %plan.plan_id,
            "Published rebalance plan"
        );

        Ok(stream_id)
    }

    /// Emit multiple plans in batch.
    ///
    /// Returns the plan IDs on success.
    pub async fn emit_batch(&mut self, plans: &[RebalancePlanV1]) -> Result<Vec<Uuid>> {
        let mut plan_ids = Vec::with_capacity(plans.len());

        for plan in plans {
            self.emit_plan(plan).await?;
            plan_ids.push(plan.plan_id);
        }

        info!(
            count = plans.len(),
            "Emitted batch of rebalance plans"
        );

        Ok(plan_ids)
    }

    /// Get the stream name.
    pub fn stream_name(&self) -> &str {
        &self.stream_name
    }
}

// ============================================================================
// Mock PlanEmitter for testing
// ============================================================================

/// Mock plan emitter that captures emitted plans for testing.
#[derive(Default)]
pub struct MockPlanEmitter {
    emitted_plans: Vec<RebalancePlanV1>,
    should_fail: bool,
}

impl MockPlanEmitter {
    /// Create a new mock emitter.
    pub fn new() -> Self {
        Self::default()
    }

    /// Configure to fail on emit.
    pub fn set_should_fail(&mut self, should_fail: bool) {
        self.should_fail = should_fail;
    }

    /// Get all emitted plans.
    pub fn emitted_plans(&self) -> &[RebalancePlanV1] {
        &self.emitted_plans
    }

    /// Clear emitted plans.
    pub fn clear(&mut self) {
        self.emitted_plans.clear();
    }

    /// Convert a drift report to a rebalance plan.
    pub fn drift_report_to_plan(
        &self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> RebalancePlanV1 {
        let scale = if relationship.leader_reference_usdc.is_zero() {
            Decimal::ZERO
        } else {
            relationship.allocation_usdc / relationship.leader_reference_usdc
        };

        let targets: Vec<TargetPositionItem> = drift_report
            .drifts
            .iter()
            .map(|drift| TargetPositionItem {
                token_id: drift.token_id.clone(),
                market_id: drift.market_id.clone(),
                outcome: drift.outcome.into(),
                target_position: drift.expected_position,
                current_position: drift.actual_position,
                desired_delta: drift.drift_amount,
            })
            .collect();

        RebalancePlanV1::new(
            drift_report.relationship_id,
            drift_report.leader_id,
            drift_report.follower_id,
            scale,
            targets,
            drift_report.reason.into(),
        )
    }

    /// Mock emit for drift correction.
    pub async fn emit_drift_correction(
        &mut self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> Result<Uuid> {
        if self.should_fail {
            return Err(ReconcilerError::RedisError(redis::RedisError::from((
                redis::ErrorKind::IoError,
                "Mock Redis failure",
            ))));
        }

        let plan = self.drift_report_to_plan(drift_report, relationship);
        let plan_id = plan.plan_id;
        self.emitted_plans.push(plan);
        Ok(plan_id)
    }

    /// Mock emit for a single plan.
    pub async fn emit_plan(&mut self, plan: RebalancePlanV1) -> Result<Uuid> {
        if self.should_fail {
            return Err(ReconcilerError::RedisError(redis::RedisError::from((
                redis::ErrorKind::IoError,
                "Mock Redis failure",
            ))));
        }

        let plan_id = plan.plan_id;
        self.emitted_plans.push(plan);
        Ok(plan_id)
    }

    /// Mock emit for batch.
    pub async fn emit_batch(&mut self, plans: Vec<RebalancePlanV1>) -> Result<Vec<Uuid>> {
        if self.should_fail {
            return Err(ReconcilerError::RedisError(redis::RedisError::from((
                redis::ErrorKind::IoError,
                "Mock Redis failure",
            ))));
        }

        let plan_ids: Vec<Uuid> = plans.iter().map(|p| p.plan_id).collect();
        self.emitted_plans.extend(plans);
        Ok(plan_ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::PositionDrift;
    use rust_decimal_macros::dec;

    // ==================== Test Helpers ====================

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

    fn make_drift_report(drifts: Vec<PositionDrift>) -> DriftReport {
        DriftReport::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            "0xfollower".to_string(),
            drifts,
            ReconcileReason::PeriodicDriftCheck,
        )
    }

    // ==================== PlanReason Tests ====================

    #[test]
    fn test_plan_reason_from_reconcile_reason() {
        assert_eq!(
            PlanReason::from(ReconcileReason::PeriodicDriftCheck),
            PlanReason::DriftCorrection
        );
        assert_eq!(
            PlanReason::from(ReconcileReason::StartupResync),
            PlanReason::StartupResync
        );
        assert_eq!(
            PlanReason::from(ReconcileReason::MissedLogRecovery),
            PlanReason::DriftCorrection
        );
        assert_eq!(
            PlanReason::from(ReconcileReason::ManualTrigger),
            PlanReason::ManualRebalance
        );
    }

    #[test]
    fn test_plan_reason_display() {
        assert_eq!(PlanReason::LeaderDelta.to_string(), "leader_delta");
        assert_eq!(PlanReason::DriftCorrection.to_string(), "drift_correction");
        assert_eq!(PlanReason::ManualRebalance.to_string(), "manual_rebalance");
        assert_eq!(PlanReason::StartupResync.to_string(), "startup_resync");
    }

    #[test]
    fn test_plan_reason_serialization() {
        assert_eq!(
            serde_json::to_string(&PlanReason::DriftCorrection).unwrap(),
            "\"drift_correction\""
        );
    }

    // ==================== OutcomeV1 Tests ====================

    #[test]
    fn test_outcome_v1_from_outcome() {
        assert_eq!(OutcomeV1::from(Outcome::Yes), OutcomeV1::Yes);
        assert_eq!(OutcomeV1::from(Outcome::No), OutcomeV1::No);
        assert_eq!(OutcomeV1::from(Outcome::Other), OutcomeV1::Other);
    }

    #[test]
    fn test_outcome_v1_serialization() {
        assert_eq!(serde_json::to_string(&OutcomeV1::Yes).unwrap(), "\"YES\"");
        assert_eq!(serde_json::to_string(&OutcomeV1::No).unwrap(), "\"NO\"");
    }

    // ==================== RebalancePlanV1 Tests ====================

    #[test]
    fn test_rebalance_plan_v1_new() {
        let plan = RebalancePlanV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            dec!(0.5),
            vec![],
            PlanReason::DriftCorrection,
        );

        assert_eq!(plan.schema, "RebalancePlanV1");
        assert_eq!(plan.scale, dec!(0.5));
        assert_eq!(plan.reason, PlanReason::DriftCorrection);
        assert!(plan.created_at_ms > 0);
        assert!(plan.source_tx_hash.is_none());
        assert!(plan.source_log_index.is_none());
    }

    #[test]
    fn test_rebalance_plan_v1_serialization() {
        let plan = RebalancePlanV1::new(
            Uuid::nil(),
            Uuid::nil(),
            Uuid::nil(),
            dec!(0.25),
            vec![TargetPositionItem {
                token_id: "token_1".to_string(),
                market_id: "market_1".to_string(),
                outcome: OutcomeV1::Yes,
                target_position: dec!(100),
                current_position: dec!(80),
                desired_delta: dec!(20),
            }],
            PlanReason::DriftCorrection,
        );

        let json = serde_json::to_string(&plan).unwrap();
        assert!(json.contains("\"schema\":\"RebalancePlanV1\""));
        assert!(json.contains("\"scale\":\"0.25\""));
        assert!(json.contains("\"reason\":\"drift_correction\""));
        assert!(json.contains("\"desired_delta\":\"20\""));
    }

    // ==================== MockPlanEmitter Tests ====================

    #[tokio::test]
    async fn test_mock_emitter_emit_drift_correction() {
        let mut emitter = MockPlanEmitter::new();
        let relationship = make_relationship(dec!(100), dec!(1000));
        let drift_report = make_drift_report(vec![PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(10),
            dec!(8),
        )]);

        let plan_id = emitter
            .emit_drift_correction(&drift_report, &relationship)
            .await
            .unwrap();

        assert_eq!(emitter.emitted_plans().len(), 1);
        assert_eq!(emitter.emitted_plans()[0].plan_id, plan_id);
        assert_eq!(emitter.emitted_plans()[0].targets.len(), 1);
    }

    #[tokio::test]
    async fn test_mock_emitter_emit_batch() {
        let mut emitter = MockPlanEmitter::new();

        let plans = vec![
            RebalancePlanV1::new(
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                dec!(0.1),
                vec![],
                PlanReason::DriftCorrection,
            ),
            RebalancePlanV1::new(
                Uuid::new_v4(),
                Uuid::new_v4(),
                Uuid::new_v4(),
                dec!(0.2),
                vec![],
                PlanReason::DriftCorrection,
            ),
        ];

        let plan_ids = emitter.emit_batch(plans).await.unwrap();

        assert_eq!(plan_ids.len(), 2);
        assert_eq!(emitter.emitted_plans().len(), 2);
    }

    #[tokio::test]
    async fn test_mock_emitter_failure() {
        let mut emitter = MockPlanEmitter::new();
        emitter.set_should_fail(true);

        let relationship = make_relationship(dec!(100), dec!(1000));
        let drift_report = make_drift_report(vec![]);

        let result = emitter
            .emit_drift_correction(&drift_report, &relationship)
            .await;

        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ReconcilerError::RedisError(_)
        ));
    }

    #[tokio::test]
    async fn test_mock_emitter_clear() {
        let mut emitter = MockPlanEmitter::new();

        let plan = RebalancePlanV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            dec!(0.1),
            vec![],
            PlanReason::DriftCorrection,
        );
        emitter.emit_plan(plan).await.unwrap();

        assert_eq!(emitter.emitted_plans().len(), 1);
        emitter.clear();
        assert_eq!(emitter.emitted_plans().len(), 0);
    }

    #[test]
    fn test_drift_report_to_plan_conversion() {
        let emitter = MockPlanEmitter::new();
        let relationship = make_relationship(dec!(500), dec!(1000)); // 50% scale

        let drift = PositionDrift::new(
            "token_1".to_string(),
            "market_1".to_string(),
            Outcome::Yes,
            dec!(100), // expected
            dec!(80),  // actual
        );
        let drift_report = make_drift_report(vec![drift]);

        let plan = emitter.drift_report_to_plan(&drift_report, &relationship);

        assert_eq!(plan.scale, dec!(0.5));
        assert_eq!(plan.targets.len(), 1);
        assert_eq!(plan.targets[0].target_position, dec!(100));
        assert_eq!(plan.targets[0].current_position, dec!(80));
        assert_eq!(plan.targets[0].desired_delta, dec!(20));
    }

    // ==================== Integration Tests (require Redis) ====================

    #[tokio::test]
    #[ignore]
    async fn test_plan_emitter_emit_plan() {
        dotenv::dotenv().ok();
        let redis_url = std::env::var("REDIS_URL").expect("REDIS_URL must be set");
        let client = redis::Client::open(redis_url).unwrap();
        let conn = client.get_multiplexed_async_connection().await.unwrap();

        let mut emitter = PlanEmitter::with_stream_name(
            conn,
            "test.rebalance_plan.v1".to_string(),
        );

        // Ensure consumer group
        emitter.ensure_consumer_group().await.unwrap();

        let plan = RebalancePlanV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            dec!(0.5),
            vec![],
            PlanReason::DriftCorrection,
        );

        let stream_id = emitter.emit_plan(&plan).await.unwrap();
        assert!(!stream_id.is_empty());
    }
}
