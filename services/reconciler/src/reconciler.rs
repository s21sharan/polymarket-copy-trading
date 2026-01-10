//! Core reconciler that orchestrates the reconciliation process.
//!
//! The Reconciler coordinates position sources, comparator, and plan emitter
//! to detect and correct position drift across copy trading relationships.

use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::comparator::PositionComparator;
use crate::error::{ReconcilerError, Result};
use crate::plan_emitter::{MockPlanEmitter, PlanEmitter, RebalancePlanV1};
use crate::position_source::{DatabasePositionSource, PositionSource};
use crate::types::{
    CopyRelationship, DriftReport, PositionWithMarket, ReconcileReason, ReconcileReport,
};

/// Core reconciler service that orchestrates drift detection and correction.
pub struct Reconciler<D, O, E>
where
    D: DatabaseSource,
    O: PositionSource,
    E: PlanEmitterTrait,
{
    /// Database source for relationships and expected positions.
    db_source: D,
    /// On-chain source for actual positions.
    onchain_source: O,
    /// Position comparator for drift detection.
    comparator: PositionComparator,
    /// Plan emitter for publishing corrections.
    emitter: E,
}

/// Trait for database operations needed by the reconciler.
#[async_trait::async_trait]
pub trait DatabaseSource: Send + Sync {
    /// Get all active copy relationships.
    async fn get_active_relationships(&self) -> Result<Vec<CopyRelationship>>;

    /// Get a specific relationship by ID.
    async fn get_relationship(&self, relationship_id: Uuid) -> Result<Option<CopyRelationship>>;

    /// Get positions for a wallet.
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>>;
}

