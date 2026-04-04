//! Order Router Service Entry Point
//!
//! Consumes OrderIntentV1 from Redis stream, signs orders, submits to CLOB,
//! and processes fill events.

use clob::HttpClobClient;
use order_router::{config::Config, fill_processor, order_processor, partial_fill_retry, redis_ops};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing_subscriber::EnvFilter;

/// Run the order intent consumer loop.
async fn run_order_intent_consumer(
    config: Arc<Config>,
    db: Arc<sqlx::PgPool>,
    signer: Arc<signer::SignerService>,
    clob_client: Arc<HttpClobClient>,
    mut redis_conn: redis::aio::MultiplexedConnection,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> anyhow::Result<()> {
    tracing::info!("Starting order intent consumer loop");

    loop {
        // Check for shutdown signal
        if shutdown_rx.try_recv().is_ok() {
            tracing::info!("Shutdown signal received, stopping order intent consumer");
            break;
        }

        // Read messages from stream
        let messages = match redis_ops::read_order_intents(
            &mut redis_conn,
            &config.consumer_name,
            1,
            config.read_block_ms,
        )
        .await
        {
            Ok(msgs) => msgs,
            Err(e) => {
                tracing::warn!(error = %e, "Error reading order intents, retrying...");
                tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
                continue;
            }
        };

        for message in messages {
            // Process order intent
            match order_processor::process_order_intent(
                db.clone(),
                signer.clone(),
                clob_client.as_ref(),
                message.clone(),
                &config.magic_signer_service_url,
                &config.redis_url,
            )
            .await
            {
                Ok(submit_result) => {
                    // Publish result
                    if let Err(e) = redis_ops::publish_order_submit_result(&mut redis_conn, &submit_result).await {
                        tracing::error!(error = %e, "Failed to publish order submit result");
                    }

                    // ACK message
                    if let Err(e) = redis_ops::ack_message(
                        &mut redis_conn,
                        redis_ops::ORDER_INTENT_STREAM,
                        &message.id,
                    )
                    .await
                    {
                        tracing::error!(error = %e, "Failed to ACK order intent message");
                    }
                }
                Err(e) => {
                    tracing::error!(
                        error = %e,
                        client_order_id = %message.intent.client_order_id,
                        "Failed to process order intent"
                    );

                    // For permanent errors, ACK to avoid infinite retries
                    // For transient errors, don't ACK (will be retried)
                    let is_permanent = matches!(
                        e,
                        order_router::error::OrderRouterError::InvalidOrder(_)
                            | order_router::error::OrderRouterError::MissingField(_)
                    );

                    if is_permanent {
                        if let Err(ack_err) = redis_ops::ack_message(
                            &mut redis_conn,
                            redis_ops::ORDER_INTENT_STREAM,
                            &message.id,
                        )
                        .await
                        {
                            tracing::error!(error = %ack_err, "Failed to ACK failed message");
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

/// Run the fill event consumer loop.
async fn run_fill_event_consumer(
    config: Arc<Config>,
    db: Arc<sqlx::PgPool>,
    mut redis_conn: redis::aio::MultiplexedConnection,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> anyhow::Result<()> {
    tracing::info!("Starting fill event consumer loop");

    loop {
        // Check for shutdown signal
        if shutdown_rx.try_recv().is_ok() {
            tracing::info!("Shutdown signal received, stopping fill event consumer");
            break;
        }

        // Read messages from stream
        let messages = match redis_ops::read_fill_events(
            &mut redis_conn,
            &config.consumer_name,
            1,
            config.read_block_ms,
        )
        .await
        {
            Ok(msgs) => msgs,
            Err(e) => {
                tracing::warn!(error = %e, "Error reading fill events, retrying...");
                tokio::time::sleep(tokio::time::Duration::from_millis(1000)).await;
                continue;
            }
        };

        for message in messages {
            match fill_processor::process_fill_event(db.clone(), message.clone()).await {
                Ok(()) => {
                    // ACK message
                    if let Err(e) = redis_ops::ack_message(
                        &mut redis_conn,
                        redis_ops::FILL_EVENT_STREAM,
                        &message.id,
                    )
                    .await
                    {
                        tracing::error!(error = %e, "Failed to ACK fill event message");
                    }
                }
                Err(e) => {
                    tracing::error!(
                        error = %e,
                        client_order_id = %message.fill.client_order_id,
                        "Failed to process fill event"
                    );

                    // For permanent errors, ACK to avoid infinite retries
                    let is_permanent = matches!(
                        e,
                        order_router::error::OrderRouterError::MissingField(_)
                    );

                    if is_permanent {
                        if let Err(ack_err) = redis_ops::ack_message(
                            &mut redis_conn,
                            redis_ops::FILL_EVENT_STREAM,
                            &message.id,
                        )
                        .await
                        {
                            tracing::error!(error = %ack_err, "Failed to ACK failed fill message");
                        }
                    }
                }
            }
        }
    }

    Ok(())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing/logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting Order Router service");

    // Load environment variables
    dotenv::dotenv().ok();

    // Load configuration
    let config = Arc::new(Config::from_env()?);

    tracing::info!(
        consumer_name = %config.consumer_name,
        read_block_ms = config.read_block_ms,
        clob_rest_url = %config.clob_rest_url,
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
    let redis_conn1 = redis_client.get_multiplexed_async_connection().await?;
    let mut redis_conn2 = redis_client.get_multiplexed_async_connection().await?;

    tracing::info!("Redis connection established");

    // Ensure consumer groups exist
    redis_ops::ensure_consumer_groups(&mut redis_conn2).await?;

    tracing::info!(
        order_intent_stream = redis_ops::ORDER_INTENT_STREAM,
        fill_event_stream = redis_ops::FILL_EVENT_STREAM,
        consumer_group = redis_ops::CONSUMER_GROUP,
        "Consumer groups ready"
    );

    // Create SignerService with encryption key if available
    let signer = if let Ok(encryption_key_hex) = std::env::var("ENCRYPTION_KEY") {
        let hex_trimmed = encryption_key_hex.strip_prefix("0x").unwrap_or(&encryption_key_hex);
        if let Ok(encryption_key) = hex::decode(hex_trimmed) {
            if encryption_key.len() == 32 {
                Arc::new(signer::SignerService::with_encryption_key(
                    (*db_pool).clone(),
                    encryption_key,
                ))
            } else {
                tracing::warn!("ENCRYPTION_KEY must be 32 bytes (64 hex chars), using signer without encryption");
                Arc::new(signer::SignerService::new((*db_pool).clone()))
            }
        } else {
            tracing::warn!("ENCRYPTION_KEY is not valid hex, using signer without encryption");
            Arc::new(signer::SignerService::new((*db_pool).clone()))
        }
    } else {
        tracing::warn!("ENCRYPTION_KEY not set - signer will use placeholder signatures for keys without private keys");
        Arc::new(signer::SignerService::new((*db_pool).clone()))
    };

    // Create CLOB HTTP client with credentials if available
    let clob_client = {
        let mut clob_config = clob::HttpClientConfig::default();

        if let (Some(api_key), Some(api_secret), Some(passphrase)) = (
            &config.poly_api_key,
            &config.poly_api_secret,
            &config.poly_api_passphrase,
        ) {
            tracing::info!("Polymarket API credentials configured");
            clob_config = clob_config.credentials(
                api_key.clone(),
                api_secret.clone(),
                passphrase.clone(),
            );
        } else {
            tracing::warn!("Polymarket API credentials not configured - orders will fail authentication");
        }

        Arc::new(
            HttpClobClient::with_config(clob_config)
                .map_err(|e| anyhow::anyhow!("Failed to create CLOB client: {}", e))?,
        )
    };

    // Setup graceful shutdown
    let (shutdown_tx, shutdown_rx1) = broadcast::channel(1);
    let shutdown_rx2 = shutdown_tx.subscribe();
    let shutdown_rx3 = shutdown_tx.subscribe();

    // Spawn signal handler
    let shutdown_tx_clone = shutdown_tx.clone();
    tokio::spawn(async move {
        tokio::signal::ctrl_c()
            .await
            .expect("Failed to install CTRL+C handler");
        tracing::info!("Received CTRL+C, initiating shutdown");
        let _ = shutdown_tx_clone.send(());
    });

    // Spawn consumer loops + partial fill retry
    let config_clone1 = config.clone();
    let config_clone2 = config.clone();
    let db_clone1 = db_pool.clone();
    let db_clone2 = db_pool.clone();
    let db_clone3 = db_pool.clone();
    let redis_url_for_retry = config.redis_url.clone();

    let order_intent_handle = tokio::spawn(async move {
        run_order_intent_consumer(
            config_clone1,
            db_clone1,
            signer,
            clob_client,
            redis_conn1,
            shutdown_rx1,
        )
        .await
    });

    let fill_event_handle = tokio::spawn(async move {
        run_fill_event_consumer(config_clone2, db_clone2, redis_conn2, shutdown_rx2).await
    });

    let retry_handle = tokio::spawn(async move {
        partial_fill_retry::run_retry_loop(
            db_clone3,
            redis_url_for_retry,
            tokio::time::Duration::from_secs(5),
            shutdown_rx3,
        )
        .await
    });

    // Wait for all tasks
    let (result1, result2, result3) =
        tokio::join!(order_intent_handle, fill_event_handle, retry_handle);

    match (result1, result2, result3) {
        (Ok(Ok(())), Ok(Ok(())), Ok(Ok(()))) => {
            tracing::info!("Order Router stopped gracefully");
            Ok(())
        }
        (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => {
            tracing::error!(error = %e, "Task panicked");
            Err(anyhow::anyhow!("Task panicked: {}", e))
        }
        (Ok(Err(e)), _, _) | (_, Ok(Err(e)), _) | (_, _, Ok(Err(e))) => {
            tracing::error!(error = %e, "Order Router stopped with error");
            Err(e)
        }
    }
}
