//! Chain Watcher Service Entry Point
//!
//! Polls the Polymarket Data API for leader trade activity and emits
//! `LeaderDeltaV1` messages to Redis streams. Replaces the previous
//! Polygon WebSocket RPC-based approach with a free API-based poller.

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;

use chain_watcher::{
    catchup,
    config::Config,
    data_api::DataApiClient,
    leader_cache::LeaderCache,
    polymarket_api::PolymarketClient,
    redis_ops,
    watcher,
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting Chain Watcher service (Data API poller mode)");

    dotenv::dotenv().ok();

    let config = Config::from_env()?;

    tracing::info!(
        data_api_url = %config.data_api_url,
        poll_interval_secs = config.poll_interval_secs,
        "Configuration loaded"
    );

    // Initialize database pool (statement cache disabled for PgBouncer compatibility)
    let connect_options = PgConnectOptions::from_str(&config.database_url)?
        .statement_cache_capacity(0);
    let db_pool = Arc::new(
        PgPoolOptions::new()
            .max_connections(5)
            .connect_with(connect_options)
            .await?,
    );
    tracing::info!("Database connection established");

    // Initialize Redis
    let redis_client = redis::Client::open(config.redis_url.clone())?;
    let mut redis_conn = redis_client.get_multiplexed_async_connection().await?;
    tracing::info!("Redis connection established");

    redis_ops::ensure_stream_exists(&mut redis_conn).await?;

    // Initialize leader cache
    let leader_cache = Arc::new(LeaderCache::new(db_pool.clone()));
    leader_cache.refresh().await?;

    tracing::info!(
        leader_count = leader_cache.len().await,
        "Leader cache initialized"
    );

    chain_watcher::leader_cache::spawn_refresh_task(leader_cache.clone(), 60);

    // Initialize Polymarket API client (for market metadata)
    let polymarket_client = Arc::new(PolymarketClient::new(
        &config.polymarket_api_url,
        db_pool.clone(),
    ));

    // Initialize Data API client
    let data_api = DataApiClient::new(&config.data_api_url);

    // Health check
    match data_api.health_check().await {
        Ok(true) => tracing::info!("Polymarket Data API health check passed"),
        Ok(false) => tracing::warn!("Polymarket Data API health check failed (may be temporarily unavailable)"),
        Err(e) => tracing::warn!(error = %e, "Data API health check error"),
    }

    // Run catch-up for any missed trades
    tracing::info!("Running catch-up for missed trades");
    if let Err(e) = catchup::run_catchup(
        &config,
        db_pool.clone(),
        &mut redis_conn,
        &data_api,
        leader_cache.clone(),
        polymarket_client.clone(),
    )
    .await
    {
        tracing::warn!(error = %e, "Catch-up encountered errors, continuing with live poller");
    }

    // Setup graceful shutdown
    let (shutdown_tx, _shutdown_rx) = broadcast::channel(1);

    let shutdown_tx_clone = shutdown_tx.clone();
    tokio::spawn(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install CTRL+C handler");
        tracing::info!("Received CTRL+C, initiating shutdown");
        let _ = shutdown_tx_clone.send(());
    });

    // Run main poller loop
    tracing::info!("Starting main poller loop");

    watcher::run(
        &config,
        db_pool.clone(),
        &mut redis_conn,
        &data_api,
        leader_cache.clone(),
        polymarket_client.clone(),
        shutdown_tx.subscribe(),
    )
    .await?;

    tracing::info!("Chain Watcher stopped gracefully");
    Ok(())
}
