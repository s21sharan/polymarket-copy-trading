//! Polymarket Data API client.
//!
//! Queries the free, public Polymarket Data API for leader trade activity
//! and positions. No authentication required.
//!
//! Endpoints used:
//! - `GET /activity?user={address}&type=TRADE` - Leader trade history
//! - `GET /positions?user={address}` - Current positions

use rust_decimal::Decimal;
use serde::Deserialize;

use crate::error::{ChainWatcherError, Result};
use crate::types::Outcome;

pub const DEFAULT_DATA_API_URL: &str = "https://data-api.polymarket.com";

/// A trade activity record from the Polymarket Data API `/activity` endpoint.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRecord {
    pub proxy_wallet: Option<String>,
    pub timestamp: i64,
    pub condition_id: Option<String>,
    #[serde(rename = "type")]
    pub activity_type: String,
    pub size: Option<f64>,
    pub usdc_size: Option<f64>,
    pub transaction_hash: Option<String>,
    pub price: Option<f64>,
    pub asset: Option<String>,
    pub side: Option<String>,
    pub outcome_index: Option<i32>,
    pub title: Option<String>,
    pub outcome: Option<String>,
}

impl ActivityRecord {
    /// Convert the side + size into a signed amount_delta.
    /// BUY → positive, SELL → negative.
    pub fn amount_delta(&self) -> Decimal {
        let size = Decimal::try_from(self.size.unwrap_or(0.0)).unwrap_or(Decimal::ZERO);
        match self.side.as_deref() {
            Some("SELL") => -size,
            _ => size,
        }
    }

    /// Parse the outcome string into our Outcome enum.
    pub fn parsed_outcome(&self) -> Outcome {
        match self.outcome.as_deref() {
            Some("Yes") | Some("YES") => Outcome::Yes,
            Some("No") | Some("NO") => Outcome::No,
            _ => Outcome::Other,
        }
    }

    /// Deduplication key: tx_hash alone (log_index not available from API).
    /// Falls back to tx_hash + asset for multi-token txs.
    pub fn dedup_key(&self) -> String {
        let tx = self
            .transaction_hash
            .as_deref()
            .unwrap_or("unknown");
        let asset = self.asset.as_deref().unwrap_or("");
        format!("{}:{}", tx, asset)
    }
}

/// A position record from the Data API `/positions` endpoint.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PositionRecord {
    pub proxy_wallet: Option<String>,
    pub asset: Option<String>,
    pub condition_id: Option<String>,
    pub size: Option<f64>,
    pub avg_price: Option<f64>,
    pub cur_price: Option<f64>,
    pub current_value: Option<f64>,
    pub cash_pnl: Option<f64>,
    pub realized_pnl: Option<f64>,
    pub total_pnl: Option<f64>,
    pub outcome: Option<String>,
    pub outcome_index: Option<i32>,
}

/// HTTP client for the Polymarket Data API.
pub struct DataApiClient {
    base_url: String,
    client: reqwest::Client,
}

