//! Reconciler service entry point.

use reconciler::{Config, ReconcilerError};
use tracing::info;
use tracing_subscriber::{fmt, EnvFilter};

#[tokio::main]
async fn main() -> Result<(), ReconcilerError> {
    // Initialize tracing
    fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();

    info!("Starting Reconciler service");

    // Load configuration
    let config = Config::from_env()?;
    info!(
        drift_check_interval = config.drift_check_interval_secs,
        catchup_check_interval = config.catchup_check_interval_secs,
        drift_threshold = %config.drift_threshold_percent,
        "Configuration loaded"
    );

    // TODO: Phase 2 - Initialize database and Redis connections
    // TODO: Phase 3 - Initialize on-chain data provider
    // TODO: Phase 4 - Initialize drift detector
    // TODO: Phase 5 - Initialize catchup scanner
    // TODO: Phase 6 - Start reconciler loops
    // TODO: Phase 7 - Add graceful shutdown

    info!("Reconciler service initialized (Phase 1 - foundation only)");

    Ok(())
}
