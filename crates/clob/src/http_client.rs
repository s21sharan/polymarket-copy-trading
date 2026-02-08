//! HTTP implementation of the CLOB REST client.

use async_trait::async_trait;
use base64::{
    engine::general_purpose::{STANDARD as BASE64, URL_SAFE_NO_PAD, URL_SAFE},
    Engine,
};
use hmac::{Hmac, Mac};
use reqwest::Client;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::time::Duration;

use crate::client::{
    CancelOrderParams, CancelOrderResponse, ClobClient, GetBookParams, GetOrdersParams,
    GetTradesParams, MidpointResponse, PostOrderParams, PostOrderResponse, PriceResponse,
    SpreadResponse, TradeRecord,
};
use crate::error::ClobError;
use crate::types::{BookLevel, BookSnapshot, OrderInfo, OrderStatus, Side};

type HmacSha256 = Hmac<Sha256>;

/// Default base URL for the Polymarket CLOB API.
pub const DEFAULT_BASE_URL: &str = "https://clob.polymarket.com";

/// Configuration for the HTTP CLOB client.
#[derive(Debug, Clone)]
pub struct HttpClientConfig {
    /// Base URL for the API.
    pub base_url: String,
    /// Request timeout.
    pub timeout: Duration,
    /// API key for authentication (optional for public endpoints).
    pub api_key: Option<String>,
    /// API secret for signing requests (base64 encoded).
    pub api_secret: Option<String>,
    /// API passphrase for authentication.
    pub api_passphrase: Option<String>,
    /// Funder address (wallet that holds funds, e.g., Safe address).
    pub funder_address: Option<String>,
    /// Signer address (EOA that signs requests, e.g., Magic EOA).
    /// This is sent in the POLY_ADDRESS header for authenticated requests.
    pub signer_address: Option<String>,
}

impl Default for HttpClientConfig {
    fn default() -> Self {
        Self {
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout: Duration::from_secs(30),
            api_key: None,
            api_secret: None,
            api_passphrase: None,
            funder_address: None,
            signer_address: None,
        }
    }
}

impl HttpClientConfig {
    /// Create a new config with custom base URL.
    pub fn with_base_url(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into(),
            ..Default::default()
        }
    }

    /// Set the request timeout.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Set API credentials.
    pub fn credentials(mut self, api_key: String, api_secret: String, api_passphrase: String) -> Self {
        self.api_key = Some(api_key);
        self.api_secret = Some(api_secret);
        self.api_passphrase = Some(api_passphrase);
        self
    }

    /// Set the funder address (wallet that holds funds, e.g., Safe address).
    pub fn funder(mut self, address: String) -> Self {
        self.funder_address = Some(address);
        self
    }

    /// Set the signer address (EOA that signs requests, e.g., Magic EOA).
    /// This is sent in the POLY_ADDRESS header for L2 authenticated requests.
    pub fn signer(mut self, address: String) -> Self {
        self.signer_address = Some(address);
        self
    }
}

/// HTTP implementation of the CLOB client.
#[derive(Debug, Clone)]
pub struct HttpClobClient {
    client: Client,
    config: HttpClientConfig,
}

impl HttpClobClient {
    /// Create a new HTTP CLOB client with default configuration.
    pub fn new() -> Result<Self, ClobError> {
        Self::with_config(HttpClientConfig::default())
    }

    /// Create a new HTTP CLOB client with custom configuration.
    pub fn with_config(config: HttpClientConfig) -> Result<Self, ClobError> {
        let client = Client::builder()
            .timeout(config.timeout)
            .build()
            .map_err(|e| ClobError::Http(e.to_string()))?;

        Ok(Self { client, config })
    }

    /// Build a URL for an endpoint.
    fn url(&self, path: &str) -> String {
        format!("{}{}", self.config.base_url, path)
    }