impl DataApiClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("failed to build reqwest client"),
        }
    }

    /// Fetch trade activity for a wallet address.
    ///
    /// `start` is a Unix timestamp; only trades with timestamp > start are returned.
    /// Results are sorted by timestamp ascending so we can process in order.
    pub async fn get_activity(
        &self,
        wallet_address: &str,
        start: Option<i64>,
        limit: Option<u32>,
    ) -> Result<Vec<ActivityRecord>> {
        let mut url = format!(
            "{}/activity?user={}&type=TRADE&sortBy=TIMESTAMP&sortDirection=ASC",
            self.base_url, wallet_address
        );

        if let Some(ts) = start {
            url.push_str(&format!("&start={}", ts));
        }

        let lim = limit.unwrap_or(500);
        url.push_str(&format!("&limit={}", lim));

        tracing::debug!(url = %url, "Fetching activity from Data API");

        let response = self.client.get(&url).send().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("Activity request failed: {}", e))
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(ChainWatcherError::PolymarketApi(format!(
                "Activity API returned {}: {}",
                status, body
            )));
        }

        let records: Vec<ActivityRecord> = response.json().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("Failed to parse activity response: {}", e))
        })?;

        Ok(records)
    }

    /// Fetch current positions for a wallet address.
    pub async fn get_positions(&self, wallet_address: &str) -> Result<Vec<PositionRecord>> {
        let url = format!(
            "{}/positions?user={}",
            self.base_url, wallet_address
        );

        tracing::debug!(url = %url, "Fetching positions from Data API");

        let response = self.client.get(&url).send().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("Positions request failed: {}", e))
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(ChainWatcherError::PolymarketApi(format!(
                "Positions API returned {}: {}",
                status, body
            )));
        }

        let records: Vec<PositionRecord> = response.json().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!(
                "Failed to parse positions response: {}",
                e
            ))
        })?;

        Ok(records)
    }

    /// Health check: verify the Data API is reachable.
    pub async fn health_check(&self) -> Result<bool> {
        let url = format!("{}/activity?user=0x0000000000000000000000000000000000000000&limit=1", self.base_url);

        match self.client.get(&url).send().await {
            Ok(resp) => Ok(resp.status().is_success()),
            Err(_) => Ok(false),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_activity_record_amount_delta_buy() {
        let record = ActivityRecord {
            proxy_wallet: None,
            timestamp: 1000,
            condition_id: None,
            activity_type: "TRADE".to_string(),
            size: Some(100.0),
            usdc_size: Some(95.0),
            transaction_hash: Some("0xabc".to_string()),
            price: Some(0.95),
            asset: Some("token123".to_string()),
            side: Some("BUY".to_string()),
            outcome_index: Some(0),
            title: None,
            outcome: Some("Yes".to_string()),
        };

        let delta = record.amount_delta();
        assert!(delta > Decimal::ZERO);
    }

    #[test]
    fn test_activity_record_amount_delta_sell() {
        let record = ActivityRecord {
            proxy_wallet: None,
            timestamp: 1000,
            condition_id: None,
            activity_type: "TRADE".to_string(),
            size: Some(50.0),
            usdc_size: Some(48.0),
            transaction_hash: Some("0xdef".to_string()),
            price: Some(0.96),
            asset: Some("token456".to_string()),
            side: Some("SELL".to_string()),
            outcome_index: Some(1),
            title: None,
            outcome: Some("No".to_string()),
        };

        let delta = record.amount_delta();
        assert!(delta < Decimal::ZERO);
    }

    #[test]
    fn test_activity_record_parsed_outcome() {
        let mut record = ActivityRecord {
            proxy_wallet: None,
            timestamp: 0,
            condition_id: None,
            activity_type: "TRADE".to_string(),
            size: None,
            usdc_size: None,
            transaction_hash: None,
            price: None,
            asset: None,
            side: None,
            outcome_index: None,
            title: None,
            outcome: Some("Yes".to_string()),
        };
        assert_eq!(record.parsed_outcome(), Outcome::Yes);

        record.outcome = Some("No".to_string());
        assert_eq!(record.parsed_outcome(), Outcome::No);

        record.outcome = Some("Draw".to_string());
        assert_eq!(record.parsed_outcome(), Outcome::Other);

        record.outcome = None;
        assert_eq!(record.parsed_outcome(), Outcome::Other);
    }

    #[test]
    fn test_activity_record_dedup_key() {
        let record = ActivityRecord {
            proxy_wallet: None,
            timestamp: 0,
            condition_id: None,
            activity_type: "TRADE".to_string(),
            size: None,
            usdc_size: None,
            transaction_hash: Some("0xabc123".to_string()),
            price: None,
            asset: Some("token789".to_string()),
            side: None,
            outcome_index: None,
            title: None,
            outcome: None,
        };

        assert_eq!(record.dedup_key(), "0xabc123:token789");
    }

    #[test]
    fn test_data_api_client_new() {
        let client = DataApiClient::new("https://data-api.polymarket.com/");
        assert_eq!(client.base_url, "https://data-api.polymarket.com");

        let client2 = DataApiClient::new("https://data-api.polymarket.com");
        assert_eq!(client2.base_url, "https://data-api.polymarket.com");
    }
}
