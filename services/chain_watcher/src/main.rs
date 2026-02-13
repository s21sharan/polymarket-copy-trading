//! Chain Watcher Service Entry Point
//!
//! Subscribes to Polygon WebSocket logs for ERC-1155 Transfer events,
//! parses leader position changes, and emits to Redis streams.

use chain::{create_rpc_client, RpcClient};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;

use chain::ChainError;
use chain_watcher::{
    catchup, config::Config, db, leader_cache::LeaderCache, polymarket_api::PolymarketClient,
    redis_ops, watcher, ChainWatcherError,
};

/// True if catch-up failed in a way we can recover from by advancing the cursor
/// and continuing with live watcher only (no historical replay).
fn is_catchup_recoverable_error(e: &ChainWatcherError) -> bool {
    let ChainWatcherError::Rpc(chain_err) = e else {
        return false;
    };
    let ChainError::Rpc { code, message } = chain_err else {
        return false;
    };
    let msg = message.to_lowercase();
    // Pruned history (e.g. free public nodes)
    if *code == -32701 || msg.contains("pruned") {
        return true;
    }
    // Alchemy "Unable to complete request at this time" / rate limit / overload
    if *code == -32001 || msg.contains("unable to complete request") {
        return true;
    }
    // WebSocket / pubsub shutdown (e.g. "Pubsub service request channel closed")
    if msg.contains("request channel closed") || msg.contains("shutting down") {
        return true;
    }
    false
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing/logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting Chain Watcher service");

    // Load environment variables
    dotenv::dotenv().ok();

    // Load configuration
    let config = Config::from_env()?;

    tracing::info!(
        ctf_address = %config.ctf_contract_address,
        catchup_lookback = config.catchup_block_lookback,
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

    // Initialize Redis client
    let redis_client = redis::Client::open(config.redis_url.clone())?;
    let mut redis_conn = redis_client.get_multiplexed_async_connection().await?;

    tracing::info!("Redis connection established");

    // Ensure Redis stream exists
    redis_ops::ensure_stream_exists(&mut redis_conn).await?;

    // Initialize leader cache
    let leader_cache = Arc::new(LeaderCache::new(db_pool.clone()));
    leader_cache.refresh().await?;

    tracing::info!(
        leader_count = leader_cache.len().await,
        "Leader cache initialized"
    );

    // Start background refresh task for leader cache (every 60 seconds)
    chain_watcher::leader_cache::spawn_refresh_task(leader_cache.clone(), 60);

    // Initialize Polymarket API client
    let polymarket_client = Arc::new(PolymarketClient::new(
        &config.polymarket_api_url,
        db_pool.clone(),
    ));

    // Create RPC client (WebSocket)
    tracing::info!(url = %config.polygon_ws_url, "Connecting to Polygon RPC");

    let rpc_client = create_rpc_client(&config.polygon_ws_url).await?;

    // Get current block number
    let current_block = rpc_client.get_block_number().await?;
    tracing::info!(current_block = current_block, "Connected to Polygon RPC");

    // Get last processed block from database
    let last_processed_block = db::get_last_processed_block(&db_pool).await?;
    tracing::info!(
        last_processed_block = last_processed_block,
        "Retrieved last processed block"
    );

    // Run catch-up if needed
    if last_processed_block < current_block {
        let gap = current_block - last_processed_block;
        if last_processed_block > 0 && gap > config.max_catchup_blocks {
            tracing::warn!(
                gap = gap,
                max_catchup_blocks = config.max_catchup_blocks,
                "Block gap exceeds max catch-up; advancing cursor to current and continuing with live watcher only"
            );
            db::set_catchup_cursor(&db_pool, current_block).await?;
        } else {
            tracing::info!("Running catch-up for missed blocks");

            if let Err(e) = catchup::run_catchup(
            &config,
            db_pool.clone(),
            &mut redis_conn,
            &rpc_client,
            leader_cache.clone(),
            polymarket_client.clone(),
            last_processed_block,
            current_block,
        )
        .await
        {
            // Recoverable: pruned history, rate limit (-32001), or WS shutdown.
            // Advance cursor and continue with live watcher only.
            if is_catchup_recoverable_error(&e) {
                tracing::warn!(
                    error = %e,
                    current_block = current_block,
                    "Catch-up failed (recoverable). Advancing cursor and continuing with live watcher only."
                );
                db::set_catchup_cursor(&db_pool, current_block).await?;
            } else {
                return Err(e.into());
            }
        }
        }
    }

    // Setup graceful shutdown
    let (shutdown_tx, shutdown_rx) = broadcast::channel(1);

    // Spawn signal handler
    let shutdown_tx_clone = shutdown_tx.clone();
    tokio::spawn(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install CTRL+C handler");
        tracing::info!("Received CTRL+C, initiating shutdown");
        let _ = shutdown_tx_clone.send(());
    });

    // Run main watcher loop
    tracing::info!("Starting main watcher loop");

    let result = watcher::run(
        &config,
        db_pool.clone(),
        &mut redis_conn,
        &rpc_client,
        leader_cache.clone(),
        polymarket_client.clone(),
        shutdown_rx,
    )
    .await;

    match result {
        Ok(()) => {
            tracing::info!("Chain Watcher stopped gracefully");
        }
        Err(ChainWatcherError::Disconnected) => {
            tracing::error!("WebSocket disconnected, service stopping");
            // In production, you'd want to implement reconnection logic
            return Err(anyhow::anyhow!("WebSocket disconnected"));
        }
        Err(e) => {
            tracing::error!(error = %e, "Chain Watcher stopped with error");
            return Err(e.into());
        }
    }

    Ok(())
}
