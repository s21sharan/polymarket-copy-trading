//! CLOB WebSocket client service.
//!
//! Connects to Polymarket CLOB WebSocket API, caches book data in Redis,
//! and emits fill events to Redis streams.

mod book_cache;
mod config;
mod error;
mod fill_emitter;
mod handler;
mod ws_client;

use clob::{ClobWsClient, WsConfig};
use futures::StreamExt;
use redis::aio::MultiplexedConnection;
use redis::Client as RedisClient;
use sqlx::PgPool;
use std::time::Duration;
use tokio::signal;
use tokio::time::{sleep, Instant};
use tracing::{error, info, warn};
use tracing_subscriber;

use crate::book_cache::BookCache;
use crate::config::Config;
use crate::fill_emitter::FillEmitter;
use crate::handler::MessageHandler;
use crate::ws_client::RealClobWsClient;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    // Load configuration
    dotenv::dotenv().ok();
    let config = Config::from_env()
        .map_err(|e| format!("Configuration error: {}", e))?;

    info!("Starting CLOB WS Client service");

    // Initialize Redis connection
    let redis_client = RedisClient::open(config.redis_url.clone())
        .map_err(|e| format!("Failed to create Redis client: {}", e))?;
    
    // Note: redis connection created but not used directly (used via book_cache and fill_emitter)
    let _redis = redis_client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| format!("Failed to connect to Redis: {}", e))?;

    info!("Connected to Redis");

    // Initialize Postgres connection
    let db = PgPool::connect(&config.database_url)
        .await
        .map_err(|e| format!("Failed to connect to database: {}", e))?;

    info!("Connected to database");

    // Create components
    // Note: MultiplexedConnection can be shared via Arc, but for simplicity
    // we'll create separate connections for each component
    let redis_book = redis_client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| format!("Failed to connect to Redis for book cache: {}", e))?;
    
    let redis_fill = redis_client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| format!("Failed to connect to Redis for fill emitter: {}", e))?;

    let book_cache = BookCache::new(redis_book);
    let db_clone = db.clone();
    let fill_emitter = FillEmitter::new(redis_fill, db);
    let handler = MessageHandler::new(book_cache, fill_emitter);

    // Main service loop with reconnection
    let mut reconnect_attempts = 0u32;
    let max_reconnect_attempts = config.ws_config.max_reconnect_attempts;

    loop {
        // Create WebSocket client
        let mut client = RealClobWsClient::new(config.ws_config.clone());

        // Connect
        match client.connect().await {
            Ok(()) => {
                info!("WebSocket connected successfully");
                reconnect_attempts = 0;

                // Subscribe to market channel
                // TODO: Get list of active tokens from database or configuration
                // For now, we'll need to subscribe to tokens dynamically
                // This is a placeholder - actual implementation should query active relationships
                let active_tokens: Vec<String> = get_active_tokens(&db_clone).await
                    .unwrap_or_else(|e| {
                        warn!("Failed to get active tokens: {}, starting with empty subscription", e);
                        Vec::new()
                    });

                if !active_tokens.is_empty() {
                    if let Err(e) = client.subscribe_market(active_tokens.clone()).await {
                        error!("Failed to subscribe to market channel: {}", e);
                    } else {
                        info!("Subscribed to market channel for {} tokens", active_tokens.len());
                    }

                    // Also subscribe to user channel for our orders
                    if let Err(e) = client.subscribe_user(active_tokens).await {
                        error!("Failed to subscribe to user channel: {}", e);
                    }
                }

                // Get message stream
                let mut stream = match client.message_stream() {
                    Ok(s) => s,
                    Err(e) => {
                        error!("Failed to get message stream: {}", e);
                        continue;
                    }
                };

                // Process messages
                let handler = &handler;
                let mut last_ping = Instant::now();
                let ping_interval = Duration::from_secs(config.ws_config.ping_interval_secs);

                loop {
                    tokio::select! {
                        // Handle shutdown signal
                        _ = signal::ctrl_c() => {
                            info!("Received shutdown signal");
                            let _ = client.disconnect().await;
                            return Ok(());
                        }

                        // Process incoming messages
                        msg_result = stream.next() => {
                            match msg_result {
                                Some(Ok(msg)) => {
                                    if let Err(e) = handler.handle_message(msg).await {
                                        error!("Error handling message: {}", e);
                                        // Continue processing other messages
                                    }
                                }
                                Some(Err(e)) => {
                                    error!("Error receiving message: {}", e);
                                    break; // Break inner loop to reconnect
                                }
                                None => {
                                    warn!("Message stream ended");
                                    break; // Break inner loop to reconnect
                                }
                            }
                        }

                        // Send ping periodically
                        _ = tokio::time::sleep_until(last_ping + ping_interval) => {
                            // Ping is handled automatically by tokio-tungstenite
                            // But we can check connection state
                            if !client.is_connected() {
                                warn!("Connection lost, reconnecting...");
                                break; // Break inner loop to reconnect
                            }
                            last_ping = Instant::now();
                        }
                    }
                }

                // Disconnect before reconnecting
                let _ = client.disconnect().await;
            }
            Err(e) => {
                error!("Failed to connect: {}", e);
            }
        }

        // Check if we should stop reconnecting
        if max_reconnect_attempts > 0 {
            reconnect_attempts += 1;
            if reconnect_attempts >= max_reconnect_attempts {
                error!("Max reconnect attempts reached, exiting");
                return Err(format!("Failed to connect after {} attempts", max_reconnect_attempts).into());
            }
        }

        // Wait before reconnecting (exponential backoff)
        let delay_secs = config.ws_config.reconnect_delay_secs;
        let backoff = Duration::from_secs(delay_secs * (1 << reconnect_attempts.min(5)));
        warn!("Reconnecting in {:?}...", backoff);
        sleep(backoff).await;
    }
}

/// Get list of active token IDs to subscribe to.
/// 
/// This queries the database for tokens that are actively being traded
/// in copy relationships.
async fn get_active_tokens(db: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    // Query for unique token_ids from active relationships
    // This is a simplified query - you may want to join with positions or orders
    let tokens: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT DISTINCT mt.token_id
        FROM market_tokens mt
        INNER JOIN positions p ON p.token_id = mt.token_id
        INNER JOIN copy_relationships cr ON cr.status = 'ACTIVE'
        WHERE p.balance > 0
        UNION
        SELECT DISTINCT o.token_id
        FROM orders o
        INNER JOIN copy_relationships cr ON cr.id = o.relationship_id
        WHERE cr.status = 'ACTIVE'
          AND o.status IN ('ACCEPTED', 'PARTIALLY_FILLED')
        "#
    )
    .fetch_all(db)
    .await?;

    Ok(tokens)
}
