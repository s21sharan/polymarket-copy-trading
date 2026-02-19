//! Core log subscription and processing loop.

use alloy::primitives::Address;
use alloy::rpc::types::Log;
use chain::{LogFilter, RpcClient};
use contracts::{is_erc1155_transfer, parse_transfer_event};
use futures::StreamExt;
use rust_decimal::Decimal;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::config::Config;
use crate::db;
use crate::error::{ChainWatcherError, Result};
use crate::leader_cache::LeaderCache;
use crate::polymarket_api::PolymarketClient;
use crate::redis_ops;
use crate::types::{LeaderDeltaV1, Outcome, PositionDeltaItem};

/// Run the main watcher loop.
pub async fn run<R: RpcClient>(
    config: &Config,
    db_pool: Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    rpc_client: &R,
    leader_cache: Arc<LeaderCache>,
    polymarket_client: Arc<PolymarketClient>,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> Result<()> {
    // Build log filter for ERC-1155 transfers on CTF contract
    // Don't filter by topic0 - we want both TransferSingle and TransferBatch
    let filter = LogFilter::new().address(config.ctf_contract_address);

    tracing::info!(
        address = %config.ctf_contract_address,
        "Subscribing to ERC-1155 transfer logs"
    );

    let mut log_stream = rpc_client.subscribe_logs(&filter).await?;

    tracing::info!("WebSocket subscription established, starting watch loop");

    loop {
        tokio::select! {
            // Check for shutdown signal
            _ = shutdown_rx.recv() => {
                tracing::info!("Shutdown signal received, stopping watcher");
                break;
            }

            // Process incoming log
            Some(log_result) = log_stream.next() => {
                match log_result {
                    Ok(log) => {
                        if let Err(e) = process_log(
                            &log,
                            &db_pool,
                            redis_conn,
                            &leader_cache,
                            &polymarket_client,
                        ).await {
                            tracing::error!(
                                error = %e,
                                tx_hash = ?log.transaction_hash,
                                "Failed to process log"
                            );
                            // Continue processing other logs
                        }
                    }
                    Err(e) => {
                        tracing::error!(error = %e, "Log stream error");
                        // Stream error - might need to reconnect
                        return Err(e.into());
                    }
                }
            }

            // Stream ended unexpectedly
            else => {
                tracing::warn!("Log stream ended unexpectedly");
                return Err(ChainWatcherError::Disconnected);
            }
        }
    }

    Ok(())
}

/// Process a single log entry.
pub async fn process_log(
    log: &Log,
    db_pool: &PgPool,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    leader_cache: &LeaderCache,
    polymarket_client: &PolymarketClient,
) -> Result<()> {
    // 1. Check if it's an ERC-1155 transfer
    if !is_erc1155_transfer(&log.inner) {
        return Ok(());
    }

    // 2. Parse transfer events
    let events = parse_transfer_event(&log.inner)?;

    if events.is_empty() {
        return Ok(());
    }

    // 3. Extract metadata from log
    let tx_hash = log
        .transaction_hash
        .map(|h| format!("{:#x}", h))
        .ok_or_else(|| ChainWatcherError::MissingMetadata("tx_hash".to_string()))?;

    let log_index = log
        .log_index
        .ok_or_else(|| ChainWatcherError::MissingMetadata("log_index".to_string()))?;

    let block_number = log
        .block_number
        .ok_or_else(|| ChainWatcherError::MissingMetadata("block_number".to_string()))?;

    // 4. Check if already processed (deduplication)
    if db::is_already_processed(db_pool, &tx_hash, log_index).await? {
        tracing::debug!(
            tx_hash = %tx_hash,
            log_index = log_index,
            "Duplicate log, skipping"
        );
        return Ok(());
    }

    // 5. Process each transfer event
    for event in events {
        // Check if 'from' or 'to' is a leader wallet
        let from_leader_id = leader_cache.get_leader_id(&event.from).await;
        let to_leader_id = leader_cache.get_leader_id(&event.to).await;

        // Skip if neither party is a leader
        if from_leader_id.is_none() && to_leader_id.is_none() {
            continue;
        }

        // Get market token info (from DB or Polymarket API)
        let token_info = match polymarket_client.ensure_market_token(&event.token_id).await {
            Ok(info) => info,
            Err(e) => {
                tracing::warn!(
                    token_id = %event.token_id,
                    error = %e,
                    "Failed to get market token info, skipping"
                );
                continue;
            }
        };

        // Convert value to Decimal
        let value = u256_to_decimal(event.value);

        // Process leader as 'from' (selling)
        if let Some(leader_id) = from_leader_id {
            // Skip self-transfers
            if to_leader_id == Some(leader_id) {
                continue;
            }

            process_leader_transfer(
                leader_id,
                &event.from,
                &token_info.token_id,
                &token_info.market_id,
                token_info.outcome,
                -value, // Negative delta for selling
                block_number,
                &tx_hash,
                log_index,
                db_pool,
                redis_conn,
            )
            .await?;
        }

        // Process leader as 'to' (buying)
        if let Some(leader_id) = to_leader_id {
            // Skip self-transfers (already handled above)
            if from_leader_id == Some(leader_id) {
                continue;
            }

            process_leader_transfer(
                leader_id,
                &event.to,
                &token_info.token_id,
                &token_info.market_id,
                token_info.outcome,
                value, // Positive delta for buying
                block_number,
                &tx_hash,
                log_index,
                db_pool,
                redis_conn,
            )
            .await?;
        }
    }

    Ok(())
}

/// Process a leader transfer event.
#[allow(clippy::too_many_arguments)]
async fn process_leader_transfer(
    leader_id: Uuid,
    leader_wallet: &Address,
    token_id: &str,
    market_id: &str,
    outcome: Outcome,
    amount_delta: Decimal,
    block_number: u64,
    tx_hash: &str,
    log_index: u64,
    db_pool: &PgPool,
    redis_conn: &mut redis::aio::MultiplexedConnection,
) -> Result<()> {
    let wallet_str = format!("{:#x}", leader_wallet);

    // Build LeaderDeltaV1 message
    let delta = LeaderDeltaV1::new(
        leader_id,
        wallet_str.clone(),
        block_number,
        tx_hash.to_string(),
        log_index,
        vec![PositionDeltaItem {
            token_id: token_id.to_string(),
            market_id: market_id.to_string(),
            outcome,
            amount_delta,
        }],
    );

    // Persist to database
    let inserted = db::persist_leader_delta(db_pool, &delta).await?;

    if !inserted {
        // Already processed (race condition), skip
        tracing::debug!(
            tx_hash = %tx_hash,
            log_index = log_index,
            "Delta already persisted, skipping"
        );
        return Ok(());
    }

    // Publish to Redis stream
    let stream_id = redis_ops::publish_leader_delta(redis_conn, &delta).await?;

    // Update position cache
    redis_ops::update_position_cache(redis_conn, &wallet_str, token_id, amount_delta, block_number)
        .await?;

    // Also update position in database
    db::upsert_position(db_pool, &wallet_str, token_id, amount_delta, block_number).await?;

    tracing::info!(
        leader_id = %leader_id,
        leader_wallet = %wallet_str,
        token_id = %token_id,
        amount = %amount_delta,
        block = block_number,
        stream_id = %stream_id,
        "Processed leader delta"
    );

    Ok(())
}

/// Convert alloy U256 to rust_decimal Decimal.
/// Assumes 6 decimals (USDC/Polymarket standard).
fn u256_to_decimal(value: alloy::primitives::U256) -> Decimal {
    // Convert to string and then to Decimal
    // This handles large values correctly
    let value_str = value.to_string();
    Decimal::from_str_exact(&value_str).unwrap_or_else(|_| {
        // Fallback: try parsing as u128
        let low: u128 = value.try_into().unwrap_or(u128::MAX);
        Decimal::from(low)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::U256;

    #[test]
    fn test_u256_to_decimal_small() {
        let value = U256::from(1000000u64); // 1 USDC with 6 decimals
        let decimal = u256_to_decimal(value);
        assert_eq!(decimal, Decimal::from(1000000));
    }

    #[test]
    fn test_u256_to_decimal_large() {
        let value = U256::from(1_000_000_000_000u64); // 1M USDC
        let decimal = u256_to_decimal(value);
        assert_eq!(decimal, Decimal::from(1_000_000_000_000i64));
    }

    #[test]
    fn test_u256_to_decimal_zero() {
        let value = U256::ZERO;
        let decimal = u256_to_decimal(value);
        assert!(decimal.is_zero());
    }

    // Integration test that verifies Alchemy RPC connection
    #[tokio::test]
    #[ignore]
    async fn test_alchemy_rpc_connection() {
        use chain::{create_rpc_client, RpcClient};

        dotenv::dotenv().ok();
        let ws_url = std::env::var("POLYGON_WS_URL").expect("POLYGON_WS_URL must be set");

        println!("Connecting to Polygon RPC: {}...", &ws_url[..50.min(ws_url.len())]);

        let client = create_rpc_client(&ws_url)
            .await
            .expect("Failed to connect to Polygon RPC");

        let block_number = client
            .get_block_number()
            .await
            .expect("Failed to get block number");

        println!("Current Polygon block number: {}", block_number);

        // Polygon produces blocks every ~2 seconds, so block number should be > 50M (as of 2024)
        assert!(
            block_number > 50_000_000,
            "Block number {} seems too low for Polygon mainnet",
            block_number
        );
    }
}
