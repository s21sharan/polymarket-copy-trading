//! Execution Engine Service Entry Point
//!
//! Consumes RebalancePlanV1 from Redis stream, performs risk checks,
//! and emits OrderIntentV1 to downstream consumers.

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;

use execution_engine::{config::Config, consumer, redis_ops};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing/logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting Execution Engine service");

    // Load environment variables
    dotenv::dotenv().ok();

    // Load configuration
    let config = Config::from_env()?;

    tracing::info!(
        consumer_name = %config.consumer_name,
        max_slippage_bps = config.max_slippage_bps,
        copy_fee_cents_per_share = %config.copy_fee_cents_per_share,
        book_stale_ms = config.book_stale_ms,
        book_initial_wait_ms = config.book_initial_wait_ms,
        read_block_ms = config.read_block_ms,
        "Configuration loaded"
    );

    // Initialize database pool
    // Disable statement caching for PgBouncer compatibility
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

    // Ensure consumer group exists
    redis_ops::ensure_consumer_group(&mut redis_conn).await?;

    tracing::info!(
        upstream_stream = redis_ops::REBALANCE_PLAN_STREAM,
        upstream_group = redis_ops::CONSUMER_GROUP,
        downstream_stream = redis_ops::ORDER_INTENT_STREAM,
        "Consumer groups ready"
    );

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

    // Run main consumer loop (books from clob_ws, resolution from WS market_resolved in Redis)
    tracing::info!("Starting consumer loop");

    let result = consumer::run(&config, db_pool.clone(), &mut redis_conn, shutdown_rx).await;

    match result {
        Ok(()) => {
            tracing::info!("Execution Engine stopped gracefully");
        }
        Err(e) => {
            tracing::error!(error = %e, "Execution Engine stopped with error");
            return Err(e.into());
        }
    }

    Ok(())
}
