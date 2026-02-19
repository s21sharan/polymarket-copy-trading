//! Reconciler service entry point.
//!
//! The Reconciler service handles:
//! - Periodic drift correction between expected and actual positions
//! - Missed log recovery (catchup) for blockchain events
//! - Startup resync for full position verification

use std::sync::Arc;

use alloy::providers::ProviderBuilder;
use chain::create_rpc_client;
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use tracing::{error, info};
use tracing_subscriber::{fmt, EnvFilter};

use reconciler::{
    catchup::{CatchupService, PostgresCatchupDatabase},
    comparator::PositionComparator,
    config::Config,
    plan_emitter::PlanEmitter,
    position_source::{DatabasePositionSource, OnchainPositionSource},
    reconciler::Reconciler,
    scheduler::Scheduler,
    ReconcilerError,
};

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

    // Initialize database connection (statement cache disabled for PgBouncer compatibility)
    info!("Connecting to database...");
    let connect_options = PgConnectOptions::from_str(&config.database_url)
        .map_err(|e| ReconcilerError::ConfigError(format!("Invalid database URL: {}", e)))?
        .statement_cache_capacity(0);
    let db_pool = PgPoolOptions::new()
        .max_connections(10)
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

    // Parse CTF contract address
    let ctf_address = contracts::normalize_address(&config.ctf_exchange_address)
        .map_err(|e| ReconcilerError::ConfigError(format!("Invalid CTF address: {}", e)))?;

    // Initialize alloy provider for on-chain queries
    info!("Connecting to Polygon RPC...");
    let rpc_url = config
        .polygon_rpc_url
        .parse()
        .map_err(|e: url::ParseError| ReconcilerError::ConfigError(format!("Invalid RPC URL: {}", e)))?;
    let provider = ProviderBuilder::new().on_http(rpc_url);
    let provider = Arc::new(provider);
    info!("Polygon RPC provider established");

    // Initialize RPC client for catchup service
    let rpc_client = create_rpc_client(&config.polygon_rpc_url)
        .await
        .map_err(|e| ReconcilerError::RpcError(format!("RPC client creation failed: {}", e)))?;
    let rpc_client = Arc::new(rpc_client);

    // Build position sources
    let db_source = DatabasePositionSource::new(db_pool.clone());
    let onchain_source = OnchainPositionSource::new(provider, ctf_address);

    // Build comparator
    let comparator = PositionComparator::new(
        config.drift_threshold_percent,
        config.min_drift_size,
    );

    // Build plan emitter
    let emitter = PlanEmitter::new(redis_conn);

    // Build reconciler
    let reconciler = Reconciler::new(db_source, onchain_source, comparator, emitter);

    // Build catchup service
    let catchup_db = PostgresCatchupDatabase::new(db_pool.clone());
    let catchup = CatchupService::new(catchup_db, rpc_client, ctf_address, &config);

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