/// Trait for plan emitter operations.
#[async_trait::async_trait]
pub trait PlanEmitterTrait: Send + Sync {
    /// Emit a drift correction plan.
    async fn emit_drift_correction(
        &mut self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> Result<Uuid>;

    /// Convert drift report to plan (for inspection).
    fn drift_report_to_plan(
        &self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> RebalancePlanV1;
}

// Implement DatabaseSource for DatabasePositionSource
#[async_trait::async_trait]
impl DatabaseSource for DatabasePositionSource {
    async fn get_active_relationships(&self) -> Result<Vec<CopyRelationship>> {
        self.get_active_relationships().await
    }

    async fn get_relationship(&self, relationship_id: Uuid) -> Result<Option<CopyRelationship>> {
        self.get_relationship(relationship_id).await
    }

    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>> {
        <DatabasePositionSource as PositionSource>::get_positions(self, wallet_addr).await
    }
}

// Implement PlanEmitterTrait for PlanEmitter
#[async_trait::async_trait]
impl PlanEmitterTrait for PlanEmitter {
    async fn emit_drift_correction(
        &mut self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> Result<Uuid> {
        self.emit_drift_correction(drift_report, relationship).await
    }

    fn drift_report_to_plan(
        &self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> RebalancePlanV1 {
        self.drift_report_to_plan(drift_report, relationship)
    }
}

// Implement PlanEmitterTrait for MockPlanEmitter
#[async_trait::async_trait]
impl PlanEmitterTrait for MockPlanEmitter {
    async fn emit_drift_correction(
        &mut self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> Result<Uuid> {
        self.emit_drift_correction(drift_report, relationship).await
    }

    fn drift_report_to_plan(
        &self,
        drift_report: &DriftReport,
        relationship: &CopyRelationship,
    ) -> RebalancePlanV1 {
        self.drift_report_to_plan(drift_report, relationship)
    }
}

impl<D, O, E> Reconciler<D, O, E>
where
    D: DatabaseSource,
    O: PositionSource,
    E: PlanEmitterTrait,
{
    /// Create a new reconciler.
    pub fn new(db_source: D, onchain_source: O, comparator: PositionComparator, emitter: E) -> Self {
        Self {
            db_source,
            onchain_source,
            comparator,
            emitter,
        }
    }

    /// Run drift check for all active relationships.
    ///
    /// Returns a summary report of the reconciliation run.
    pub async fn run_drift_check(&mut self, reason: ReconcileReason) -> Result<ReconcileReport> {
        let mut report_builder = ReconcileReport::builder(reason);

        // Get all active relationships
        let relationships = self.db_source.get_active_relationships().await?;

        info!(
            count = relationships.len(),
            reason = %reason,
            "Starting drift check for active relationships"
        );

        for relationship in relationships {
            report_builder.increment_checked();

            match self.check_relationship_internal(&relationship, reason).await {
                Ok(Some(drift_report)) => {
                    if drift_report.has_drifts() {
                        report_builder.increment_drifts();

                        // Emit correction plan
                        match self
                            .emitter
                            .emit_drift_correction(&drift_report, &relationship)
                            .await
                        {
                            Ok(plan_id) => {
                                report_builder.increment_plans();
                                debug!(
                                    plan_id = %plan_id,
                                    relationship_id = %relationship.id,
                                    drifts = drift_report.drift_count(),
                                    "Emitted drift correction plan"
                                );
                            }
                            Err(e) => {
                                error!(
                                    relationship_id = %relationship.id,
                                    error = %e,
                                    "Failed to emit drift correction plan"
                                );
                                report_builder.add_error(
                                    relationship.id,
                                    format!("Failed to emit plan: {}", e),
                                );
                            }
                        }
                    }
                }
                Ok(None) => {
                    debug!(
                        relationship_id = %relationship.id,
                        "No drift detected"
                    );
                }
                Err(e) => {
                    warn!(
                        relationship_id = %relationship.id,
                        error = %e,
                        "Error checking relationship"
                    );
                    report_builder.add_error(relationship.id, e.to_string());
                }
            }
        }

        let report = report_builder.build();

        info!(
            checked = report.checked_relationships,
            drifts_found = report.drifts_found,
            plans_emitted = report.plans_emitted,
            errors = report.errors.len(),
            duration_ms = report.duration_ms,
            "Drift check completed"
        );

        Ok(report)
    }

    /// Check a single relationship for drift by ID.
    ///
    /// Returns the drift report if drift was detected, None otherwise.
    pub async fn check_relationship(
        &mut self,
        relationship_id: Uuid,
        reason: ReconcileReason,
    ) -> Result<Option<DriftReport>> {
        let relationship = self
            .db_source
            .get_relationship(relationship_id)
            .await?
            .ok_or_else(|| ReconcilerError::RelationshipNotFound(relationship_id))?;

        self.check_relationship_internal(&relationship, reason).await
    }

    /// Internal method to check a relationship for drift.
    async fn check_relationship_internal(
        &self,
        relationship: &CopyRelationship,
        reason: ReconcileReason,
    ) -> Result<Option<DriftReport>> {
        // Get leader positions from database
        let leader_positions = self
            .db_source
            .get_positions(&relationship.leader_proxy_wallet_addr)
            .await?;

        // Get follower actual positions from on-chain
        let follower_actual = self
            .onchain_source
            .get_positions(&relationship.follower_wallet_addr)
            .await?;

        // Compare positions
        let drift_report =
            self.comparator
                .compare(relationship, &leader_positions, &follower_actual, reason);

        if drift_report.has_drifts() {
            Ok(Some(drift_report))
        } else {
            Ok(None)
        }
    }

    /// Full resync for a relationship (used at startup or manual trigger).
    ///
    /// This forces emission of a correction plan even if drift is minimal.
    pub async fn full_resync(&mut self, relationship_id: Uuid) -> Result<Option<Uuid>> {
        let relationship = self
            .db_source
            .get_relationship(relationship_id)
            .await?
            .ok_or_else(|| ReconcilerError::RelationshipNotFound(relationship_id))?;

        // Get leader positions from database
        let leader_positions = self
            .db_source
            .get_positions(&relationship.leader_proxy_wallet_addr)
            .await?;

        // Get follower actual positions from on-chain
        let follower_actual = self
            .onchain_source
            .get_positions(&relationship.follower_wallet_addr)
            .await?;

        // Compare positions (without threshold filtering for resync)
        let drift_report = self.comparator.compare(
            &relationship,
            &leader_positions,
            &follower_actual,
            ReconcileReason::StartupResync,
        );

        if drift_report.has_drifts() {
            let plan_id = self
                .emitter
                .emit_drift_correction(&drift_report, &relationship)
                .await?;

            info!(
                plan_id = %plan_id,
                relationship_id = %relationship_id,
                drifts = drift_report.drift_count(),
                "Emitted full resync plan"
            );

            Ok(Some(plan_id))
        } else {
            info!(
                relationship_id = %relationship_id,
                "No drift found during full resync"
            );
            Ok(None)
        }
    }

    /// Get reference to the comparator.
    pub fn comparator(&self) -> &PositionComparator {
        &self.comparator
    }
}

// ============================================================================
// Mock implementations for testing
// ============================================================================

/// Mock database source for testing.
#[derive(Default)]
pub struct MockDatabaseSource {
    relationships: Vec<CopyRelationship>,
    positions: std::collections::HashMap<String, Vec<PositionWithMarket>>,
    should_fail: bool,
}

impl MockDatabaseSource {
    /// Create a new mock database source.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a relationship.
    pub fn with_relationship(mut self, relationship: CopyRelationship) -> Self {
        self.relationships.push(relationship);
        self
    }

    /// Add positions for a wallet.
    pub fn with_positions(mut self, wallet_addr: &str, positions: Vec<PositionWithMarket>) -> Self {
        self.positions
            .insert(wallet_addr.to_lowercase(), positions);
        self
    }

    /// Configure to fail.
    pub fn set_should_fail(&mut self, should_fail: bool) {
        self.should_fail = should_fail;
    }
}

#[async_trait::async_trait]
impl DatabaseSource for MockDatabaseSource {
    async fn get_active_relationships(&self) -> Result<Vec<CopyRelationship>> {
        if self.should_fail {
            return Err(ReconcilerError::DatabaseError(sqlx::Error::RowNotFound));
        }
        Ok(self.relationships.clone())
    }

    async fn get_relationship(&self, relationship_id: Uuid) -> Result<Option<CopyRelationship>> {
        if self.should_fail {
            return Err(ReconcilerError::DatabaseError(sqlx::Error::RowNotFound));
        }
        Ok(self
            .relationships
            .iter()
            .find(|r| r.id == relationship_id)
            .cloned())
    }

    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>> {
        if self.should_fail {
            return Err(ReconcilerError::DatabaseError(sqlx::Error::RowNotFound));
        }
        Ok(self
            .positions
            .get(&wallet_addr.to_lowercase())
            .cloned()
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position_source::MockOnchainSource;
    use crate::types::Outcome;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;

    // ==================== Test Helpers ====================

    fn make_relationship() -> CopyRelationship {
        CopyRelationship {
            id: Uuid::new_v4(),
            follower_user_id: Uuid::new_v4(),
            follower_wallet_id: Uuid::new_v4(),
            follower_wallet_addr: "0xfollower".to_string(),
            leader_id: Uuid::new_v4(),
            leader_proxy_wallet_addr: "0xleader".to_string(),
            allocation_usdc: dec!(100),
            leader_reference_usdc: dec!(1000), // 10% scale
        }
    }

    fn make_position(
        wallet: &str,
        token_id: &str,
        balance: Decimal,
    ) -> PositionWithMarket {
        PositionWithMarket {
            owner_wallet_addr: wallet.to_string(),
            token_id: token_id.to_string(),
            balance,
            last_block: Some(1000),
            market_id: "market_1".to_string(),
            outcome: Outcome::Yes,
        }
    }

    fn make_reconciler(
        db_source: MockDatabaseSource,
        onchain_source: MockOnchainSource,
    ) -> Reconciler<MockDatabaseSource, MockOnchainSource, MockPlanEmitter> {
        Reconciler::new(
            db_source,
            onchain_source,
            PositionComparator::new(dec!(1), dec!(0.1)), // 1% threshold, 0.1 min
            MockPlanEmitter::new(),
        )
    }

    // ==================== MockDatabaseSource Tests ====================

    #[tokio::test]
    async fn test_mock_db_source_empty() {
        let source = MockDatabaseSource::new();
        let relationships = source.get_active_relationships().await.unwrap();
        assert!(relationships.is_empty());
    }

    #[tokio::test]
    async fn test_mock_db_source_with_relationship() {
        let rel = make_relationship();
        let rel_id = rel.id;

        let source = MockDatabaseSource::new().with_relationship(rel);

        let relationships = source.get_active_relationships().await.unwrap();
        assert_eq!(relationships.len(), 1);

        let found = source.get_relationship(rel_id).await.unwrap();
        assert!(found.is_some());
    }

    #[tokio::test]
    async fn test_mock_db_source_with_positions() {
        let source = MockDatabaseSource::new().with_positions(
            "0xwallet",
            vec![make_position("0xwallet", "token_1", dec!(100))],
        );

        let positions = source.get_positions("0xwallet").await.unwrap();
        assert_eq!(positions.len(), 1);

        let positions = source.get_positions("0xnonexistent").await.unwrap();
        assert!(positions.is_empty());
    }

    #[tokio::test]
    async fn test_mock_db_source_failure() {
        let mut source = MockDatabaseSource::new();
        source.set_should_fail(true);

        let result = source.get_active_relationships().await;
        assert!(result.is_err());
    }

    // ==================== Reconciler Tests ====================

    #[tokio::test]
    async fn test_reconciler_no_relationships() {
        let db_source = MockDatabaseSource::new();
        let onchain_source = MockOnchainSource::new();

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let report = reconciler
            .run_drift_check(ReconcileReason::PeriodicDriftCheck)
            .await
            .unwrap();

        assert_eq!(report.checked_relationships, 0);
        assert_eq!(report.drifts_found, 0);
        assert_eq!(report.plans_emitted, 0);
    }

    #[tokio::test]
    async fn test_reconciler_no_drift() {
        let rel = make_relationship();

        // Leader has 100 tokens
        let db_source = MockDatabaseSource::new()
            .with_relationship(rel.clone())
            .with_positions(
                &rel.leader_proxy_wallet_addr,
                vec![make_position(&rel.leader_proxy_wallet_addr, "token_1", dec!(100))],
            );

        // Follower has 10 tokens (exactly 10% of leader, matching scale)
        let onchain_source = MockOnchainSource::new()
            .with_balance(&rel.follower_wallet_addr, "token_1", dec!(10))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let report = reconciler
            .run_drift_check(ReconcileReason::PeriodicDriftCheck)
            .await
            .unwrap();

        assert_eq!(report.checked_relationships, 1);
        assert_eq!(report.drifts_found, 0);
        assert_eq!(report.plans_emitted, 0);
    }

    #[tokio::test]
    async fn test_reconciler_with_drift() {
        let rel = make_relationship();

        // Leader has 100 tokens
        let db_source = MockDatabaseSource::new()
            .with_relationship(rel.clone())
            .with_positions(
                &rel.leader_proxy_wallet_addr,
                vec![make_position(&rel.leader_proxy_wallet_addr, "token_1", dec!(100))],
            );

        // Follower has 5 tokens (should have 10, so 50% drift)
        let onchain_source = MockOnchainSource::new()
            .with_balance(&rel.follower_wallet_addr, "token_1", dec!(5))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let report = reconciler
            .run_drift_check(ReconcileReason::PeriodicDriftCheck)
            .await
            .unwrap();

        assert_eq!(report.checked_relationships, 1);
        assert_eq!(report.drifts_found, 1);
        assert_eq!(report.plans_emitted, 1);

        // Verify plan was emitted
        assert_eq!(reconciler.emitter.emitted_plans().len(), 1);
    }

    #[tokio::test]
    async fn test_reconciler_multiple_relationships() {
        let rel1 = make_relationship();
        let mut rel2 = make_relationship();
        rel2.follower_wallet_addr = "0xfollower2".to_string();
        rel2.leader_proxy_wallet_addr = "0xleader2".to_string();

        let db_source = MockDatabaseSource::new()
            .with_relationship(rel1.clone())
            .with_relationship(rel2.clone())
            .with_positions(
                &rel1.leader_proxy_wallet_addr,
                vec![make_position(&rel1.leader_proxy_wallet_addr, "token_1", dec!(100))],
            )
            .with_positions(
                &rel2.leader_proxy_wallet_addr,
                vec![make_position(&rel2.leader_proxy_wallet_addr, "token_2", dec!(200))],
            );

        // rel1: follower has correct amount (no drift)
        // rel2: follower has wrong amount (drift)
        let onchain_source = MockOnchainSource::new()
            .with_balance(&rel1.follower_wallet_addr, "token_1", dec!(10))
            .with_token_metadata("token_1", "market_1", Outcome::Yes)
            .with_balance(&rel2.follower_wallet_addr, "token_2", dec!(10)) // Should be 20
            .with_token_metadata("token_2", "market_2", Outcome::No);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let report = reconciler
            .run_drift_check(ReconcileReason::PeriodicDriftCheck)
            .await
            .unwrap();

        assert_eq!(report.checked_relationships, 2);
        assert_eq!(report.drifts_found, 1);
        assert_eq!(report.plans_emitted, 1);
    }

    #[tokio::test]
    async fn test_reconciler_check_single_relationship() {
        let rel = make_relationship();
        let rel_id = rel.id;

        let db_source = MockDatabaseSource::new()
            .with_relationship(rel.clone())
            .with_positions(
                &rel.leader_proxy_wallet_addr,
                vec![make_position(&rel.leader_proxy_wallet_addr, "token_1", dec!(100))],
            );

        let onchain_source = MockOnchainSource::new()
            .with_balance(&rel.follower_wallet_addr, "token_1", dec!(5))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let drift_report = reconciler
            .check_relationship(rel_id, ReconcileReason::ManualTrigger)
            .await
            .unwrap();

        assert!(drift_report.is_some());
        let report = drift_report.unwrap();
        assert_eq!(report.drift_count(), 1);
    }

    #[tokio::test]
    async fn test_reconciler_check_relationship_not_found() {
        let db_source = MockDatabaseSource::new();
        let onchain_source = MockOnchainSource::new();

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let result = reconciler
            .check_relationship(Uuid::new_v4(), ReconcileReason::ManualTrigger)
            .await;

        assert!(result.is_err());
        assert!(matches!(
            result.unwrap_err(),
            ReconcilerError::RelationshipNotFound(_)
        ));
    }

    #[tokio::test]
    async fn test_reconciler_full_resync() {
        let rel = make_relationship();
        let rel_id = rel.id;

        let db_source = MockDatabaseSource::new()
            .with_relationship(rel.clone())
            .with_positions(
                &rel.leader_proxy_wallet_addr,
                vec![make_position(&rel.leader_proxy_wallet_addr, "token_1", dec!(100))],
            );

        let onchain_source = MockOnchainSource::new()
            .with_balance(&rel.follower_wallet_addr, "token_1", dec!(5))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let plan_id = reconciler.full_resync(rel_id).await.unwrap();

        assert!(plan_id.is_some());
        assert_eq!(reconciler.emitter.emitted_plans().len(), 1);
    }

    #[tokio::test]
    async fn test_reconciler_full_resync_no_drift() {
        let rel = make_relationship();
        let rel_id = rel.id;

        let db_source = MockDatabaseSource::new()
            .with_relationship(rel.clone())
            .with_positions(
                &rel.leader_proxy_wallet_addr,
                vec![make_position(&rel.leader_proxy_wallet_addr, "token_1", dec!(100))],
            );

        // Follower has exact expected amount
        let onchain_source = MockOnchainSource::new()
            .with_balance(&rel.follower_wallet_addr, "token_1", dec!(10))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let plan_id = reconciler.full_resync(rel_id).await.unwrap();

        assert!(plan_id.is_none());
    }

    #[tokio::test]
    async fn test_reconciler_handles_db_error() {
        let mut db_source = MockDatabaseSource::new();
        db_source.set_should_fail(true);
        let onchain_source = MockOnchainSource::new();

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let result = reconciler
            .run_drift_check(ReconcileReason::PeriodicDriftCheck)
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_reconciler_handles_onchain_error_gracefully() {
        let rel = make_relationship();

        let db_source = MockDatabaseSource::new()
            .with_relationship(rel.clone())
            .with_positions(
                &rel.leader_proxy_wallet_addr,
                vec![make_position(&rel.leader_proxy_wallet_addr, "token_1", dec!(100))],
            );

        let mut onchain_source = MockOnchainSource::new();
        onchain_source.set_should_fail(true);

        let mut reconciler = make_reconciler(db_source, onchain_source);
        let report = reconciler
            .run_drift_check(ReconcileReason::PeriodicDriftCheck)
            .await
            .unwrap();

        // Should complete but with error recorded
        assert_eq!(report.checked_relationships, 1);
        assert_eq!(report.errors.len(), 1);
    }

    #[tokio::test]
    async fn test_reconciler_report_contains_reason() {
        let db_source = MockDatabaseSource::new();
        let onchain_source = MockOnchainSource::new();

        let mut reconciler = make_reconciler(db_source, onchain_source);

        let report = reconciler
            .run_drift_check(ReconcileReason::StartupResync)
            .await
            .unwrap();
        assert_eq!(report.reason, ReconcileReason::StartupResync);

        let report = reconciler
            .run_drift_check(ReconcileReason::MissedLogRecovery)
            .await
            .unwrap();
        assert_eq!(report.reason, ReconcileReason::MissedLogRecovery);
    }
}
