//! Startup catch-up logic using the Polymarket Data API.
//!
//! On startup, fetches recent trade activity for all leaders to ensure
//! we haven't missed any trades while the service was down.

use sqlx::PgPool;
use std::sync::Arc;

use crate::config::Config;
use crate::data_api::DataApiClient;
use crate::db;
use crate::error::Result;
use crate::leader_cache::LeaderCache;
use crate::polymarket_api::PolymarketClient;
use crate::redis_ops;
use crate::types::{LeaderDeltaV1, PositionDeltaItem};

/// Run catch-up to process any missed trades.
///
/// For each leader, queries the Data API for trades since the last cursor.
/// This replaces the old block-range scanning approach.
pub async fn run_catchup(
    config: &Config,
    db_pool: Arc<PgPool>,
    redis_conn: &mut redis::aio::MultiplexedConnection,
    data_api: &DataApiClient,
    leader_cache: Arc<LeaderCache>,
    polymarket_client: Arc<PolymarketClient>,
) -> Result<()> {
    let leaders = leader_cache.get_all_leaders().await;

    if leaders.is_empty() {
        tracing::info!("No leaders in cache, skipping catch-up");
        return Ok(());
    }

    tracing::info!(
        leader_count = leaders.len(),
        "Starting catch-up for all leaders"
    );

    let mut total_new = 0u64;

    for (wallet_addr, leader_id) in &leaders {
        let cursor = db::get_poll_cursor(&db_pool, *leader_id).await?;

        let start_ts = cursor.unwrap_or_else(|| {
            chrono::Utc::now().timestamp() - config.initial_lookback_secs
        });

        tracing::info!(
            leader_id = %leader_id,
            wallet = %wallet_addr,
            start_ts = start_ts,
            "Catching up leader"
        );

        let activities = match data_api
            .get_activity(wallet_addr, Some(start_ts), Some(500))
            .await
        {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!(
                    leader_id = %leader_id,
                    error = %e,
                    "Failed to fetch catch-up activity, skipping leader"
                );
                continue;
            }
        };

        let mut latest_ts = start_ts;
        let mut leader_new = 0u32;

        for activity in &activities {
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

            if db::is_already_processed_by_dedup_key(&db_pool, &tx_hash, &token_id).await? {
                if activity.timestamp > latest_ts {
                    latest_ts = activity.timestamp;
                }
                continue;
            }

            let token_info = match polymarket_client.ensure_market_token(&token_id).await {
                Ok(info) => info,
                Err(e) => {
                    tracing::warn!(
                        token_id = %token_id,
                        error = %e,
                        "Failed to get market token info during catch-up, skipping"
                    );
                    continue;
                }
            };

            let amount_delta = activity.amount_delta();
            let condition_id = activity
                .condition_id
                .as_deref()
                .unwrap_or(&token_info.market_id);

            let delta = LeaderDeltaV1::new(
                *leader_id,
                wallet_addr.to_string(),
                0,
                tx_hash,
                0,
                vec![PositionDeltaItem {
                    token_id: token_id.clone(),
                    market_id: condition_id.to_string(),
                    outcome: activity.parsed_outcome(),
                    amount_delta,
                }],
            );

            let inserted = db::persist_leader_delta(&db_pool, &delta).await?;
            if inserted {
                redis_ops::publish_leader_delta(redis_conn, &delta).await?;
                redis_ops::update_position_cache(
                    redis_conn,
                    wallet_addr,
                    &token_id,
                    amount_delta,
                    0,
                )
                .await?;
                db::upsert_position(&db_pool, wallet_addr, &token_id, amount_delta, 0).await?;
                leader_new += 1;
            }

            if activity.timestamp > latest_ts {
                latest_ts = activity.timestamp;
            }
        }

        if latest_ts > start_ts {
            db::set_poll_cursor(&db_pool, *leader_id, latest_ts).await?;
        }

        if leader_new > 0 {
            tracing::info!(
                leader_id = %leader_id,
                new_trades = leader_new,
                "Catch-up complete for leader"
            );
        }

        total_new += leader_new as u64;
    }

    tracing::info!(
        total_new_trades = total_new,
        "Catch-up complete for all leaders"
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn test_catchup_timestamp_calculation() {
        let now = chrono::Utc::now().timestamp();
        let lookback = 86_400i64;
        let start_ts = now - lookback;
        assert!(start_ts > 0);
        assert!(start_ts < now);
    }
}
