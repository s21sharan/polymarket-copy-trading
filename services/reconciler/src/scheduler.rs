//! Scheduler for periodic reconciliation tasks.
//!
//! The Scheduler coordinates periodic drift checks and catchup operations,
//! handles startup resync, and manages graceful shutdown.

use std::sync::Arc;
use std::time::Duration;

use sqlx::PgPool;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tracing::{error, info};

use crate::catchup::{CatchupDatabase, CatchupService};
use crate::config::Config;
use crate::error::Result;
use crate::position_source::PositionSource;
use crate::prune;
use crate::reconciler::{DatabaseSource, PlanEmitterTrait, Reconciler};
use crate::types::ReconcileReason;
use chain::RpcClient;

/// Scheduler that coordinates periodic reconciliation tasks.
pub struct Scheduler<D, O, E, CD, R>
where
    D: DatabaseSource + 'static,
    O: PositionSource + 'static,
    E: PlanEmitterTrait + 'static,
    CD: CatchupDatabase + 'static,
    R: RpcClient + 'static,
{
    reconciler: Arc<tokio::sync::Mutex<Reconciler<D, O, E>>>,
    catchup: Arc<CatchupService<CD, R>>,
    db_pool: PgPool,
    config: Config,
    shutdown_tx: watch::Sender<bool>,
    shutdown_rx: watch::Receiver<bool>,
}

