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

/// Try connecting to the primary WS URL, then the fallback if primary fails.
/// Returns the connected client and which URL was used.
async fn connect_with_fallback(
    primary_url: &str,
    fallback_url: Option<&str>,
) -> anyhow::Result<(chain::RpcClientType, String)> {
    tracing::info!(url = %primary_url, "Trying primary RPC");
    match create_rpc_client(primary_url).await {
        Ok(client) => match client.get_block_number().await {
            Ok(_) => return Ok((client, primary_url.to_string())),
            Err(e) => tracing::warn!(error = %e, "Primary RPC connected but get_block_number failed"),
        },
        Err(e) => tracing::warn!(error = %e, "Primary RPC connection failed"),
    }

    if let Some(fb_url) = fallback_url {
        tracing::info!(url = %fb_url, "Trying fallback RPC");
        match create_rpc_client(fb_url).await {
            Ok(client) => match client.get_block_number().await {
                Ok(_) => {
                    tracing::info!(url = %fb_url, "Connected via fallback RPC");
                    return Ok((client, fb_url.to_string()));
                }
                Err(e) => tracing::warn!(error = %e, "Fallback RPC connected but get_block_number failed"),
            },
            Err(e) => tracing::warn!(error = %e, "Fallback RPC connection failed"),
        }
    }

    Err(anyhow::anyhow!("All RPC endpoints failed"))
}

/// True if catch-up failed in a way we can recover from by advancing the cursor
/// and continuing with live watcher only (no historical replay).
fn is_catchup_recoverable_error(e: &ChainWatcherError) -> bool {
    let ChainWatcherError::Rpc(chain_err) = e else {
        return false;
    };
    let msg = chain_err.to_string().to_lowercase();
    // Pruned history (e.g. free public nodes)
    if msg.contains("pruned") {
        return true;
    }
    // RPC code checks (ChainError::Rpc)
    if let chain::ChainError::Rpc { code, message } = chain_err {
        let rpc_msg = message.to_lowercase();
        if *code == -32701 {
            return true;
        }
        if *code == -32001 || rpc_msg.contains("unable to complete request") {
            return true;
        }
        if rpc_msg.contains("request channel closed") || rpc_msg.contains("shutting down") {
            return true;
        }
    }
    // WebSocket message size limit (e.g. alloy "Space limit exceeded: Message too long: 67174400 > 67108864")
    if msg.contains("space limit exceeded") || msg.contains("message too long") {
        return true;
    }
    // Connection drops (e.g. "Connection reset without closing handshake", "close_notify")
    if msg.contains("connection reset") || msg.contains("close_notify")
        || msg.contains("without closing handshake")
    {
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

    // Create RPC client (WebSocket) with retry + exponential backoff + fallback
    let rpc_client;
    let current_block;
    {
        let fallback = config.polygon_ws_fallback_url.as_deref();
        let max_retries = 10u32;
        let mut attempt = 0u32;
        loop {
            attempt += 1;
            tracing::info!(attempt, "Connecting to Polygon RPC");

            match connect_with_fallback(&config.polygon_ws_url, fallback).await {
                Ok((client, url)) => {
                    let block = client.get_block_number().await?;
                    tracing::info!(current_block = block, url = %url, "Connected to Polygon RPC");
                    rpc_client = client;
                    current_block = block;
                    break;
                }
                Err(e) => {
                    if attempt >= max_retries {
                        return Err(anyhow::anyhow!(
                            "Failed to connect to any RPC after {max_retries} attempts: {e}"
                        ));
                    }
                    let delay = std::time::Duration::from_secs(2u64.pow(attempt.min(6)));
                    tracing::warn!(
                        error = %e,
                        attempt,
                        retry_in_secs = delay.as_secs(),
                        "All RPC endpoints failed, retrying"
                    );
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }

    // Get last processed block from database
    let last_processed_block = db::get_last_processed_block(&db_pool).await?;
    tracing::info!(
        last_processed_block = last_processed_block,
        "Retrieved last processed block"
    );

    // Run catch-up if needed (skip when SKIP_STARTUP_CATCHUP=true for development)
    if config.skip_startup_catchup {
        tracing::info!("Skipping startup catchup (SKIP_STARTUP_CATCHUP); advancing cursor to current block");
        db::set_catchup_cursor(&db_pool, current_block).await?;
    } else if last_processed_block < current_block {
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
    let (shutdown_tx, _shutdown_rx) = broadcast::channel(1);

    // Spawn signal handler
    let shutdown_tx_clone = shutdown_tx.clone();
    tokio::spawn(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install CTRL+C handler");
        tracing::info!("Received CTRL+C, initiating shutdown");
        let _ = shutdown_tx_clone.send(());
    });

    // Run main watcher loop with automatic reconnection
    tracing::info!("Starting main watcher loop");

    let mut reconnect_attempt = 0u32;
    let mut live_rpc = rpc_client;

    loop {
        let result = watcher::run(
            &config,
            db_pool.clone(),
            &mut redis_conn,
            &live_rpc,
            leader_cache.clone(),
            polymarket_client.clone(),
            shutdown_tx.subscribe(),
        )
        .await;

        match result {
            Ok(()) => {
                tracing::info!("Chain Watcher stopped gracefully");
                break;
            }
            Err(ChainWatcherError::Disconnected) | Err(ChainWatcherError::Rpc(_)) => {
                reconnect_attempt += 1;
                let delay = std::time::Duration::from_secs(2u64.pow(reconnect_attempt.min(6)));
                tracing::warn!(
                    attempt = reconnect_attempt,
                    retry_in_secs = delay.as_secs(),
                    "WebSocket disconnected, reconnecting"
                );
                tokio::time::sleep(delay).await;

                // Re-establish RPC connection (primary + fallback)
                let fallback = config.polygon_ws_fallback_url.as_deref();
                match connect_with_fallback(&config.polygon_ws_url, fallback).await {
                    Ok((new_client, url)) => {
                        tracing::info!(url = %url, "Reconnected to Polygon RPC");
                        live_rpc = new_client;
                        reconnect_attempt = 0;
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "Reconnection failed, will retry");
                        continue;
                    }
                }
            }
            Err(e) => {
                tracing::error!(error = %e, "Chain Watcher stopped with error");
                return Err(e.into());
            }
        }
    }

    Ok(())
}