    /// Handle API response errors.
    fn handle_api_error(status: u16, body: &str) -> ClobError {
        ClobError::Api {
            code: status,
            message: body.to_string(),
        }
    }

    /// Check if API credentials are configured.
    pub fn has_credentials(&self) -> bool {
        self.config.api_key.is_some()
            && self.config.api_secret.is_some()
            && self.config.api_passphrase.is_some()
    }

    /// Sign a request using HMAC-SHA256.
    ///
    /// The signature is computed as: HMAC-SHA256(secret, timestamp + method + path + body)
    /// Returns (timestamp, signature) tuple.
    fn sign_request(&self, method: &str, path: &str, body: &str) -> Result<(String, String), ClobError> {
        let secret = self.config.api_secret.as_ref().ok_or_else(|| {
            ClobError::Auth("API secret not configured".to_string())
        })?;

        // Decode base64 secret (Polymarket may give URL-safe base64 with - and _)
        let secret_bytes = BASE64
            .decode(secret.trim())
            .or_else(|_| URL_SAFE.decode(secret.trim()))
            .or_else(|_| URL_SAFE_NO_PAD.decode(secret.trim()))
            .map_err(|e| {
                ClobError::Auth(format!("Failed to decode API secret: {}", e))
            })?;

        // Get current timestamp in seconds
        let timestamp = chrono::Utc::now().timestamp().to_string();

        // Build the message to sign: timestamp + method + path + body
        let message = format!("{}{}{}{}", timestamp, method, path, body);

        // Create HMAC
        let mut mac = HmacSha256::new_from_slice(&secret_bytes).map_err(|e| {
            ClobError::Auth(format!("Failed to create HMAC: {}", e))
        })?;
        mac.update(message.as_bytes());

        // Get signature and encode as URL-safe base64 (Polymarket requirement)
        // First encode as standard base64, then convert to URL-safe by replacing + with - and / with _
        let signature = BASE64.encode(mac.finalize().into_bytes())
            .replace('+', "-")
            .replace('/', "_");

        Ok((timestamp, signature))
    }

    /// Add authentication headers to a request builder.
    fn add_auth_headers(
        &self,
        builder: reqwest::RequestBuilder,
        method: &str,
        path: &str,
        body: &str,
    ) -> Result<reqwest::RequestBuilder, ClobError> {
        if !self.has_credentials() {
            return Ok(builder);
        }

        let api_key = self.config.api_key.as_ref().unwrap();
        let passphrase = self.config.api_passphrase.as_ref().unwrap();
        let (timestamp, signature) = self.sign_request(method, path, body)?;

        let mut builder = builder
            .header("POLY_API_KEY", api_key)
            .header("POLY_SIGNATURE", signature)
            .header("POLY_TIMESTAMP", timestamp)
            .header("POLY_PASSPHRASE", passphrase);

        // Add POLY_ADDRESS header if signer address is set
        // This is the EOA that owns the API credentials (e.g., Magic EOA)
        if let Some(signer) = &self.config.signer_address {
            builder = builder.header("POLY_ADDRESS", signer);
        }

        Ok(builder)
    }
}

impl Default for HttpClobClient {
    fn default() -> Self {
        Self::new().expect("Failed to create default HTTP client")
    }
}

/// Response structure for the /book endpoint.
#[derive(Debug, Deserialize)]
struct BookResponse {
    market: Option<String>,
    asset_id: String,
    bids: Vec<ApiBookLevel>,
    asks: Vec<ApiBookLevel>,
    timestamp: Option<String>,
    hash: Option<String>,
}

/// Book level from the API response.
#[derive(Debug, Deserialize)]
struct ApiBookLevel {
    price: String,
    size: String,
}

impl ApiBookLevel {
    fn to_book_level(&self) -> Result<BookLevel, ClobError> {
        Ok(BookLevel {
            price: self
                .price
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid price: {}", e)))?,
            size: self
                .size
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid size: {}", e)))?,
        })
    }
}

