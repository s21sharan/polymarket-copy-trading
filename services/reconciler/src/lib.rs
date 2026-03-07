//! Reconciler service for drift correction and missed log recovery.
//!
//! The Reconciler service is responsible for:
//! 1. **Drift Detection**: Periodically comparing expected vs actual positions
//! 2. **Drift Correction**: Publishing synthetic deltas to correct detected drift
//! 3. **Missed Log Recovery**: Scanning for gaps in processed blocks
//! 4. **Startup Resync**: Full position verification on service restart

pub mod catchup;
pub mod comparator;
pub mod config;
pub mod error;
pub mod plan_emitter;
pub mod position_source;
pub mod prune;
pub mod reconciler;
pub mod scheduler;
pub mod types;

pub use catchup::{
    CatchupDatabase, CatchupService, MockCatchupDatabase, MockCatchupRpcClient,
    PostgresCatchupDatabase, RecoveredEvent,
};
pub use comparator::PositionComparator;
pub use config::Config;
pub use error::{ReconcilerError, Result};
pub use plan_emitter::{MockPlanEmitter, PlanEmitter, PlanReason, RebalancePlanV1};
pub use position_source::{
    DataApiPositionSource, DatabasePositionSource, MockOnchainSource, OnchainPositionSource,
    PositionSource,
};
pub use reconciler::{DatabaseSource, MockDatabaseSource, PlanEmitterTrait, Reconciler};
pub use scheduler::{Scheduler, SchedulerConfig};
pub use types::{BlockGap, CatchupReport, DriftReport, PositionDrift, ReconcileReason};
