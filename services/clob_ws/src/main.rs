//! CLOB WebSocket client service.
//!
//! Connects to Polymarket CLOB WebSocket API, caches book data in Redis,
//! and emits fill events to Redis streams.

mod book_cache;
mod config;
mod error;
mod fill_emitter;
mod handler;
mod resolved;
mod ws_client;

use clob::ClobWsClient;
use futures::StreamExt;
use redis::Value;
use redis::Client as RedisClient;
use sqlx::PgPool;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal;
use tokio::sync::mpsc;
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

    let redis_resolved = redis_client
        .get_multiplexed_async_connection()
        .await
        .map_err(|e| format!("Failed to connect to Redis for resolved tokens: {}", e))?;

    let book_cache = BookCache::new(redis_book);
    let db_clone = db.clone();
    let fill_emitter = FillEmitter::new(redis_fill, db);
    let handler = MessageHandler::new(
        book_cache,
        fill_emitter,
        Arc::new(tokio::sync::Mutex::new(redis_resolved)),
    );

    /// Stream to which portfolio_engine pushes token_ids when it publishes a plan (books on demand).
    const SUBSCRIBE_TOKENS_STREAM: &str = "clob_ws.subscribe_tokens";
    let (tx_subscribe, mut rx_subscribe) = mpsc::unbounded_channel::<Vec<String>>();
    let redis_sub = redis_client.clone();
    tokio::spawn(async move {
        let mut conn = match redis_sub.get_multiplexed_async_connection().await {
            Ok(c) => c,
            Err(e) => {
                error!("Subscribe-tokens task: Redis connection failed: {}", e);
                return;
            }
        };
        loop {
            // XREAD BLOCK 1000 STREAMS clob_ws.subscribe_tokens $
            // Redis returns: [ [stream_name, [ [id, [f1, v1, f2, v2, ...]], ... ] ] ] (flat field-value list).
            let result: Result<Vec<Value>, _> = redis::cmd("XREAD")
                .arg("BLOCK")
                .arg(1000)
                .arg("STREAMS")
                .arg(SUBSCRIBE_TOKENS_STREAM)
                .arg("$")
                .query_async(&mut conn)
                .await;
            match result {
                Ok(bulk) => {
                    // bulk = [ [stream_name, entries], ... ]; entries = [ [id, flat_fields], ... ]; flat_fields = [k1, v1, k2, v2, ...]
                    let stream_pair = match bulk.first() {
                        Some(Value::Bulk(pair)) if pair.len() >= 2 => pair,
                        _ => continue,
                    };
                    let entries = match stream_pair.get(1) {
                        Some(Value::Bulk(entries)) => entries,
                        _ => continue,
                    };
                    for entry in entries {
                        let flat_fields = match entry {
                            Value::Bulk(arr) if arr.len() >= 2 => match &arr[1] {
                                Value::Bulk(fields) => fields,
                                _ => continue,
                            },
                            _ => continue,
                        };
                        for chunk in flat_fields.chunks(2) {
                            if chunk.len() != 2 {
                                continue;
                            }
                            if let (Value::Data(k), Value::Data(v)) = (&chunk[0], &chunk[1]) {
                                if k == b"token_ids" {
                                    if let Ok(s) = std::str::from_utf8(v) {
                                        match serde_json::from_str::<Vec<String>>(s) {
                                            Ok(ids) if !ids.is_empty() => {
                                                if tx_subscribe.send(ids).is_err() {
                                                    return;
                                                }
                                            }
                                            Ok(_) => {}
                                            Err(e) => {
                                                warn!("Subscribe-tokens: invalid token_ids JSON: {}", e);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Err(e) => {
                    if e.to_string().contains("timeout") || e.to_string().contains("Timeout") {
                        continue;
                    }
                    warn!("Subscribe-tokens XREAD error: {}", e);
                }
            }
        }
    });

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

                // Subscribe to market channel (tokens from leader_deltas + follower positions + open orders)
                let active_tokens: Vec<String> = get_active_tokens(&db_clone).await
                    .unwrap_or_else(|e| {
                        warn!("Failed to get active tokens: {}, starting with empty subscription", e);
                        Vec::new()
                    });

                info!("Active tokens to subscribe: {} (from leader deltas + follower positions + open orders)", active_tokens.len());
                if active_tokens.is_empty() {
                    warn!("No tokens to subscribe yet. Ensure you have an ACTIVE copy relationship and leader deltas have been processed. Will retry on next refresh (60s).");
                }

                let mut subscribed_tokens: Vec<String> = active_tokens.clone();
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

                // Refresh subscription list occasionally; run get_active_tokens in background so we never block the message loop (query can take 29+ s).
                let refresh_secs = 60u64;
                let mut refresh_interval = tokio::time::interval(Duration::from_secs(refresh_secs));
                refresh_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                refresh_interval.tick().await; // fire immediately is a "just connected" tick, skip it
                let (tx_refresh, mut rx_refresh) = mpsc::unbounded_channel::<Result<Vec<String>, sqlx::Error>>();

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

                        // On-demand: subscribe to tokens when portfolio_engine pushes a plan (books ready for 1.5s p95)
                        Some(token_ids) = rx_subscribe.recv() => {
                            let old_set: std::collections::HashSet<_> = subscribed_tokens.iter().cloned().collect();
                            let new_ids: Vec<String> = token_ids
                                .into_iter()
                                .filter(|id| !id.is_empty() && !old_set.contains(id))
                                .collect();
                            if !new_ids.is_empty() {
                                const BATCH: usize = 25;
                                let mut ok = true;
                                for chunk in new_ids.chunks(BATCH) {
                                    if let Err(e) = client.subscribe_market(chunk.to_vec()).await {
                                        error!("On-demand subscribe market failed: {}", e);
                                        ok = false;
                                        break;
                                    }
                                }
                                if ok {
                                    for chunk in new_ids.chunks(BATCH) {
                                        let _ = client.subscribe_user(chunk.to_vec()).await;
                                    }
                                    subscribed_tokens.extend(new_ids.iter().cloned());
                                    subscribed_tokens.sort();
                                    subscribed_tokens.dedup();
                                    info!(
                                        added = new_ids.len(),
                                        total = subscribed_tokens.len(),
                                        "Subscribed to tokens on demand (plan stream)"
                                    );
                                }
                            }
                        }

                        // Tick: spawn get_active_tokens in background (do not block message loop)
                        _ = refresh_interval.tick() => {
                            let db = db_clone.clone();
                            let tx = tx_refresh.clone();
                            tokio::spawn(async move {
                                let res = get_active_tokens(&db).await;
                                let _ = tx.send(res);
                            });
                        }

                        // Refresh result from background task: re-subscribe if token set changed
                        Some(token_result) = rx_refresh.recv() => {
                            match token_result {
                                Ok(new_tokens) if !new_tokens.is_empty() => {
                                    let new_set: std::collections::HashSet<_> = new_tokens.iter().cloned().collect();
                                    let old_set: std::collections::HashSet<_> = subscribed_tokens.iter().cloned().collect();
                                    if new_set != old_set {
                                        info!("Refreshing subscription: {} tokens (was {})", new_tokens.len(), subscribed_tokens.len());
                                        const BATCH: usize = 25;
                                        let mut ok = true;
                                        for chunk in new_tokens.chunks(BATCH) {
                                            if let Err(e) = client.subscribe_market(chunk.to_vec()).await {
                                                error!("Subscribe market batch failed: {}", e);
                                                ok = false;
                                                break;
                                            }
                                        }
                                        if ok {
                                            for chunk in new_tokens.chunks(BATCH) {
                                                let _ = client.subscribe_user(chunk.to_vec()).await;
                                            }
                                            subscribed_tokens = new_tokens;
                                            info!("Re-subscribed to market channel for {} tokens", subscribed_tokens.len());
                                        }
                                    }
                                }
                                Ok(_) => { /* still empty, keep current */ }
                                Err(e) => {
                                    warn!("Refresh get_active_tokens failed: {}", e);
                                }
                            }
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

                        // Send a real WebSocket Ping frame periodically.
                        // If the underlying TCP connection is dead the send
                        // fails immediately, breaking the inner loop and
                        // triggering a reconnect.  This detects zombie
                        // connections that never send a Close frame.
                        _ = tokio::time::sleep_until(last_ping + ping_interval) => {
                            if let Err(e) = client.ping().await {
                                warn!("Ping failed ({}), reconnecting...", e);
                                break;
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
/// Union of tokens from: leader_deltas (payload->deltas), rebalance_plans (payload->targets),
/// positions (balance > 0), and open orders. Table size is bounded by reconciler prune
/// (leader_deltas and rebalance_plans retention).
async fn get_active_tokens(db: &PgPool) -> Result<Vec<String>, sqlx::Error> {
    let tokens: Vec<String> = sqlx::query_scalar(
        r#"
        SELECT DISTINCT token_id FROM (
          SELECT (elem->>'token_id')::text AS token_id
          FROM copy_relationships cr
          INNER JOIN leader_deltas ld ON ld.leader_id = cr.leader_id
          CROSS JOIN LATERAL jsonb_array_elements(ld.payload->'deltas') AS elem
          WHERE cr.status = 'ACTIVE'
          UNION
          SELECT (t->>'token_id')::text AS token_id
          FROM rebalance_plans rp
          CROSS JOIN LATERAL jsonb_array_elements(rp.payload->'targets') AS t
          WHERE rp.payload ? 'targets'
          UNION
          SELECT DISTINCT p.token_id
          FROM positions p
          INNER JOIN wallets w ON LOWER(TRIM(w.wallet_address)) = LOWER(TRIM(p.owner_wallet_addr))
          INNER JOIN copy_relationships cr ON cr.follower_wallet_id = w.id
          WHERE cr.status = 'ACTIVE' AND p.balance > 0
          UNION
          SELECT DISTINCT o.token_id
          FROM orders o
          INNER JOIN copy_relationships cr ON cr.id = o.relationship_id
          WHERE cr.status = 'ACTIVE'
            AND o.status IN ('ACCEPTED', 'PARTIALLY_FILLED')
        ) sub
        WHERE token_id IS NOT NULL AND trim(token_id) != ''
        "#
    )
    .fetch_all(db)
    .await?;

    Ok(tokens)
}
