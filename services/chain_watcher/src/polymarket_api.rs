//! Polymarket API client for fetching market and token information.

use reqwest::Client;
use serde::Deserialize;
use sqlx::PgPool;
use std::sync::Arc;

use crate::db;
use crate::error::{ChainWatcherError, Result};
use crate::types::{MarketTokenInfo, Outcome};

/// Polymarket API client.
pub struct PolymarketClient {
    /// Base URL for the Polymarket CLOB API.
    base_url: String,

    /// HTTP client.
    client: Client,

    /// Database pool for caching results.
    db_pool: Arc<PgPool>,
}

/// Market response from Polymarket API.
#[derive(Debug, Deserialize)]
struct MarketResponse {
    /// Condition ID (market ID).
    condition_id: String,

    /// Market question (human-readable name).
    question: Option<String>,

    /// True when matched on the NegRisk CTF Exchange (affects EIP-712 domain).
    #[serde(default)]
    neg_risk: bool,

    /// Maker fee in basis points. Most markets are 0; some charge up to 1000 (10%).
    #[serde(default)]
    maker_base_fee: i32,

    /// Tokens in this market.
    tokens: Option<Vec<TokenInfo>>,
}

/// Token info from Polymarket API.
#[derive(Debug, Deserialize)]
struct TokenInfo {
    /// Token ID.
    token_id: String,

    /// Outcome (e.g., "Yes", "No").
    outcome: Option<String>,
}

impl PolymarketClient {
    /// Create a new Polymarket API client.
    pub fn new(base_url: &str, db_pool: Arc<PgPool>) -> Self {
        Self {
            base_url: base_url.to_string(),
            client: Client::new(),
            db_pool,
        }
    }

    /// Get market info by token ID.
    ///
    /// First checks the local database cache, then queries the Polymarket API
    /// if not found. Results are cached in the database for future lookups.
    pub async fn get_market_by_token(&self, token_id: &str) -> Result<MarketTokenInfo> {
        // First, check the local database
        if let Some(info) = db::lookup_market_token(&self.db_pool, token_id).await? {
            return Ok(info);
        }

        // Not in database, query Polymarket API
        let info = self.fetch_from_api(token_id).await?;

        // Cache in database
        self.cache_market_token(&info).await?;

        Ok(info)
    }

    /// Ensure a market token exists in the database, fetching from API if needed.
    pub async fn ensure_market_token(&self, token_id: &str) -> Result<MarketTokenInfo> {
        self.get_market_by_token(token_id).await
    }

    /// Fetch market info from the Polymarket API.
    async fn fetch_from_api(&self, token_id: &str) -> Result<MarketTokenInfo> {
        // Polymarket CLOB API endpoint for market lookup
        // Try the markets endpoint with token_id filter
        let url = format!("{}/markets?token_id={}", self.base_url, token_id);

        tracing::debug!(url = %url, "Fetching market info from Polymarket API");

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ChainWatcherError::PolymarketApi(format!("Request failed: {}", e)))?;

        if !response.status().is_success() {
            // Try alternative endpoint
            return self.fetch_from_gamma_api(token_id).await;
        }

        // The API returns {"data": [...]} wrapper
        #[derive(Deserialize)]
        struct ApiResponse {
            data: Vec<MarketResponse>,
        }