impl<D, O, E, CD, R> Scheduler<D, O, E, CD, R>
where
    D: DatabaseSource + 'static,
    O: PositionSource + 'static,
    E: PlanEmitterTrait + 'static,
    CD: CatchupDatabase + 'static,
    R: RpcClient + 'static,
{
    /// Create a new scheduler.
    pub fn new(
        reconciler: Reconciler<D, O, E>,
        catchup: CatchupService<CD, R>,
        db_pool: PgPool,
        config: Config,
    ) -> Self {
        let (shutdown_tx, shutdown_rx) = watch::channel(false);

        Self {
            reconciler: Arc::new(tokio::sync::Mutex::new(reconciler)),
            catchup: Arc::new(catchup),
            db_pool,
            config,
            shutdown_tx,
            shutdown_rx,
        }
    }

    /// Run the scheduler.
    ///
    /// This starts the periodic tasks and waits for shutdown signal.
    pub async fn run(&self) -> Result<()> {
        info!(
            drift_interval_secs = self.config.drift_check_interval_secs,
            catchup_interval_secs = self.config.catchup_check_interval_secs,
            startup_resync = self.config.startup_resync_enabled,
            "Starting reconciler scheduler"
        );

        // Run startup resync if enabled
        if self.config.startup_resync_enabled {
            info!("Running startup resync");
            if let Err(e) = self.run_startup_resync().await {
                error!(error = %e, "Startup resync failed, continuing with periodic checks");
            }
        }

        // Spawn periodic tasks
        let drift_handle = self.spawn_drift_checker();
        let catchup_handle = self.spawn_catchup_checker();
        let prune_handle = self.spawn_prune_checker();

        // Wait for shutdown signal
        info!("Scheduler running, waiting for shutdown signal (Ctrl+C)");

        tokio::select! {
            result = drift_handle => {
                if let Err(e) = result {
                    error!(error = %e, "Drift checker task panicked");
                }
            }
            result = catchup_handle => {
                if let Err(e) = result {
                    error!(error = %e, "Catchup checker task panicked");
                }
            }
            result = prune_handle => {
                if let Err(e) = result {
                    error!(error = %e, "Prune checker task panicked");
                }
            }
            _ = Self::shutdown_signal() => {
                info!("Shutdown signal received");
            }
        }

        // Signal shutdown to tasks
        let _ = self.shutdown_tx.send(true);

        info!("Scheduler stopped");
        Ok(())
    }

    /// Trigger graceful shutdown.
    pub fn shutdown(&self) {
        let _ = self.shutdown_tx.send(true);
    }

    /// Run startup resync for all active relationships.
    async fn run_startup_resync(&self) -> Result<()> {
        info!("Starting full resync for all active relationships");

        let mut reconciler = self.reconciler.lock().await;
        let report = reconciler
            .run_drift_check(ReconcileReason::StartupResync)
            .await?;

        info!(
            relationships_checked = report.checked_relationships,
            drifts_found = report.drifts_found,
            plans_emitted = report.plans_emitted,
            duration_ms = report.duration_ms,
            "Startup resync completed"
        );

        Ok(())
    }

    /// Spawn the periodic drift checker task.
    fn spawn_drift_checker(&self) -> JoinHandle<()> {
        let reconciler = Arc::clone(&self.reconciler);
        let interval_secs = self.config.drift_check_interval_secs;
        let mut shutdown_rx = self.shutdown_rx.clone();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(interval_secs));
            // Skip the first immediate tick (startup resync handles initial check)
            interval.tick().await;

            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        info!("Running periodic drift check");

                        let mut reconciler = reconciler.lock().await;
                        match reconciler.run_drift_check(ReconcileReason::PeriodicDriftCheck).await {
                            Ok(report) => {
                                info!(
                                    relationships_checked = report.checked_relationships,
                                    drifts_found = report.drifts_found,
                                    plans_emitted = report.plans_emitted,
                                    duration_ms = report.duration_ms,
                                    "Periodic drift check completed"
                                );
                            }
                            Err(e) => {
                                error!(error = %e, "Periodic drift check failed");
                            }
                        }
                    }
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            info!("Drift checker received shutdown signal");
                            break;
                        }
                    }
                }
            }
        })
    }

    /// Spawn the periodic DB prune task (retention-based cleanup).
    fn spawn_prune_checker(&self) -> JoinHandle<()> {
        let pool = self.db_pool.clone();
        let prune_config = crate::config::PruneConfig::from(&self.config);
        let interval_secs = prune_config.prune_interval_secs;
        let mut shutdown_rx = self.shutdown_rx.clone();

        tokio::spawn(async move {
            if interval_secs == 0 {
                info!("Prune disabled (PRUNE_INTERVAL_SECS=0)");
                return;
            }
            let mut interval = tokio::time::interval(Duration::from_secs(interval_secs));
            interval.tick().await;

            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        match prune::run_prune(&pool, &prune_config).await {
                            Ok(report) => {
                                if report.leader_deltas_deleted > 0
                                    || report.rebalance_plans_deleted > 0
                                {
                                    info!(
                                        leader_deltas_deleted = report.leader_deltas_deleted,
                                        rebalance_plans_deleted = report.rebalance_plans_deleted,
                                        duration_ms = report.duration_ms,
                                        "Prune completed"
                                    );
                                }
                            }
                            Err(e) => {
                                error!(error = %e, "Prune failed");
                            }
                        }
                    }
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            info!("Prune checker received shutdown signal");
                            break;
                        }
                    }
                }
            }
        })
    }

    /// Spawn the periodic catchup checker task.
    fn spawn_catchup_checker(&self) -> JoinHandle<()> {
        let catchup = Arc::clone(&self.catchup);
        let interval_secs = self.config.catchup_check_interval_secs;
        let mut shutdown_rx = self.shutdown_rx.clone();

        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_secs(interval_secs));
            // Skip the first immediate tick
            interval.tick().await;

            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        info!("Running periodic catchup check");

                        match catchup.run_catchup().await {
                            Ok(report) => {
                                if report.gaps_found > 0 || report.events_recovered > 0 {
                                    info!(
                                        leaders_checked = report.leaders_checked,
                                        gaps_found = report.gaps_found,
                                        events_recovered = report.events_recovered,
                                        blocks_scanned = report.blocks_scanned,
                                        duration_ms = report.duration_ms,
                                        "Periodic catchup check completed with findings"
                                    );
                                } else {
                                    info!(
                                        leaders_checked = report.leaders_checked,
                                        duration_ms = report.duration_ms,
                                        "Periodic catchup check completed, no gaps found"
                                    );
                                }
                            }
                            Err(e) => {
                                error!(error = %e, "Periodic catchup check failed");
                            }
                        }
                    }
                    _ = shutdown_rx.changed() => {
                        if *shutdown_rx.borrow() {
                            info!("Catchup checker received shutdown signal");
                            break;
                        }
                    }
                }
            }
        })
    }

    /// Wait for shutdown signal (Ctrl+C or SIGTERM).
    async fn shutdown_signal() {
        let ctrl_c = async {
            tokio::signal::ctrl_c()
                .await
                .expect("Failed to install Ctrl+C handler");
        };

        #[cfg(unix)]
        let terminate = async {
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                .expect("Failed to install SIGTERM handler")
                .recv()
                .await;
        };

        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();

        tokio::select! {
            _ = ctrl_c => {},
            _ = terminate => {},
        }
    }
}

