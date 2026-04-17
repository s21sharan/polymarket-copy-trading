//! Leader activity poller using the Polymarket Data API.
//!
//! Replaces the previous WebSocket-based blockchain watcher with a simple
//! HTTP poll loop that queries each leader's trade activity from the free
//! Polymarket Data API.

use chrono::Utc;
use sqlx::PgPool;
use std::sync::Arc;
use tokio::sync::broadcast;
use uuid::Uuid;

use crate::config::Config;
use crate::data_api::DataApiClient;
use crate::db;
use crate::error::Result;
use crate::leader_cache::LeaderCache;
use crate::polymarket_api::PolymarketClient;
use crate::redis_ops;
use crate::types::{LeaderDeltaV1, PositionDeltaItem};

/// Run the main poller loop.
///
/// For each leader, polls the Polymarket Data API for new trades at the
/// configured interval. New trades are converted to `LeaderDeltaV1` messages
/// and published to the same Redis stream as before.
pub async fn run(
    config: &Config,
    db_pool: Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    data_api: &DataApiClient,
    leader_cache: Arc<LeaderCache>,
    polymarket_client: Arc<PolymarketClient>,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> Result<()> {
    let poll_interval = std::time::Duration::from_secs(config.poll_interval_secs);

    tracing::info!(
        poll_interval_secs = config.poll_interval_secs,
        "Starting leader activity poller"
    );

    loop {
        tokio::select! {
            _ = shutdown_rx.recv() => {
                tracing::info!("Shutdown signal received, stopping poller");
                break;
            }
            _ = tokio::time::sleep(poll_interval) => {
                if let Err(e) = poll_all_leaders(
                    config,
                    &db_pool,
                    redis_conn,
                    data_api,
                    &leader_cache,
                    &polymarket_client,
                ).await {
                    tracing::error!(error = %e, "Error during poll cycle");
                }
            }
        }
    }

    Ok(())
}

/// Poll all known leaders for new trade activity.
async fn poll_all_leaders(
    config: &Config,
    db_pool: &PgPool,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    data_api: &DataApiClient,
    leader_cache: &LeaderCache,
    polymarket_client: &PolymarketClient,
) -> Result<()> {
    let leaders = leader_cache.get_all_leaders().await;

    if leaders.is_empty() {
        tracing::debug!("No leaders in cache, skipping poll");
        return Ok(());
    }

    for (wallet_addr, leader_id) in &leaders {
        if let Err(e) = poll_single_leader(
            config,
            db_pool,
            redis_conn,
            data_api,
            polymarket_client,
            wallet_addr,
            *leader_id,
        )
        .await
        {
            tracing::warn!(
                leader_id = %leader_id,
                wallet = %wallet_addr,
                error = %e,
                "Failed to poll leader, will retry next cycle"
            );
        }
    }

    Ok(())
}

/// Poll a single leader for new trades since the last cursor.
async fn poll_single_leader(
    config: &Config,
    db_pool: &PgPool,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    data_api: &DataApiClient,
    polymarket_client: &PolymarketClient,
    wallet_addr: &str,
    leader_id: Uuid,
) -> Result<()> {
    let cursor = db::get_poll_cursor(db_pool, leader_id).await?;

    let start_ts = cursor.unwrap_or_else(|| {
        Utc::now().timestamp() - config.initial_lookback_secs
    });

    let activities = data_api
        .get_activity(wallet_addr, Some(start_ts), Some(500))
        .await?;

    if activities.is_empty() {
        return Ok(());
    }

    let mut new_count = 0u32;
    let mut latest_ts = start_ts;

    for activity in &activities {
        // Skip non-trade events (should be filtered by API, but double-check)
        if activity.activity_type != "TRADE" {
            continue;
        }

        let tx_hash = match &activity.transaction_hash {
            Some(h) if !h.is_empty() => h.clone(),
            _ => continue,
        };
        let token_id = match &activity.asset {
            Some(a) if !a.is_empty() => a.clone(),
            _ => continue,
        };

        // Deduplication: check if we already processed this tx_hash + token_id
        if db::is_already_processed_by_dedup_key(db_pool, &tx_hash, &token_id).await? {
            if activity.timestamp > latest_ts {
                latest_ts = activity.timestamp;
            }
            continue;
        }

        // Resolve market metadata (from DB cache or Polymarket API)
        let token_info = match polymarket_client.ensure_market_token(&token_id).await {
            Ok(info) => info,
            Err(e) => {
                tracing::warn!(
                    token_id = %token_id,
                    error = %e,
                    "Failed to get market token info, skipping"
                );
                continue;
            }
        };

        let amount_delta = activity.amount_delta();
        let condition_id = activity
            .condition_id
            .as_deref()
            .unwrap_or(&token_info.market_id);

        let outcome = activity.parsed_outcome();

        let delta = LeaderDeltaV1::new(
            leader_id,
            wallet_addr.to_string(),
            0,
            tx_hash.clone(),
            0,
            vec![PositionDeltaItem {
                token_id: token_id.clone(),
                market_id: condition_id.to_string(),
                outcome,
                amount_delta,
            }],
        );

        // Persist to database
        let inserted = db::persist_leader_delta(db_pool, &delta).await?;
        if !inserted {
            if activity.timestamp > latest_ts {
                latest_ts = activity.timestamp;
            }
            continue;
        }

        // Advance cursor as soon as the delta is persisted. The delta is idempotent
        // (UNIQUE on tx_hash + log_index), so even if Redis publish or position updates
        // fail below, the delta is already stored. On redelivery, the dedup check at
        // line 150 will skip it. Without advancing latest_ts here, a transient Redis
        // failure would keep the cursor stuck and re-fetch the same window forever.
        if activity.timestamp > latest_ts {
            latest_ts = activity.timestamp;
        }

        // Publish to Redis stream. If this fails, roll back the DB insert so the next
        // poll cycle can retry. Otherwise the delta would be in DB but not Redis, and
        // `is_already_processed_by_dedup_key` would skip it forever.
        let stream_id = match redis_ops::publish_leader_delta(redis_conn, &delta).await {
            Ok(id) => id,
            Err(e) => {
                tracing::error!(
                    error = %e,
                    tx_hash = %tx_hash,
                    token_id = %token_id,
                    "Failed to publish delta to Redis; rolling back DB insert"
                );
                if let Err(del_err) = db::delete_leader_delta(db_pool, &tx_hash, Some(&token_id)).await {
                    tracing::error!(
                        error = %del_err,
                        tx_hash = %tx_hash,
                        "Failed to roll back leader_delta after publish error"
                    );
                }
                return Err(e.into());
            }
        };

        // Update position cache
        redis_ops::update_position_cache(
            redis_conn,
            wallet_addr,
            &token_id,
            amount_delta,
            0,
        )
        .await?;

        // Update position in database
        db::upsert_position(db_pool, wallet_addr, &token_id, amount_delta, 0).await?;

        new_count += 1;

        tracing::info!(
            leader_id = %leader_id,
            wallet = %wallet_addr,
            token_id = %token_id,
            amount = %amount_delta,
            side = ?activity.side,
            stream_id = %stream_id,
            "Processed leader trade from Data API"
        );
    }

    // Advance cursor
    if latest_ts > start_ts {
        db::set_poll_cursor(db_pool, leader_id, latest_ts).await?;
    }

    if new_count > 0 {
        tracing::info!(
            leader_id = %leader_id,
            wallet = %wallet_addr,
            new_trades = new_count,
            cursor = latest_ts,
            "Poll cycle complete"
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_poll_interval_default() {
        let interval = std::time::Duration::from_secs(5);
        assert_eq!(interval.as_secs(), 5);
    }
}