/// Response structure for the /price endpoint.
#[derive(Debug, Deserialize)]
struct ApiPriceResponse {
    price: String,
}

/// Response structure for the /midpoint endpoint.
#[derive(Debug, Deserialize)]
struct ApiMidpointResponse {
    mid: String,
}

/// Response structure for the /spread endpoint.
#[derive(Debug, Deserialize)]
struct ApiSpreadResponse {
    spread: String,
}

/// Response structure for order submission.
#[derive(Debug, Deserialize)]
struct ApiPostOrderResponse {
    success: bool,
    #[serde(rename = "errorMsg")]
    error_msg: Option<String>,
    #[serde(rename = "orderID")]
    order_id: Option<String>,
    #[serde(rename = "transactionsHashes")]
    tx_hashes: Option<Vec<String>>,
}

/// Response structure for order cancellation.
#[derive(Debug, Deserialize)]
struct ApiCancelOrderResponse {
    success: Option<bool>,
    canceled: Option<Vec<String>>,
    #[serde(rename = "not_canceled")]
    not_canceled: Option<serde_json::Value>,
}

/// Order from the API response.
#[derive(Debug, Deserialize)]
struct ApiOrder {
    id: String,
    asset_id: String,
    side: String,
    price: String,
    original_size: String,
    size_matched: String,
    status: String,
    #[serde(rename = "created_at")]
    created_at: Option<i64>,
}

impl ApiOrder {
    fn to_order_info(&self) -> Result<OrderInfo, ClobError> {
        let side = match self.side.to_uppercase().as_str() {
            "BUY" => Side::Buy,
            "SELL" => Side::Sell,
            _ => return Err(ClobError::Parse(format!("Invalid side: {}", self.side))),
        };

        let status = match self.status.to_uppercase().as_str() {
            "LIVE" | "OPEN" | "ACCEPTED" => OrderStatus::Accepted,
            "MATCHED" | "FILLED" => OrderStatus::Filled,
            "CANCELED" | "CANCELLED" => OrderStatus::Canceled,
            _ => OrderStatus::Accepted, // Default to accepted for unknown statuses
        };

        Ok(OrderInfo {
            order_id: self.id.clone(),
            token_id: self.asset_id.clone(),
            side,
            price: self
                .price
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid price: {}", e)))?,
            size: self
                .original_size
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid size: {}", e)))?,
            filled_size: self
                .size_matched
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid filled size: {}", e)))?,
            status,
            created_at_ms: self.created_at.unwrap_or(0),
        })
    }
}

/// Trade from the API response.
#[derive(Debug, Deserialize)]
struct ApiTrade {
    id: String,
    market: Option<String>,
    asset_id: String,
    side: String,
    price: String,
    size: String,
    fee_rate_bps: Option<String>,
    #[serde(rename = "match_time")]
    match_time: Option<i64>,
}

impl ApiTrade {
    fn to_trade_record(&self) -> Result<TradeRecord, ClobError> {
        let side = match self.side.to_uppercase().as_str() {
            "BUY" => Side::Buy,
            "SELL" => Side::Sell,
            _ => return Err(ClobError::Parse(format!("Invalid side: {}", self.side))),
        };

        let price: Decimal = self
            .price
            .parse()
            .map_err(|e| ClobError::Parse(format!("Invalid price: {}", e)))?;
        let size: Decimal = self
            .size
            .parse()
            .map_err(|e| ClobError::Parse(format!("Invalid size: {}", e)))?;

        // Calculate fee from basis points if available
        let fee = if let Some(fee_bps) = &self.fee_rate_bps {
            let bps: Decimal = fee_bps
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid fee rate: {}", e)))?;
            (price * size * bps) / Decimal::from(10000)
        } else {
            Decimal::ZERO
        };

        Ok(TradeRecord {
            id: self.id.clone(),
            market: self.market.clone().unwrap_or_default(),
            asset_id: self.asset_id.clone(),
            side,
            price,
            size,
            fee,
            timestamp_ms: self.match_time.unwrap_or(0),
        })
    }
}