// ============================================================================
// Mock Scheduler for Testing
// ============================================================================

/// A test-friendly scheduler configuration.
pub struct SchedulerConfig {
    /// Drift check interval in seconds.
    pub drift_check_interval_secs: u64,
    /// Catchup check interval in seconds.
    pub catchup_check_interval_secs: u64,
    /// Whether to run startup resync.
    pub startup_resync_enabled: bool,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            drift_check_interval_secs: 300,
            catchup_check_interval_secs: 300,
            startup_resync_enabled: true,
        }
    }
}

impl From<&Config> for SchedulerConfig {
    fn from(config: &Config) -> Self {
        Self {
            drift_check_interval_secs: config.drift_check_interval_secs,
            catchup_check_interval_secs: config.catchup_check_interval_secs,
            startup_resync_enabled: config.startup_resync_enabled,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catchup::{MockCatchupDatabase, MockCatchupRpcClient};
    use crate::comparator::PositionComparator;
    use crate::plan_emitter::MockPlanEmitter;
    use crate::position_source::MockOnchainSource;
    use crate::reconciler::MockDatabaseSource;
    use rust_decimal_macros::dec;
    use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
    use std::str::FromStr;

    fn make_test_config() -> Config {
        Config {
            database_url: "".to_string(),
            redis_url: "".to_string(),
            polygon_rpc_url: "".to_string(),
            data_api_url: Some("https://data-api.polymarket.com".to_string()),
            drift_check_interval_secs: 1, // 1 second for fast testing
            catchup_check_interval_secs: 1,
            startup_resync_enabled: false, // Disable for most tests
            drift_threshold_percent: dec!(1),
            min_drift_size: dec!(0.1),
            max_positions_per_run: 100,
            catchup_block_range: 1000,
            max_catchup_blocks: 10000,
            ctf_exchange_address: "0x4D97DCd97eC945f40cF65F87097ACe5EA0476045".to_string(),
            prune_interval_secs: 0, // disabled in tests
            leader_deltas_retention_days: 7,
            rebalance_plans_retention_days: 2,
        }
    }

    fn make_test_reconciler() -> Reconciler<MockDatabaseSource, MockOnchainSource, MockPlanEmitter> {
        let db_source = MockDatabaseSource::new();
        let onchain_source = MockOnchainSource::new();
        let comparator = PositionComparator::default();
        let emitter = MockPlanEmitter::new();

        Reconciler::new(db_source, onchain_source, comparator, emitter)
    }

    fn make_test_catchup(
        config: &Config,
    ) -> CatchupService<MockCatchupDatabase, MockCatchupRpcClient> {
        let db = MockCatchupDatabase::new();
        let rpc = std::sync::Arc::new(MockCatchupRpcClient::new(1000));
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        CatchupService::new(db, rpc, ctf, config)
    }

    /// Lazy pool for tests; no connection until first use. Prune is disabled in tests so never used.
    fn test_pool() -> PgPool {
        let url = std::env::var("DATABASE_URL").unwrap_or_else(|_| "postgres://localhost/test".to_string());
        let opts = PgConnectOptions::from_str(&url).unwrap().statement_cache_capacity(0);
        PgPoolOptions::new().max_connections(1).connect_lazy_with(opts)
    }

    #[test]
    fn test_scheduler_config_default() {
        let config = SchedulerConfig::default();
        assert_eq!(config.drift_check_interval_secs, 300);
        assert_eq!(config.catchup_check_interval_secs, 300);
        assert!(config.startup_resync_enabled);
    }

    #[test]
    fn test_scheduler_config_from_config() {
        let mut config = make_test_config();
        config.drift_check_interval_secs = 600;
        config.catchup_check_interval_secs = 120;
        config.startup_resync_enabled = true;

        let sched_config = SchedulerConfig::from(&config);
        assert_eq!(sched_config.drift_check_interval_secs, 600);
        assert_eq!(sched_config.catchup_check_interval_secs, 120);
        assert!(sched_config.startup_resync_enabled);
    }

    #[tokio::test]
    async fn test_scheduler_creation() {
        let config = make_test_config();
        let reconciler = make_test_reconciler();
        let catchup = make_test_catchup(&config);

        let pool = test_pool();
        let _scheduler = Scheduler::new(reconciler, catchup, pool, config);
        // Just verify it creates without panicking
    }

    #[tokio::test]
    async fn test_scheduler_shutdown() {
        let config = make_test_config();
        let reconciler = make_test_reconciler();
        let catchup = make_test_catchup(&config);

        let pool = test_pool();
        let scheduler = Scheduler::new(reconciler, catchup, pool, config);

        // Shutdown should be callable
        scheduler.shutdown();

        // Verify shutdown signal was sent
        assert!(*scheduler.shutdown_rx.borrow());
    }

    #[tokio::test]
    async fn test_scheduler_startup_resync_disabled() {
        let mut config = make_test_config();
        config.startup_resync_enabled = false;

        let reconciler = make_test_reconciler();
        let catchup = make_test_catchup(&config);

        let pool = test_pool();
        let scheduler = Scheduler::new(reconciler, catchup, pool, config);

        // Run with immediate shutdown
        let scheduler_clone = scheduler.shutdown_tx.clone();

        let handle = tokio::spawn(async move {
            scheduler.run().await
        });

        // Give it a moment to start, then shutdown
        tokio::time::sleep(Duration::from_millis(50)).await;
        let _ = scheduler_clone.send(true);

        // Should complete without error
        let result = tokio::time::timeout(Duration::from_secs(1), handle).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_scheduler_runs_startup_resync_when_enabled() {
        let mut config = make_test_config();
        config.startup_resync_enabled = true;

        let reconciler = make_test_reconciler();
        let catchup = make_test_catchup(&config);

        let pool = test_pool();
        let scheduler = Scheduler::new(reconciler, catchup, pool, config);
        let shutdown_tx = scheduler.shutdown_tx.clone();

        let handle = tokio::spawn(async move {
            scheduler.run().await
        });

        // Give it time to run startup resync, then shutdown
        tokio::time::sleep(Duration::from_millis(100)).await;
        let _ = shutdown_tx.send(true);

        let result = tokio::time::timeout(Duration::from_secs(2), handle).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_scheduler_periodic_tasks_run() {
        let mut config = make_test_config();
        config.startup_resync_enabled = false;
        config.drift_check_interval_secs = 1;
        config.catchup_check_interval_secs = 1;

        let reconciler = make_test_reconciler();
        let catchup = make_test_catchup(&config);

        let pool = test_pool();
        let scheduler = Scheduler::new(reconciler, catchup, pool, config);
        let shutdown_tx = scheduler.shutdown_tx.clone();

        let handle = tokio::spawn(async move {
            scheduler.run().await
        });

        // Let it run for a bit to execute at least one periodic check
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let _ = shutdown_tx.send(true);

        let result = tokio::time::timeout(Duration::from_secs(2), handle).await;
        assert!(result.is_ok());
    }
}