        let api_response: ApiResponse = response.json().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("Failed to parse response: {}", e))
        })?;

        let markets = api_response.data;

        // Find the market containing this token
        for market in markets {
            if let Some(tokens) = &market.tokens {
                for token in tokens {
                    if token.token_id == token_id {
                        let outcome = match token.outcome.as_deref() {
                            Some("Yes") | Some("YES") => Outcome::Yes,
                            Some("No") | Some("NO") => Outcome::No,
                            _ => Outcome::Other,
                        };

                        return Ok(MarketTokenInfo {
                            token_id: token_id.to_string(),
                            market_id: market.condition_id.clone(),
                            outcome,
                            question: market.question.clone(),
                            neg_risk: market.neg_risk,
                            maker_fee_base_points: market.maker_base_fee,
                        });
                    }
                }
            }
        }

        // Fallback: Try gamma API
        self.fetch_from_gamma_api(token_id).await
    }

    /// Fetch from Polymarket Gamma API (alternative endpoint).
    async fn fetch_from_gamma_api(&self, token_id: &str) -> Result<MarketTokenInfo> {
        let url = format!(
            "https://gamma-api.polymarket.com/markets?clob_token_ids={}",
            token_id
        );

        tracing::debug!(url = %url, "Fetching from Gamma API");

        let response = self.client.get(&url).send().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("Gamma API request failed: {}", e))
        })?;

        if !response.status().is_success() {
            return Err(ChainWatcherError::PolymarketApi(format!(
                "Gamma API returned status: {}",
                response.status()
            )));
        }

        // Gamma API uses camelCase and stringified JSON arrays
        #[derive(Debug, Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct GammaMarket {
            condition_id: Option<String>,
            question: Option<String>,
            /// Stringified JSON array of token IDs: "[\"token1\", \"token2\"]"
            clob_token_ids: Option<String>,
            /// Stringified JSON array of outcomes: "[\"Yes\", \"No\"]"
            outcomes: Option<String>,
            /// True when matched on the NegRisk CTF Exchange.
            #[serde(default)]
            neg_risk: bool,
        }

        let markets: Vec<GammaMarket> = response.json().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("Failed to parse Gamma response: {}", e))
        })?;

        for market in markets {
            // Parse stringified JSON arrays
            let token_ids: Vec<String> = market
                .clob_token_ids
                .as_ref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();

            let outcomes: Vec<String> = market
                .outcomes
                .as_ref()
                .and_then(|s| serde_json::from_str(s).ok())
                .unwrap_or_default();

            // Find token index and match with outcome
            if let Some(idx) = token_ids.iter().position(|t| t == token_id) {
                let outcome_str = outcomes.get(idx).map(|s| s.as_str());
                let outcome = match outcome_str {
                    Some("Yes") | Some("YES") => Outcome::Yes,
                    Some("No") | Some("NO") => Outcome::No,
                    _ => Outcome::Other,
                };

                let market_id = market
                    .condition_id
                    .clone()
                    .unwrap_or_else(|| format!("unknown_{}", &token_id[..8.min(token_id.len())]));

                // Gamma doesn't expose the maker fee; fetch it from CLOB when possible.
                // Failure here is non-fatal — we fall back to 0, which matches most markets.
                let maker_fee = if let Some(cid) = market.condition_id.as_ref() {
                    self.fetch_maker_fee_from_clob(cid).await.unwrap_or(0)
                } else {
                    0
                };

                return Ok(MarketTokenInfo {
                    token_id: token_id.to_string(),
                    market_id,
                    outcome,
                    question: market.question.clone(),
                    neg_risk: market.neg_risk,
                    maker_fee_base_points: maker_fee,
                });
            }
        }

        // If we still can't find it, create a placeholder
        tracing::warn!(token_id = %token_id, "Could not find market info, using placeholder");

        Ok(MarketTokenInfo {
            token_id: token_id.to_string(),
            market_id: format!("unknown_{}", &token_id[..16.min(token_id.len())]),
            outcome: Outcome::Other,
            question: None,
            neg_risk: false,
            maker_fee_base_points: 0,
        })
    }

    /// Fetch just the maker fee for a market from CLOB `/markets/{condition_id}`.
    /// Used when we already have the condition_id (e.g. from Gamma) but need the fee.
    async fn fetch_maker_fee_from_clob(&self, condition_id: &str) -> Result<i32> {
        #[derive(Deserialize)]
        struct FeeOnly {
            #[serde(default)]
            maker_base_fee: i32,
        }
        let url = format!("{}/markets/{}", self.base_url, condition_id);
        let response = self.client.get(&url).send().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("CLOB market fetch failed: {}", e))
        })?;
        if !response.status().is_success() {
            return Ok(0);
        }
        let parsed: FeeOnly = response.json().await.map_err(|e| {
            ChainWatcherError::PolymarketApi(format!("CLOB market parse failed: {}", e))
        })?;
        Ok(parsed.maker_base_fee)
    }

    /// Cache market token info in the database.
    async fn cache_market_token(&self, info: &MarketTokenInfo) -> Result<()> {
        // First, ensure the market exists (with question if available) and up-to-date
        // fee/neg_risk metadata. order_router reads these when building EIP-712 orders.
        db::upsert_market_metadata(
            &self.db_pool,
            &info.market_id,
            info.question.as_deref(),
            info.neg_risk,
            info.maker_fee_base_points,
        )
        .await?;

        // Then insert the token
        db::insert_market_token_if_not_exists(
            &self.db_pool,
            &info.token_id,
            &info.market_id,
            info.outcome,
        )
        .await?;

        tracing::debug!(
            token_id = %info.token_id,
            market_id = %info.market_id,
            outcome = ?info.outcome,
            "Cached market token"
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_outcome_parsing() {
        assert!(matches!(
            match Some("Yes") {
                Some("Yes") | Some("YES") => Outcome::Yes,
                Some("No") | Some("NO") => Outcome::No,
                _ => Outcome::Other,
            },
            Outcome::Yes
        ));

        assert!(matches!(
            match Some("NO") {
                Some("Yes") | Some("YES") => Outcome::Yes,
                Some("No") | Some("NO") => Outcome::No,
                _ => Outcome::Other,
            },
            Outcome::No
        ));
    }

    // Integration test that requires API access
    #[tokio::test]
    #[ignore]
    async fn test_fetch_from_gamma_api() {
        dotenv::dotenv().ok();
        let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
        let pool = Arc::new(PgPool::connect(&database_url).await.unwrap());

        let client = PolymarketClient::new("https://clob.polymarket.com", pool);

        // Use a known token ID from Polymarket
        let token_id = "58670511222237437150810312030727137317904629401680594753026701991201571494287";

        let result = client.fetch_from_gamma_api(token_id).await;
        match result {
            Ok(info) => {
                println!("Token ID: {}", info.token_id);
                println!("Market ID: {}", info.market_id);
                println!("Outcome: {:?}", info.outcome);
            }
            Err(e) => {
                println!("Error (expected if token not found): {}", e);
            }
        }
    }
}