/// Request body for order submission.
#[derive(Debug, Serialize)]
struct PostOrderRequest {
    order: serde_json::Value,
    owner: String,
    #[serde(rename = "orderType")]
    order_type: String,
}

/// Request body for order cancellation.
#[derive(Debug, Serialize)]
struct CancelOrderRequest {
    #[serde(rename = "orderID")]
    order_id: String,
}

#[async_trait]
impl ClobClient for HttpClobClient {
    async fn get_book(&self, params: GetBookParams) -> Result<BookSnapshot, ClobError> {
        let url = self.url(&format!("/book?token_id={}", params.token_id));

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let book: BookResponse = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        let bids: Result<Vec<BookLevel>, ClobError> =
            book.bids.iter().map(|l| l.to_book_level()).collect();
        let asks: Result<Vec<BookLevel>, ClobError> =
            book.asks.iter().map(|l| l.to_book_level()).collect();

        Ok(BookSnapshot {
            token_id: book.asset_id,
            bids: bids?,
            asks: asks?,
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
        })
    }

    async fn get_price(&self, token_id: &str) -> Result<PriceResponse, ClobError> {
        let url = self.url(&format!("/price?token_id={}", token_id));

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_response: ApiPriceResponse = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        Ok(PriceResponse {
            token_id: token_id.to_string(),
            price: api_response
                .price
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid price: {}", e)))?,
        })
    }

    async fn get_midpoint(&self, token_id: &str) -> Result<MidpointResponse, ClobError> {
        let url = self.url(&format!("/midpoint?token_id={}", token_id));

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_response: ApiMidpointResponse = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        Ok(MidpointResponse {
            token_id: token_id.to_string(),
            mid: api_response
                .mid
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid midpoint: {}", e)))?,
        })
    }

    async fn get_spread(&self, token_id: &str) -> Result<SpreadResponse, ClobError> {
        let url = self.url(&format!("/spread?token_id={}", token_id));

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_response: ApiSpreadResponse = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        Ok(SpreadResponse {
            token_id: token_id.to_string(),
            spread: api_response
                .spread
                .parse()
                .map_err(|e| ClobError::Parse(format!("Invalid spread: {}", e)))?,
        })
    }

    async fn post_order(&self, params: PostOrderParams) -> Result<PostOrderResponse, ClobError> {
        let path = "/order";
        let url = self.url(path);

        let request_body = PostOrderRequest {
            order: params.order,
            owner: params.owner,
            order_type: params.order_type,
        };

        // Serialize body for signing
        let body_json = serde_json::to_string(&request_body)
            .map_err(|e| ClobError::Parse(format!("Failed to serialize request: {}", e)))?;

        // Build request with auth headers
        let request = self.add_auth_headers(
            self.client.post(&url),
            "POST",
            path,
            &body_json,
        )?;

        let response = request
            .header("Content-Type", "application/json")
            .body(body_json)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_response: ApiPostOrderResponse = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        Ok(PostOrderResponse {
            success: api_response.success,
            error_msg: api_response.error_msg,
            order_id: api_response.order_id,
            tx_hash: api_response.tx_hashes.and_then(|v| v.first().cloned()),
        })
    }

    async fn cancel_order(
        &self,
        params: CancelOrderParams,
    ) -> Result<CancelOrderResponse, ClobError> {
        let path = "/order";
        let url = self.url(path);

        let request_body = CancelOrderRequest {
            order_id: params.order_id.clone(),
        };

        // Serialize body for signing
        let body_json = serde_json::to_string(&request_body)
            .map_err(|e| ClobError::Parse(format!("Failed to serialize request: {}", e)))?;

        // Build request with auth headers
        let request = self.add_auth_headers(
            self.client.delete(&url),
            "DELETE",
            path,
            &body_json,
        )?;

        let response = request
            .header("Content-Type", "application/json")
            .body(body_json)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_response: ApiCancelOrderResponse = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        let success = api_response.success.unwrap_or(false)
            || api_response
                .canceled
                .as_ref()
                .map(|v| !v.is_empty())
                .unwrap_or(false);

        Ok(CancelOrderResponse {
            success,
            order_id: params.order_id,
        })
    }

