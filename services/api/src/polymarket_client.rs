//! Polymarket Data API client for whale trade discovery and trader profiling.
//!
//! Uses the free, public Polymarket Data API (no auth required):
//! - `GET /trades?limit=N` — global recent trades across all markets
//! - `GET /activity?user={address}&type=TRADE` — trade history for a specific wallet
//! - `GET /positions?user={address}` — current positions with PnL

use serde::Deserialize;
use std::time::Duration;

use crate::error::{ApiError, Result};

const DEFAULT_DATA_API_URL: &str = "https://data-api.polymarket.com";

/// A trade record from the global `/trades` endpoint.
/// This returns trades across ALL markets and ALL users.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalTradeRecord {
    pub proxy_wallet: Option<String>,
    pub side: Option<String>,
    pub asset: Option<String>,
    pub condition_id: Option<String>,
    pub size: Option<f64>,
    pub price: Option<f64>,
    pub timestamp: i64,
    pub title: Option<String>,
    pub slug: Option<String>,
    pub icon: Option<String>,
    pub event_slug: Option<String>,
    pub outcome: Option<String>,
    pub outcome_index: Option<i32>,
    pub name: Option<String>,
    pub pseudonym: Option<String>,
    pub transaction_hash: Option<String>,
}

impl GlobalTradeRecord {
    /// Compute USDC value of the trade (size * price).
    pub fn usdc_value(&self) -> f64 {
        let size = self.size.unwrap_or(0.0);
        let price = self.price.unwrap_or(0.0);
        size * price
    }

    /// Get a display name for the trader.
    pub fn display_name(&self) -> String {
        if let Some(name) = &self.name {
            if !name.is_empty() && !name.starts_with("0x") {
                return name.clone();
            }
        }
        if let Some(pseudo) = &self.pseudonym {
            if !pseudo.is_empty() {
                return pseudo.clone();
            }
        }
        self.proxy_wallet
            .as_deref()
            .unwrap_or("Unknown")
            .to_string()
    }
}

/// Trade activity record from the Polymarket Data API.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityRecord {
    pub proxy_wallet: Option<String>,
    pub timestamp: i64,
    pub condition_id: Option<String>,
    #[serde(rename = "type")]
    pub activity_type: Option<String>,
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

/// Position record from the Polymarket Data API.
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
    pub initial_value: Option<f64>,
    pub outcome: Option<String>,
    pub outcome_index: Option<i32>,
    pub title: Option<String>,
}

/// HTTP client for the Polymarket Data API.
#[derive(Clone)]
pub struct PolymarketClient {
    base_url: String,
    client: reqwest::Client,
}

