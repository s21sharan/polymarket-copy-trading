//! Reconciler service entry point.
//!
//! The Reconciler service handles:
//! - Periodic drift correction between expected and actual positions
//! - Missed log recovery (catchup) for blockchain events
//! - Startup resync for full position verification

use tracing::info;
use tracing_subscriber::{fmt, EnvFilter};

use reconciler::{Config, ReconcilerError};

#[tokio::main]
async fn main() -> Result<(), ReconcilerError> {
    // Initialize tracing
    fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("reconciler=info".parse().unwrap()),
        )
        .init();

    info!("Starting Reconciler service");

    // Load configuration
    let config = Config::from_env()?;
    info!(
        drift_check_interval = config.drift_check_interval_secs,
        catchup_check_interval = config.catchup_check_interval_secs,
        drift_threshold = %config.drift_threshold_percent,
        startup_resync = config.startup_resync_enabled,
        "Configuration loaded"
    );

    // TODO: Phase 7 integration - wire up the following:
    // 1. Database connection (PgPool)
    // 2. Redis connection (MultiplexedConnection)
    // 3. Alloy provider for OnchainPositionSource
    // 4. RPC client for CatchupService
    // 5. Build Reconciler, CatchupService, and Scheduler
    // 6. Run scheduler.run()
    //
    // The scheduler, reconciler, and catchup service are fully implemented
    // in their respective modules. See scheduler.rs tests for usage examples.
    //
    // Note: OnchainPositionSource requires an alloy Provider<T, N> where the
    // transport and network types must match. Use ProviderBuilder::new().on_http()
    // to create a compatible provider.

    info!(
        "Reconciler service configured. Full integration pending - see scheduler module for implementation."
    );

    // Placeholder: In production, this would run the scheduler
    // let scheduler = Scheduler::new(reconciler, catchup, config);
    // scheduler.run().await?;

    Ok(())
}