    async fn get_orders(&self, params: GetOrdersParams) -> Result<Vec<OrderInfo>, ClobError> {
        let mut url = self.url("/orders");
        let mut query_parts = Vec::new();

        if let Some(market) = &params.market {
            query_parts.push(format!("market={}", market));
        }
        if let Some(asset_id) = &params.asset_id {
            query_parts.push(format!("asset_id={}", asset_id));
        }
        if let Some(limit) = params.limit {
            query_parts.push(format!("limit={}", limit));
        }

        if !query_parts.is_empty() {
            url = format!("{}?{}", url, query_parts.join("&"));
        }

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_orders: Vec<ApiOrder> = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        api_orders.iter().map(|o| o.to_order_info()).collect()
    }

    async fn get_trades(&self, params: GetTradesParams) -> Result<Vec<TradeRecord>, ClobError> {
        let mut url = self.url("/trades");
        let mut query_parts = Vec::new();

        if let Some(market) = &params.market {
            query_parts.push(format!("market={}", market));
        }
        if let Some(asset_id) = &params.asset_id {
            query_parts.push(format!("asset_id={}", asset_id));
        }
        if let Some(limit) = params.limit {
            query_parts.push(format!("limit={}", limit));
        }

        if !query_parts.is_empty() {
            url = format!("{}?{}", url, query_parts.join("&"));
        }

        let response = self
            .client
            .get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        let status = response.status().as_u16();
        if status != 200 {
            let body = response.text().await.unwrap_or_default();
            return Err(Self::handle_api_error(status, &body));
        }

        let api_trades: Vec<ApiTrade> = response
            .json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        api_trades.iter().map(|t| t.to_trade_record()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ==================== HttpClientConfig Tests ====================

    #[test]
    fn test_config_default() {
        let config = HttpClientConfig::default();
        assert_eq!(config.base_url, DEFAULT_BASE_URL);
        assert_eq!(config.timeout, Duration::from_secs(30));
        assert!(config.api_key.is_none());
        assert!(config.api_secret.is_none());
    }

    #[test]
    fn test_config_with_base_url() {
        let config = HttpClientConfig::with_base_url("https://test.example.com");
        assert_eq!(config.base_url, "https://test.example.com");
    }

    #[test]
    fn test_config_builder_pattern() {
        let config = HttpClientConfig::with_base_url("https://test.example.com")
            .timeout(Duration::from_secs(60))
            .credentials("key".to_string(), "secret".to_string(), "passphrase".to_string());

        assert_eq!(config.base_url, "https://test.example.com");
        assert_eq!(config.timeout, Duration::from_secs(60));
        assert_eq!(config.api_key, Some("key".to_string()));
        assert_eq!(config.api_secret, Some("secret".to_string()));
        assert_eq!(config.api_passphrase, Some("passphrase".to_string()));
    }

    // ==================== HttpClobClient Tests ====================

    #[test]
    fn test_client_creation() {
        let client = HttpClobClient::new();
        assert!(client.is_ok());
    }

    #[test]
    fn test_client_with_config() {
        let config = HttpClientConfig::with_base_url("https://test.example.com");
        let client = HttpClobClient::with_config(config);
        assert!(client.is_ok());
    }

    #[test]
    fn test_client_url_building() {
        let client = HttpClobClient::new().unwrap();
        let url = client.url("/book");
        assert_eq!(url, format!("{}/book", DEFAULT_BASE_URL));
    }

    #[test]
    fn test_client_url_with_custom_base() {
        let config = HttpClientConfig::with_base_url("https://custom.api.com");
        let client = HttpClobClient::with_config(config).unwrap();
        let url = client.url("/test");
        assert_eq!(url, "https://custom.api.com/test");
    }

    #[test]
    fn test_client_default() {
        let client = HttpClobClient::default();
        assert_eq!(
            client.url("/test"),
            format!("{}/test", DEFAULT_BASE_URL)
        );
    }

    // ==================== API Response Parsing Tests ====================

    #[test]
    fn test_api_book_level_parsing() {
        let level = ApiBookLevel {
            price: "0.65".to_string(),
            size: "100.5".to_string(),
        };
        let book_level = level.to_book_level().unwrap();
        assert_eq!(book_level.price, Decimal::new(65, 2));
        assert_eq!(book_level.size, Decimal::new(1005, 1));
    }

    #[test]
    fn test_api_book_level_invalid_price() {
        let level = ApiBookLevel {
            price: "invalid".to_string(),
            size: "100".to_string(),
        };
        assert!(level.to_book_level().is_err());
    }

    #[test]
    fn test_api_order_parsing() {
        let order = ApiOrder {
            id: "order_123".to_string(),
            asset_id: "token_456".to_string(),
            side: "BUY".to_string(),
            price: "0.65".to_string(),
            original_size: "100".to_string(),
            size_matched: "50".to_string(),
            status: "LIVE".to_string(),
            created_at: Some(1700000000000),
        };
        let order_info = order.to_order_info().unwrap();
        assert_eq!(order_info.order_id, "order_123");
        assert_eq!(order_info.side, Side::Buy);
        assert_eq!(order_info.status, OrderStatus::Accepted);
    }

    #[test]
    fn test_api_order_parsing_sell() {
        let order = ApiOrder {
            id: "order_123".to_string(),
            asset_id: "token_456".to_string(),
            side: "sell".to_string(), // lowercase
            price: "0.65".to_string(),
            original_size: "100".to_string(),
            size_matched: "100".to_string(),
            status: "matched".to_string(), // lowercase
            created_at: None,
        };
        let order_info = order.to_order_info().unwrap();
        assert_eq!(order_info.side, Side::Sell);
        assert_eq!(order_info.status, OrderStatus::Filled);
    }

    #[test]
    fn test_api_trade_parsing() {
        let trade = ApiTrade {
            id: "trade_123".to_string(),
            market: Some("mkt_456".to_string()),
            asset_id: "token_789".to_string(),
            side: "BUY".to_string(),
            price: "0.65".to_string(),
            size: "100".to_string(),
            fee_rate_bps: Some("50".to_string()), // 0.5%
            match_time: Some(1700000000000),
        };
        let trade_record = trade.to_trade_record().unwrap();
        assert_eq!(trade_record.id, "trade_123");
        assert_eq!(trade_record.side, Side::Buy);
        // Fee = 0.65 * 100 * 50 / 10000 = 0.325
        assert_eq!(trade_record.fee, Decimal::new(325, 3));
    }

    #[test]
    fn test_api_trade_no_fee() {
        let trade = ApiTrade {
            id: "trade_123".to_string(),
            market: None,
            asset_id: "token_789".to_string(),
            side: "SELL".to_string(),
            price: "0.70".to_string(),
            size: "50".to_string(),
            fee_rate_bps: None,
            match_time: None,
        };
        let trade_record = trade.to_trade_record().unwrap();
        assert_eq!(trade_record.fee, Decimal::ZERO);
    }

    // ==================== Handle API Error Tests ====================

    #[test]
    fn test_handle_api_error() {
        let error = HttpClobClient::handle_api_error(404, "Not found");
        match error {
            ClobError::Api { code, message } => {
                assert_eq!(code, 404);
                assert_eq!(message, "Not found");
            }
            _ => panic!("Expected Api error"),
        }
    }
}
