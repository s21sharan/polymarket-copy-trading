//! Handlers for the Discover page: whale trade feed and trader profiles.
//!
//! The whale feed queries the global Polymarket Data API `/trades` endpoint
//! to find large trades across ALL markets and traders — not just tracked leaders.

use axum::{
    extract::{Path, Query, State},
    response::Json,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::PgPool;
use std::str::FromStr;

use crate::discover_db::{self, SavedTradesQuery};
use crate::error::Result;
use crate::polymarket_client::{ActivityRecord, GlobalTradeRecord, PolymarketClient, PositionRecord};
use crate::types::{
    DiscoverTradesQuery, TraderPositionResponse, TraderProfileResponse, WhaleTradeResponse,
};

/// Filter global trade records by minimum USDC value (size * price).
fn filter_whale_trades(
    records: &[GlobalTradeRecord],
    min_usdc: f64,
) -> Vec<WhaleTradeResponse> {
    records
        .iter()
        .filter(|r| r.usdc_value() >= min_usdc)
        .map(|r| WhaleTradeResponse {
            trader_address: r.proxy_wallet.clone().unwrap_or_default(),
            trader_name: r.display_name(),
            market_question: r.title.clone().unwrap_or_else(|| "Unknown Market".to_string()),
            side: r.side.clone().unwrap_or_else(|| "UNKNOWN".to_string()),
            outcome: r.outcome.clone().unwrap_or_else(|| "Unknown".to_string()),
            usdc_size: r.usdc_value(),
            price: r.price.unwrap_or(0.0),
            timestamp: r.timestamp,
            tx_hash: r.transaction_hash.clone(),
            market_slug: r.slug.clone(),
            market_icon: r.icon.clone(),
        })
        .collect()
}

/// Get recent whale trades across ALL of Polymarket.
///
/// Fetches the most recent trades from the global Data API `/trades` endpoint,
/// across multiple pages (up to offset 3000), filters by minimum USDC value,
/// persists the filtered trades to `whale_trades` for historical retention,
/// and returns them sorted by timestamp descending.
pub async fn discover_recent_trades(
    State(pool): State<PgPool>,
    Query(params): Query<DiscoverTradesQuery>,
) -> Result<Json<Vec<WhaleTradeResponse>>> {
    let min_usdc = params.min_usdc.unwrap_or(15000.0);
    let limit = params.limit.unwrap_or(50) as usize;

    let client = PolymarketClient::new();

    // Fetch multiple pages in parallel to maximize coverage.
    // Each page = 1000 trades, ~30 seconds of activity.
    // 4 pages = ~4000 trades = ~2 minutes of coverage.
    let offsets: Vec<u32> = vec![0, 1000, 2000, 3000];
    let mut handles = Vec::new();

    for offset in offsets {
        let client = client.clone();
        handles.push(tokio::spawn(async move {
            client.get_global_trades(Some(1000), Some(offset)).await
        }));
    }

    // Collect raw records across all pages so we can (a) persist and (b) respond.
    let mut raw_records: Vec<GlobalTradeRecord> = Vec::new();
    for handle in handles {
        match handle.await {
            Ok(Ok(records)) => raw_records.extend(records),
            Ok(Err(e)) => tracing::warn!("Failed to fetch global trades page: {}", e),
            Err(e) => tracing::warn!("Task join error fetching trades: {}", e),
        }
    }

    // Filter to whale trades matching the requested threshold.
    let filtered_records: Vec<&GlobalTradeRecord> = raw_records
        .iter()
        .filter(|r| r.usdc_value() >= min_usdc)
        .collect();

    // Persist captured whale trades (best-effort — never block the response).
    let min_usdc_decimal = Decimal::from_str(&min_usdc.to_string()).unwrap_or(Decimal::ZERO);
    let owned_records: Vec<GlobalTradeRecord> =
        filtered_records.iter().map(|r| (*r).clone()).collect();
    match discover_db::save_whale_trades(
        &pool,
        &owned_records,
        min_usdc_decimal,
        "data_api_polling",
    )
    .await
    {
        Ok(n) if n > 0 => tracing::info!(inserted = n, "Persisted whale trades to archive"),
        Ok(_) => {}
        Err(e) => tracing::warn!(error = %e, "Failed to persist whale trades"),
    }

    // Build response list.
    let mut all_trades = filter_whale_trades(&raw_records, min_usdc);

    // Deduplicate by tx_hash (pages may overlap slightly)
    all_trades.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    all_trades.dedup_by(|a, b| {
        a.tx_hash.is_some() && a.tx_hash == b.tx_hash && a.trader_address == b.trader_address
    });

    all_trades.truncate(limit);

    Ok(Json(all_trades))
}

/// Query parameters for reading the saved whale trade archive.
#[derive(Debug, Clone, Deserialize)]
pub struct SavedTradesQueryParams {
    /// Min USDC value (filters the archive, does not re-filter the source).
    pub min_usdc: Option<f64>,
    /// Only return trades newer than this Unix timestamp (seconds).
    pub since_timestamp: Option<i64>,
    /// Filter by trader address.
    pub trader_address: Option<String>,
    /// Max rows (default 100, cap 1000).
    pub limit: Option<i64>,
}

/// Read saved whale trades from the archive. Unlike `/discover/recent-trades`,
/// this hits the DB and can return history beyond the Data API's ~2-minute window.
pub async fn get_saved_trades(
    State(pool): State<PgPool>,
    Query(params): Query<SavedTradesQueryParams>,
) -> Result<Json<Vec<WhaleTradeResponse>>> {
    let query = SavedTradesQuery {
        min_usdc: params
            .min_usdc
            .and_then(|v| Decimal::from_str(&v.to_string()).ok()),
        since_timestamp: params.since_timestamp,
        trader_address: params.trader_address,
        limit: params.limit,
    };

    let trades = discover_db::get_saved_whale_trades(&pool, &query).await?;
    Ok(Json(trades))
}

/// Compute a trader profile from raw activity and position records.
fn compute_profile(
    address: String,
    trades: &[ActivityRecord],
    positions: &[PositionRecord],
) -> TraderProfileResponse {
    let total_trades = trades.len() as u64;
    let total_volume_usdc: f64 = trades.iter().filter_map(|t| t.usdc_size).sum();
    let avg_trade_size_usdc = if total_trades > 0 {
        total_volume_usdc / total_trades as f64
    } else {
        0.0
    };
    let largest_trade_usdc = trades
        .iter()
        .filter_map(|t| t.usdc_size)
        .fold(0.0_f64, f64::max);

    let realized_pnl: f64 = positions.iter().filter_map(|p| p.realized_pnl).sum();
    let total_pnl: f64 = positions.iter().filter_map(|p| p.total_pnl).sum();

    let positions_with_pnl: Vec<&_> = positions
        .iter()
        .filter(|p| p.total_pnl.is_some())
        .collect();
    let winning_positions = positions_with_pnl
        .iter()
        .filter(|p| p.total_pnl.unwrap_or(0.0) > 0.0)
        .count();
    let win_rate = if !positions_with_pnl.is_empty() {
        winning_positions as f64 / positions_with_pnl.len() as f64
    } else {
        0.0
    };

    let active_positions = positions
        .iter()
        .filter(|p| p.size.unwrap_or(0.0).abs() > 0.001)
        .count() as u64;

    let position_responses: Vec<TraderPositionResponse> = positions
        .iter()
        .filter(|p| p.size.unwrap_or(0.0).abs() > 0.001)
        .map(|p| TraderPositionResponse {
            market_question: p.title.clone().unwrap_or_else(|| "Unknown Market".to_string()),
            outcome: p.outcome.clone().unwrap_or_else(|| "Unknown".to_string()),
            size: p.size.unwrap_or(0.0),
            avg_price: p.avg_price.unwrap_or(0.0),
            cur_price: p.cur_price.unwrap_or(0.0),
            pnl: p.total_pnl.unwrap_or(0.0),
            current_value: p.current_value.unwrap_or(0.0),
        })
        .collect();

    let recent_trades: Vec<WhaleTradeResponse> = trades
        .iter()
        .take(50)
        .map(|t| WhaleTradeResponse {
            trader_address: t.proxy_wallet.clone().unwrap_or_default(),
            trader_name: t.proxy_wallet.clone().unwrap_or_default(),
            market_question: t.title.clone().unwrap_or_else(|| "Unknown Market".to_string()),
            side: t.side.clone().unwrap_or_else(|| "UNKNOWN".to_string()),
            outcome: t.outcome.clone().unwrap_or_else(|| "Unknown".to_string()),
            usdc_size: t.usdc_size.unwrap_or(0.0),
            price: t.price.unwrap_or(0.0),
            timestamp: t.timestamp,
            tx_hash: t.transaction_hash.clone(),
            market_slug: None,
            market_icon: None,
        })
        .collect();

    TraderProfileResponse {
        address,
        total_trades,
        total_volume_usdc,
        realized_pnl,
        total_pnl,
        win_rate,
        avg_trade_size_usdc,
        largest_trade_usdc,
        active_positions,
        positions: position_responses,
        recent_trades,
    }
}

/// Get a trader's profile with stats, positions, and recent trades.
pub async fn get_trader_profile(
    Path(address): Path<String>,
) -> Result<Json<TraderProfileResponse>> {
    let client = PolymarketClient::new();

    let trades_fut = client.get_activity(&address, Some(500));
    let positions_fut = client.get_positions(&address);

    let (trades_result, positions_result) = tokio::join!(trades_fut, positions_fut);

    let trades = trades_result.unwrap_or_default();
    let positions = positions_result.unwrap_or_default();

    let profile = compute_profile(address, &trades, &positions);

    Ok(Json(profile))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_global_trade(size: f64, price: f64, timestamp: i64, name: &str) -> GlobalTradeRecord {
        GlobalTradeRecord {
            proxy_wallet: Some("0xtrader".to_string()),
            side: Some("BUY".to_string()),
            asset: Some("token1".to_string()),
            condition_id: Some("0xcond".to_string()),
            size: Some(size),
            price: Some(price),
            timestamp,
            title: Some("Test Market".to_string()),
            slug: Some("test-market".to_string()),
            icon: Some("https://icon.png".to_string()),
            event_slug: Some("test-event".to_string()),
            outcome: Some("Yes".to_string()),
            outcome_index: Some(0),
            name: Some(name.to_string()),
            pseudonym: Some("Cool-Fish".to_string()),
            transaction_hash: Some(format!("0xtx_{}", timestamp)),
        }
    }

    fn make_activity(usdc_size: f64, side: &str, timestamp: i64) -> ActivityRecord {
        ActivityRecord {
            proxy_wallet: Some("0xtrader".to_string()),
            timestamp,
            condition_id: None,
            activity_type: Some("TRADE".to_string()),
            size: Some(usdc_size / 0.5),
            usdc_size: Some(usdc_size),
            transaction_hash: Some(format!("0xtx_{}", timestamp)),
            price: Some(0.5),
            asset: Some("token1".to_string()),
            side: Some(side.to_string()),
            outcome_index: Some(0),
            title: Some("Test Market".to_string()),
            outcome: Some("Yes".to_string()),
        }
    }

    fn make_position(size: f64, total_pnl: f64, realized_pnl: f64) -> PositionRecord {
        PositionRecord {
            proxy_wallet: Some("0xtrader".to_string()),
            asset: Some("token1".to_string()),
            condition_id: Some("0xcond".to_string()),
            size: Some(size),
            avg_price: Some(0.40),
            cur_price: Some(0.60),
            current_value: Some(size * 0.60),
            cash_pnl: Some(0.0),
            realized_pnl: Some(realized_pnl),
            total_pnl: Some(total_pnl),
            initial_value: Some(size * 0.40),
            outcome: Some("Yes".to_string()),
            outcome_index: Some(0),
            title: Some("Test Market".to_string()),
        }
    }

    #[test]
    fn test_filter_whale_trades_by_usdc_value() {
        let records = vec![
            make_global_trade(100.0, 0.50, 1000, "small"),    // $50
            make_global_trade(30000.0, 0.60, 2000, "whale1"),  // $18,000
            make_global_trade(50000.0, 0.80, 3000, "whale2"),  // $40,000
            make_global_trade(20000.0, 0.70, 4000, "medium"),  // $14,000
        ];

        let result = filter_whale_trades(&records, 15_000.0);
        assert_eq!(result.len(), 2);
        assert!((result[0].usdc_size - 18_000.0).abs() < 0.01);
        assert!((result[1].usdc_size - 40_000.0).abs() < 0.01);
    }

    #[test]
    fn test_filter_whale_trades_includes_trader_name() {
        let records = vec![make_global_trade(50000.0, 0.50, 1000, "bigwhale")];

        let result = filter_whale_trades(&records, 1000.0);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].trader_name, "bigwhale");
        assert_eq!(result[0].market_slug.as_deref(), Some("test-market"));
        assert_eq!(result[0].market_icon.as_deref(), Some("https://icon.png"));
    }

    #[test]
    fn test_filter_whale_trades_empty() {
        let result = filter_whale_trades(&[], 15_000.0);
        assert!(result.is_empty());
    }

    #[test]
    fn test_filter_whale_trades_zero_min() {
        let records = vec![
            make_global_trade(10.0, 0.50, 1000, "tiny"),  // $5
        ];
        let result = filter_whale_trades(&records, 0.0);
        assert_eq!(result.len(), 1);
    }

    #[test]
    fn test_compute_profile_basic_stats() {
        let trades = vec![
            make_activity(10_000.0, "BUY", 1000),
            make_activity(20_000.0, "BUY", 2000),
            make_activity(30_000.0, "SELL", 3000),
        ];
        let positions = vec![
            make_position(100.0, 50.0, 30.0),
            make_position(200.0, -20.0, -10.0),
            make_position(150.0, 80.0, 60.0),
        ];

        let profile = compute_profile("0xtest".to_string(), &trades, &positions);

        assert_eq!(profile.total_trades, 3);
        assert_eq!(profile.total_volume_usdc, 60_000.0);
        assert_eq!(profile.avg_trade_size_usdc, 20_000.0);
        assert_eq!(profile.largest_trade_usdc, 30_000.0);
        assert_eq!(profile.realized_pnl, 80.0);
        assert_eq!(profile.total_pnl, 110.0);
        assert_eq!(profile.active_positions, 3);
    }

    #[test]
    fn test_compute_profile_win_rate() {
        let positions = vec![
            make_position(100.0, 50.0, 30.0),   // win
            make_position(100.0, -20.0, -10.0),  // loss
            make_position(100.0, 30.0, 20.0),    // win
            make_position(100.0, -5.0, -2.0),    // loss
        ];

        let profile = compute_profile("0xtest".to_string(), &[], &positions);
        assert!((profile.win_rate - 0.5).abs() < 0.001);
    }

    #[test]
    fn test_compute_profile_empty_data() {
        let profile = compute_profile("0xtest".to_string(), &[], &[]);

        assert_eq!(profile.total_trades, 0);
        assert_eq!(profile.total_volume_usdc, 0.0);
        assert_eq!(profile.win_rate, 0.0);
        assert_eq!(profile.active_positions, 0);
        assert!(profile.positions.is_empty());
        assert!(profile.recent_trades.is_empty());
    }

    #[test]
    fn test_compute_profile_filters_zero_size_positions() {
        let positions = vec![
            make_position(100.0, 50.0, 30.0),
            make_position(0.0, 10.0, 10.0),
            make_position(0.0001, 5.0, 5.0),
        ];

        let profile = compute_profile("0xtest".to_string(), &[], &positions);
        assert_eq!(profile.active_positions, 1);
        assert_eq!(profile.positions.len(), 1);
        assert_eq!(profile.total_pnl, 65.0);
    }

    #[test]
    fn test_compute_profile_caps_recent_trades_at_50() {
        let trades: Vec<ActivityRecord> = (0..100)
            .map(|i| make_activity(1000.0, "BUY", i))
            .collect();

        let profile = compute_profile("0xtest".to_string(), &trades, &[]);
        assert_eq!(profile.total_trades, 100);
        assert_eq!(profile.recent_trades.len(), 50);
    }
}