impl PolymarketClient {
    pub fn new() -> Self {
        let base_url = std::env::var("POLYMARKET_DATA_API_URL")
            .unwrap_or_else(|_| DEFAULT_DATA_API_URL.to_string());
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            client: reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("failed to build reqwest client"),
        }
    }

    /// Fetch recent trades across ALL markets and users.
    ///
    /// Polls `GET /trades?limit=N` which returns the most recent trades globally.
    /// Max offset is 3000 (so max 4000 trades reachable). Trades are returned
    /// in reverse chronological order (newest first).
    pub async fn get_global_trades(
        &self,
        limit: Option<u32>,
        offset: Option<u32>,
    ) -> Result<Vec<GlobalTradeRecord>> {
        let lim = limit.unwrap_or(1000).min(1000);
        let off = offset.unwrap_or(0).min(3000);
        let url = format!(
            "{}/trades?limit={}&offset={}",
            self.base_url, lim, off
        );

        tracing::debug!(url = %url, "Fetching global trades from Data API");

        let response = self.client.get(&url).send().await.map_err(|e| {
            ApiError::Internal(format!("Polymarket trades request failed: {}", e))
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(ApiError::Internal(format!(
                "Polymarket trades API returned {}: {}",
                status, body
            )));
        }

        let records: Vec<GlobalTradeRecord> = response.json().await.map_err(|e| {
            ApiError::Internal(format!("Failed to parse trades response: {}", e))
        })?;

        Ok(records)
    }

    /// Fetch recent trade activity for a wallet, sorted by timestamp descending.
    pub async fn get_activity(
        &self,
        wallet_address: &str,
        limit: Option<u32>,
    ) -> Result<Vec<ActivityRecord>> {
        let lim = limit.unwrap_or(500);
        let url = format!(
            "{}/activity?user={}&type=TRADE&sortBy=TIMESTAMP&sortDirection=DESC&limit={}",
            self.base_url, wallet_address, lim
        );

        let response = self.client.get(&url).send().await.map_err(|e| {
            ApiError::Internal(format!("Polymarket activity request failed: {}", e))
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(ApiError::Internal(format!(
                "Polymarket activity API returned {}: {}",
                status, body
            )));
        }

        let records: Vec<ActivityRecord> = response.json().await.map_err(|e| {
            ApiError::Internal(format!("Failed to parse activity response: {}", e))
        })?;

        Ok(records)
    }

    /// Fetch current positions for a wallet.
    pub async fn get_positions(&self, wallet_address: &str) -> Result<Vec<PositionRecord>> {
        let url = format!("{}/positions?user={}", self.base_url, wallet_address);

        let response = self.client.get(&url).send().await.map_err(|e| {
            ApiError::Internal(format!("Polymarket positions request failed: {}", e))
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(ApiError::Internal(format!(
                "Polymarket positions API returned {}: {}",
                status, body
            )));
        }

        let records: Vec<PositionRecord> = response.json().await.map_err(|e| {
            ApiError::Internal(format!("Failed to parse positions response: {}", e))
        })?;

        Ok(records)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_client_creation() {
        let client = PolymarketClient::new();
        assert!(client.base_url.starts_with("https://"));
        assert!(!client.base_url.ends_with('/'));
    }

    #[test]
    fn test_activity_record_deserialization() {
        let json = r#"{
            "proxyWallet": "0xabc123",
            "timestamp": 1700000000,
            "conditionId": "0xcond",
            "type": "TRADE",
            "size": 100.5,
            "usdcSize": 50.25,
            "transactionHash": "0xtx",
            "price": 0.50,
            "asset": "token123",
            "side": "BUY",
            "outcomeIndex": 0,
            "title": "Will BTC hit $100k?",
            "outcome": "Yes"
        }"#;

        let record: ActivityRecord = serde_json::from_str(json).unwrap();
        assert_eq!(record.proxy_wallet.as_deref(), Some("0xabc123"));
        assert_eq!(record.timestamp, 1700000000);
        assert_eq!(record.usdc_size, Some(50.25));
        assert_eq!(record.side.as_deref(), Some("BUY"));
        assert_eq!(record.title.as_deref(), Some("Will BTC hit $100k?"));
    }

    #[test]
    fn test_activity_record_missing_optional_fields() {
        let json = r#"{
            "timestamp": 1700000000,
            "type": "TRADE"
        }"#;

        let record: ActivityRecord = serde_json::from_str(json).unwrap();
        assert_eq!(record.timestamp, 1700000000);
        assert!(record.proxy_wallet.is_none());
        assert!(record.usdc_size.is_none());
        assert!(record.side.is_none());
        assert!(record.title.is_none());
    }

    #[test]
    fn test_position_record_deserialization() {
        let json = r#"{
            "proxyWallet": "0xabc",
            "asset": "token1",
            "conditionId": "0xcond",
            "size": 200.0,
            "avgPrice": 0.45,
            "curPrice": 0.60,
            "currentValue": 120.0,
            "cashPnl": 10.0,
            "realizedPnl": 5.0,
            "totalPnl": 30.0,
            "initialValue": 90.0,
            "outcome": "Yes",
            "outcomeIndex": 0,
            "title": "Some Market"
        }"#;

        let record: PositionRecord = serde_json::from_str(json).unwrap();
        assert_eq!(record.size, Some(200.0));
        assert_eq!(record.avg_price, Some(0.45));
        assert_eq!(record.total_pnl, Some(30.0));
        assert_eq!(record.title.as_deref(), Some("Some Market"));
    }

    #[test]
    fn test_position_record_missing_optional_fields() {
        let json = r#"{}"#;
        let record: PositionRecord = serde_json::from_str(json).unwrap();
        assert!(record.proxy_wallet.is_none());
        assert!(record.size.is_none());
        assert!(record.total_pnl.is_none());
    }

    #[test]
    fn test_global_trade_record_deserialization() {
        let json = r#"{
            "proxyWallet": "0xabc",
            "side": "BUY",
            "asset": "12345",
            "conditionId": "0xcond",
            "size": 100.5,
            "price": 0.60,
            "timestamp": 1776122217,
            "title": "Will BTC hit $150k?",
            "slug": "btc-150k",
            "icon": "https://img.png",
            "eventSlug": "btc-150k",
            "outcome": "Yes",
            "outcomeIndex": 0,
            "name": "whaletrader",
            "pseudonym": "Big-Fish",
            "transactionHash": "0xtx123"
        }"#;

        let record: GlobalTradeRecord = serde_json::from_str(json).unwrap();
        assert_eq!(record.proxy_wallet.as_deref(), Some("0xabc"));
        assert_eq!(record.name.as_deref(), Some("whaletrader"));
        assert_eq!(record.pseudonym.as_deref(), Some("Big-Fish"));
        assert!((record.usdc_value() - 60.3).abs() < 0.01);
        assert_eq!(record.display_name(), "whaletrader");
    }

    #[test]
    fn test_global_trade_usdc_value() {
        let json = r#"{"timestamp": 0, "size": 200.0, "price": 0.50}"#;
        let record: GlobalTradeRecord = serde_json::from_str(json).unwrap();
        assert!((record.usdc_value() - 100.0).abs() < 0.001);
    }

    #[test]
    fn test_global_trade_display_name_fallbacks() {
        // Has name
        let json = r#"{"timestamp": 0, "name": "trader1", "pseudonym": "Cool-Name", "proxyWallet": "0xabc"}"#;
        let r: GlobalTradeRecord = serde_json::from_str(json).unwrap();
        assert_eq!(r.display_name(), "trader1");

        // Name starts with 0x, falls through to pseudonym
        let json = r#"{"timestamp": 0, "name": "0xabc123-456", "pseudonym": "Cool-Name"}"#;
        let r: GlobalTradeRecord = serde_json::from_str(json).unwrap();
        assert_eq!(r.display_name(), "Cool-Name");

        // No name or pseudonym, falls through to wallet
        let json = r#"{"timestamp": 0, "proxyWallet": "0xdeadbeef"}"#;
        let r: GlobalTradeRecord = serde_json::from_str(json).unwrap();
        assert_eq!(r.display_name(), "0xdeadbeef");
    }
}
