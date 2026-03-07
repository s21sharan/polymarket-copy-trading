//! Reconciler service entry point.
//!
//! The Reconciler service handles:
//! - Periodic drift correction between expected and actual positions
//! - Missed trade recovery (catchup) via the Polymarket Data API
//! - Startup resync for full position verification

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use tracing::{error, info};
use tracing_subscriber::{fmt, EnvFilter};

use reconciler::{
    catchup::{CatchupService, PostgresCatchupDatabase},
    comparator::PositionComparator,
    config::Config,
    plan_emitter::PlanEmitter,
    position_source::{DataApiPositionSource, DatabasePositionSource},
    reconciler::Reconciler,
    scheduler::Scheduler,
    ReconcilerError,
};

#[tokio::main]
async fn main() -> Result<(), ReconcilerError> {
    fmt()
        .with_env_filter(
            EnvFilter::from_default_env().add_directive("reconciler=info".parse().unwrap()),
        )
        .init();

    info!("Starting Reconciler service");

    let config = Config::from_env()?;
    info!(
        drift_check_interval = config.drift_check_interval_secs,
        catchup_check_interval = config.catchup_check_interval_secs,
        drift_threshold = %config.drift_threshold_percent,
        startup_resync = config.startup_resync_enabled,
        "Configuration loaded"
    );

    // Initialize database connection (statement cache disabled for PgBouncer compatibility)
    info!("Connecting to database...");
    let connect_options = PgConnectOptions::from_str(&config.database_url)
        .map_err(|e| ReconcilerError::ConfigError(format!("Invalid database URL: {}", e)))?
        .statement_cache_capacity(0);
    let db_pool = PgPoolOptions::new()
        .max_connections(3)
        .connect_with(connect_options)
        .await
        .map_err(|e| ReconcilerError::InternalError(format!("Database connection failed: {}", e)))?;
    info!("Database connection established");

    // Initialize Redis connection
    info!("Connecting to Redis...");
    let redis_client = redis::Client::open(config.redis_url.as_str())
        .map_err(|e| ReconcilerError::InternalError(format!("Redis client creation failed: {}", e)))?;
    let redis_conn = redis_client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| ReconcilerError::InternalError(format!("Redis connection failed: {}", e)))?;
    info!("Redis connection established");

    // Build position sources using Data API (free) instead of on-chain RPC (costly)
    let db_source = DatabasePositionSource::new(db_pool.clone());
    let data_api_url = config.data_api_url.as_deref().unwrap_or("https://data-api.polymarket.com");
    let onchain_source = DataApiPositionSource::new(data_api_url);
    info!(data_api_url = %data_api_url, "Using Polymarket Data API for position queries");

    // Build comparator
    let comparator = PositionComparator::new(
        config.drift_threshold_percent,
        config.min_drift_size,
    );

    // Build plan emitter
    let emitter = PlanEmitter::new(redis_conn);

    // Build reconciler
    let reconciler = Reconciler::new(db_source, onchain_source, comparator, emitter);

    // Build catchup service (now uses Data API instead of RPC)
    let catchup_db = PostgresCatchupDatabase::new(db_pool.clone());
    let catchup = CatchupService::new_data_api(catchup_db, data_api_url, &config);

    // Build and run scheduler (pass pool for prune task)
    let scheduler = Scheduler::new(reconciler, catchup, db_pool.clone(), config);

    info!("Reconciler service initialized, starting scheduler");

    if let Err(e) = scheduler.run().await {
        error!(error = %e, "Scheduler exited with error");
        return Err(e);
    }

    info!("Reconciler service stopped");
    Ok(())
}
