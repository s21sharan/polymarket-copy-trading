//! Data API position source for reading positions from the Polymarket Data API.
//!
//! Replaces the on-chain `balanceOfBatch()` RPC calls with free HTTP API calls.

use async_trait::async_trait;
use rust_decimal::Decimal;
use serde::Deserialize;

use crate::error::{ReconcilerError, Result};
use crate::types::{Outcome, PositionWithMarket};

use super::PositionSource;

/// Position record from the Polymarket Data API.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataApiPosition {
    pub asset: Option<String>,
    pub condition_id: Option<String>,
    pub size: Option<f64>,
    pub outcome: Option<String>,
}

/// Position source that reads from the Polymarket Data API.
pub struct DataApiPositionSource {
    base_url: String,
    client: reqwest::Client,
}

impl DataApiPositionSource {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.trim_end_matches('/').to_string(),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .expect("failed to build reqwest client"),
        }
    }

    async fn fetch_positions(&self, wallet_addr: &str) -> Result<Vec<DataApiPosition>> {
        let url = format!("{}/positions?user={}", self.base_url, wallet_addr);

        let response = self.client.get(&url).send().await.map_err(|e| {
            ReconcilerError::RpcError(format!("Data API request failed: {}", e))
        })?;

        if !response.status().is_success() {
            let status = response.status();
            let body = response.text().await.unwrap_or_default();
            return Err(ReconcilerError::RpcError(format!(
                "Data API returned {}: {}",
                status, body
            )));
        }

        let positions: Vec<DataApiPosition> = response.json().await.map_err(|e| {
            ReconcilerError::RpcError(format!("Failed to parse positions response: {}", e))
        })?;

        Ok(positions)
    }
}

fn parse_outcome(s: Option<&str>) -> Outcome {
    match s {
        Some("Yes") | Some("YES") => Outcome::Yes,
        Some("No") | Some("NO") => Outcome::No,
        _ => Outcome::Other,
    }
}

#[async_trait]
impl PositionSource for DataApiPositionSource {
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>> {
        let api_positions = self.fetch_positions(wallet_addr).await?;

        let positions = api_positions
            .into_iter()
            .filter_map(|p| {
                let size = p.size.unwrap_or(0.0);
                if size <= 0.01 {
                    return None;
                }

                let token_id = p.asset?;
                let market_id = p.condition_id.unwrap_or_default();
                let balance = Decimal::try_from(size).unwrap_or(Decimal::ZERO);
                let outcome = parse_outcome(p.outcome.as_deref());

                Some(PositionWithMarket {
                    owner_wallet_addr: wallet_addr.to_lowercase(),
                    token_id,
                    balance,
                    last_block: None,
                    market_id,
                    outcome,
                })
            })
            .collect();

        Ok(positions)
    }

    async fn get_balance(&self, wallet_addr: &str, token_id: &str) -> Result<Decimal> {
        let positions = self.get_positions(wallet_addr).await?;

        let balance = positions
            .iter()
            .find(|p| p.token_id == token_id)
            .map(|p| p.balance)
            .unwrap_or(Decimal::ZERO);

        Ok(balance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_parse_outcome() {
        assert_eq!(parse_outcome(Some("Yes")), Outcome::Yes);
        assert_eq!(parse_outcome(Some("YES")), Outcome::Yes);
        assert_eq!(parse_outcome(Some("No")), Outcome::No);
        assert_eq!(parse_outcome(Some("NO")), Outcome::No);
        assert_eq!(parse_outcome(Some("Draw")), Outcome::Other);
        assert_eq!(parse_outcome(None), Outcome::Other);
    }

    #[test]
    fn test_data_api_position_source_new() {
        let source = DataApiPositionSource::new("https://data-api.polymarket.com/");
        assert_eq!(source.base_url, "https://data-api.polymarket.com");

        let source2 = DataApiPositionSource::new("https://data-api.polymarket.com");
        assert_eq!(source2.base_url, "https://data-api.polymarket.com");
    }
}
