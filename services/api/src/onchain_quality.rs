//! Trade timestamp fetcher using the Polymarket Data API.
//!
//! When the database has insufficient leader_deltas (e.g. a freshly-pasted address),
//! queries the free Polymarket Data API for recent trade activity instead of
//! making expensive Polygon RPC calls.

use chrono::{DateTime, Utc};
use serde::Deserialize;

use crate::error::{ApiError, Result};

const DEFAULT_DATA_API_URL: &str = "https://data-api.polymarket.com";

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ActivityRecord {
    timestamp: i64,
}

/// Fetch recent trade timestamps for a wallet from the Polymarket Data API.
///
/// Returns UTC timestamps of trades, sorted chronologically.
pub async fn fetch_onchain_trade_timestamps(
    wallet_address: &str,
) -> Result<Vec<DateTime<Utc>>> {
    let data_api_url = std::env::var("POLYMARKET_DATA_API_URL")
        .unwrap_or_else(|_| DEFAULT_DATA_API_URL.to_string());

    let url = format!(
        "{}/activity?user={}&type=TRADE&sortBy=TIMESTAMP&sortDirection=ASC&limit=500",
        data_api_url, wallet_address
    );

    let client = reqwest::Client::new();
    let response = client.get(&url).send().await.map_err(|e| {
        ApiError::Internal(format!("Data API request failed: {}", e))
    })?;

    if !response.status().is_success() {
        let status = response.status();
        return Err(ApiError::Internal(format!(
            "Data API returned status: {}",
            status
        )));
    }

    let records: Vec<ActivityRecord> = response.json().await.map_err(|e| {
        ApiError::Internal(format!("Failed to parse Data API response: {}", e))
    })?;

    let timestamps: Vec<DateTime<Utc>> = records
        .iter()
        .filter_map(|r| {
            DateTime::from_timestamp(r.timestamp, 0)
        })
        .collect();

    Ok(timestamps)
}
