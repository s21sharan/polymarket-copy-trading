# CLOB Crate Implementation Plan

## Overview
Polymarket CLOB API client traits, message types, and utilities for interacting with the Central Limit Order Book.

## References
- [Polymarket CLOB Introduction](https://docs.polymarket.com/developers/CLOB/introduction)
- [Polymarket Rust Client](https://github.com/Polymarket/rs-clob-client)
- [WebSocket Market Channel](https://docs.polymarket.com/developers/CLOB/websocket/market-channel)
- [REST API Methods](https://docs.polymarket.com/developers/CLOB/clients/methods-overview)

## API Endpoints

### REST API
Base URL: `https://clob.polymarket.com`

| Endpoint | Method | Auth | Description |
|----------|--------|------|-------------|
| `/book` | GET | No | Get order book for token |
| `/books` | POST | No | Get order books for multiple tokens |
| `/price` | GET | No | Get price for token/side |
| `/prices` | GET/POST | No | Get prices for multiple tokens |
| `/midpoint` | GET | No | Get midpoint price |
| `/order` | POST | L2 | Place order |
| `/orders` | GET | L2 | Get active orders |
| `/cancel` | DELETE | L2 | Cancel order |

### WebSocket
- Market Channel: `wss://ws-subscriptions-clob.polymarket.com/ws/market`
- User Channel: `wss://ws-subscriptions-clob.polymarket.com/ws/user`

Message types: `book`, `price_change`, `last_trade_price`, `best_bid_ask`

## TDD Approach
For each step:
1. **RED**: Write failing test first
2. **GREEN**: Implement minimal code to pass
3. **REFACTOR**: Clean up, run tests again

---

## Step 1: Project Setup & Error Types

### 1.1 Update Cargo.toml dependencies

```toml
[package]
name = "clob"
version.workspace = true
edition.workspace = true

[dependencies]
serde = { workspace = true }
serde_json = { workspace = true }
thiserror = { workspace = true }
rust_decimal = { workspace = true }
uuid = { workspace = true }
chrono = { workspace = true }
async-trait = { workspace = true }
futures = { workspace = true }
reqwest = { workspace = true }
tokio = { workspace = true }
tokio-tungstenite = { version = "0.21", features = ["native-tls"] }
url = "2.5"

[dev-dependencies]
tokio = { workspace = true, features = ["full", "test-util"] }
```

### 1.2 Create error.rs (TDD)

**Tests:**
```rust
#[test]
fn test_error_display_http() {
    let err = ClobError::Http("connection refused".to_string());
    assert!(err.to_string().contains("connection refused"));
}

#[test]
fn test_error_display_websocket() {
    let err = ClobError::WebSocket("connection closed".to_string());
    assert!(err.to_string().contains("connection closed"));
}

#[test]
fn test_error_display_parse() {
    let err = ClobError::Parse("invalid JSON".to_string());
    assert!(err.to_string().contains("invalid JSON"));
}

#[test]
fn test_error_display_api() {
    let err = ClobError::Api { code: 400, message: "bad request".to_string() };
    assert!(err.to_string().contains("400"));
    assert!(err.to_string().contains("bad request"));
}

#[test]
fn test_error_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ClobError>();
}
```

**Implementation:**
```rust
#[derive(Debug, thiserror::Error)]
pub enum ClobError {
    #[error("HTTP error: {0}")]
    Http(String),

    #[error("WebSocket error: {0}")]
    WebSocket(String),

    #[error("parse error: {0}")]
    Parse(String),

    #[error("API error (code {code}): {message}")]
    Api { code: u16, message: String },

    #[error("authentication error: {0}")]
    Auth(String),

    #[error("timeout: {0}")]
    Timeout(String),

    #[error("invalid order: {0}")]
    InvalidOrder(String),
}
```

**Run:** `cargo test -p clob`

---

## Step 2: Order Types (Side, OrderType, OrderStatus)

### 2.1 Create types/order.rs (TDD)

**Tests:**
```rust
#[test]
fn test_side_serialization() {
    assert_eq!(serde_json::to_string(&Side::Buy).unwrap(), "\"BUY\"");
    assert_eq!(serde_json::to_string(&Side::Sell).unwrap(), "\"SELL\"");
}

#[test]
fn test_side_deserialization() {
    let buy: Side = serde_json::from_str("\"BUY\"").unwrap();
    assert_eq!(buy, Side::Buy);
}

#[test]
fn test_order_type_serialization() {
    assert_eq!(serde_json::to_string(&OrderType::Gtc).unwrap(), "\"GTC\"");
    assert_eq!(serde_json::to_string(&OrderType::Fak).unwrap(), "\"FAK\"");
    assert_eq!(serde_json::to_string(&OrderType::Fok).unwrap(), "\"FOK\"");
}

#[test]
fn test_order_status_all_variants() {
    let statuses = vec![
        OrderStatus::Created, OrderStatus::Signed, OrderStatus::Submitted,
        OrderStatus::Accepted, OrderStatus::Rejected, OrderStatus::PartiallyFilled,
        OrderStatus::Filled, OrderStatus::Canceled, OrderStatus::Expired, OrderStatus::Failed,
    ];
    for status in statuses {
        let json = serde_json::to_string(&status).unwrap();
        let parsed: OrderStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(status, parsed);
    }
}
```

**Implementation:**
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OrderType {
    Gtc,  // Good-til-canceled
    Fak,  // Fill-and-kill
    Fok,  // Fill-or-kill
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderStatus {
    Created,
    Signed,
    Submitted,
    Accepted,
    Rejected,
    PartiallyFilled,
    Filled,
    Canceled,
    Expired,
    Failed,
}
```

**Run:** `cargo test -p clob`

---

## Step 3: Book Data Types

### 3.1 Create types/book.rs (TDD)

**Tests:**
```rust
#[test]
fn test_book_level_creation() {
    let level = BookLevel {
        price: Decimal::from_str("0.65").unwrap(),
        size: Decimal::from_str("100.5").unwrap(),
    };
    assert_eq!(level.price, Decimal::from_str("0.65").unwrap());
}

#[test]
fn test_book_level_serialization() {
    let level = BookLevel {
        price: Decimal::from_str("0.65").unwrap(),
        size: Decimal::from_str("100.5").unwrap(),
    };
    let json = serde_json::to_string(&level).unwrap();
    let parsed: BookLevel = serde_json::from_str(&json).unwrap();
    assert_eq!(level.price, parsed.price);
    assert_eq!(level.size, parsed.size);
}

#[test]
fn test_book_snapshot_empty() {
    let snapshot = BookSnapshot {
        token_id: "token_123".to_string(),
        bids: vec![],
        asks: vec![],
        timestamp_ms: 1700000000000,
    };
    assert!(snapshot.best_bid().is_none());
    assert!(snapshot.best_ask().is_none());
    assert!(snapshot.spread().is_none());
}

#[test]
fn test_book_snapshot_with_levels() {
    let snapshot = BookSnapshot {
        token_id: "token_123".to_string(),
        bids: vec![
            BookLevel { price: dec!(0.60), size: dec!(100) },
            BookLevel { price: dec!(0.59), size: dec!(200) },
        ],
        asks: vec![
            BookLevel { price: dec!(0.65), size: dec!(150) },
            BookLevel { price: dec!(0.66), size: dec!(250) },
        ],
        timestamp_ms: 1700000000000,
    };

    assert_eq!(snapshot.best_bid().unwrap().price, dec!(0.60));
    assert_eq!(snapshot.best_ask().unwrap().price, dec!(0.65));
    assert_eq!(snapshot.spread().unwrap(), dec!(0.05));
    assert_eq!(snapshot.midpoint().unwrap(), dec!(0.625));
}
```

**Implementation:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookLevel {
    pub price: Decimal,
    pub size: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookSnapshot {
    pub token_id: String,
    pub bids: Vec<BookLevel>,
    pub asks: Vec<BookLevel>,
    pub timestamp_ms: i64,
}

impl BookSnapshot {
    pub fn best_bid(&self) -> Option<&BookLevel> {
        self.bids.first()
    }

    pub fn best_ask(&self) -> Option<&BookLevel> {
        self.asks.first()
    }

    pub fn spread(&self) -> Option<Decimal> {
        match (self.best_bid(), self.best_ask()) {
            (Some(bid), Some(ask)) => Some(ask.price - bid.price),
            _ => None,
        }
    }

    pub fn midpoint(&self) -> Option<Decimal> {
        match (self.best_bid(), self.best_ask()) {
            (Some(bid), Some(ask)) => Some((bid.price + ask.price) / Decimal::TWO),
            _ => None,
        }
    }

    pub fn age_ms(&self) -> i64 {
        chrono::Utc::now().timestamp_millis() - self.timestamp_ms
    }
}
```

**Run:** `cargo test -p clob`

---

## Step 4: Message Types (from PLAN.md section 8)

### 4.1 Create types/messages.rs (TDD)

**OrderIntentV1 tests:**
```rust
#[test]
fn test_order_intent_creation() {
    let intent = OrderIntentV1 {
        schema: "OrderIntentV1".to_string(),
        plan_id: Uuid::new_v4(),
        relationship_id: Uuid::new_v4(),
        client_order_id: Uuid::new_v4(),
        market_id: "mkt_123".to_string(),
        token_id: "token_456".to_string(),
        side: Side::Buy,
        size: Decimal::from_str("10.5").unwrap(),
        order_type: OrderType::Fak,
        limit_price: Decimal::from_str("0.65").unwrap(),
        max_slippage_bps: 75,
        expires_at_ms: 1700000000000,
    };

    assert_eq!(intent.schema, "OrderIntentV1");
    assert_eq!(intent.side, Side::Buy);
}

#[test]
fn test_order_intent_serialization() {
    let intent = OrderIntentV1 { /* ... */ };
    let json = serde_json::to_string(&intent).unwrap();
    assert!(json.contains("OrderIntentV1"));
    assert!(json.contains("BUY"));
}
```

**SignedOrderV1, OrderSubmitResultV1, FillEventV1 tests** - similar pattern.

**Implementation:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderIntentV1 {
    pub schema: String,
    pub plan_id: Uuid,
    pub relationship_id: Uuid,
    pub client_order_id: Uuid,
    pub market_id: String,
    pub token_id: String,
    pub side: Side,
    pub size: Decimal,
    pub order_type: OrderType,
    pub limit_price: Decimal,
    pub max_slippage_bps: u16,
    pub expires_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedOrderV1 {
    pub schema: String,
    pub client_order_id: Uuid,
    pub follower_proxy_wallet: String,
    pub typed_data: serde_json::Value,  // EIP-712 typed data
    pub signature: String,
    pub signing_key_id: Uuid,
    pub signed_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderSubmitResultV1 {
    pub schema: String,
    pub client_order_id: Uuid,
    pub status: OrderStatus,
    pub exchange_order_id: Option<String>,
    pub submitted_at_ms: i64,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillEventV1 {
    pub schema: String,
    pub exchange_order_id: String,
    pub client_order_id: Uuid,
    pub token_id: String,
    pub side: Side,
    pub filled_size: Decimal,
    pub avg_price: Decimal,
    pub fee_paid: Decimal,
    pub fill_time_ms: i64,
}
```

**Run:** `cargo test -p clob`

---

## Step 5: WebSocket Message Types

### 5.1 Create types/ws.rs (TDD)

**Tests:**
```rust
#[test]
fn test_ws_book_message_parsing() {
    let json = r#"{
        "event_type": "book",
        "asset_id": "token_123",
        "market": "market_456",
        "timestamp": "1700000000",
        "buys": [{"price": "0.60", "size": "100"}],
        "sells": [{"price": "0.65", "size": "150"}]
    }"#;

    let msg: WsBookMessage = serde_json::from_str(json).unwrap();
    assert_eq!(msg.asset_id, "token_123");
    assert_eq!(msg.buys.len(), 1);
}

#[test]
fn test_ws_price_change_parsing() {
    let json = r#"{
        "event_type": "price_change",
        "asset_id": "token_123",
        "price": "0.65",
        "size": "100",
        "side": "BUY"
    }"#;

    let msg: WsPriceChange = serde_json::from_str(json).unwrap();
    assert_eq!(msg.side, Side::Buy);
}

#[test]
fn test_ws_last_trade_price_parsing() {
    let json = r#"{
        "event_type": "last_trade_price",
        "asset_id": "token_123",
        "price": "0.62",
        "size": "50",
        "side": "BUY"
    }"#;

    let msg: WsLastTradePrice = serde_json::from_str(json).unwrap();
    assert_eq!(msg.price, "0.62");
}

#[test]
fn test_ws_message_enum() {
    let book_json = r#"{"event_type":"book","asset_id":"x","market":"y","timestamp":"0","buys":[],"sells":[]}"#;
    let msg: WsMessage = serde_json::from_str(book_json).unwrap();
    assert!(matches!(msg, WsMessage::Book(_)));
}
```

**Implementation:**
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsOrderSummary {
    pub price: String,
    pub size: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsBookMessage {
    pub event_type: String,
    pub asset_id: String,
    pub market: String,
    pub timestamp: String,
    pub buys: Vec<WsOrderSummary>,
    pub sells: Vec<WsOrderSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsPriceChange {
    pub event_type: String,
    pub asset_id: String,
    pub price: String,
    pub size: String,
    pub side: Side,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsLastTradePrice {
    pub event_type: String,
    pub asset_id: String,
    pub price: String,
    pub size: String,
    pub side: Side,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event_type", rename_all = "snake_case")]
pub enum WsMessage {
    Book(WsBookMessage),
    PriceChange(WsPriceChange),
    LastTradePrice(WsLastTradePrice),
}
```

**Run:** `cargo test -p clob`

---

## Step 6: REST Client Trait

### 6.1 Create client/rest.rs (TDD)

**Tests:**
```rust
#[test]
fn test_get_book_request() {
    let request = GetBookRequest {
        token_id: "token_123".to_string(),
    };
    assert_eq!(request.token_id, "token_123");
}

#[test]
fn test_get_price_request() {
    let request = GetPriceRequest {
        token_id: "token_123".to_string(),
        side: Side::Buy,
    };
    assert_eq!(request.side, Side::Buy);
}

#[tokio::test]
async fn test_mock_rest_client_get_book() {
    let mut mock = MockClobRestClient::new();
    mock.expect_get_book()
        .returning(|_| Ok(BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![],
            asks: vec![],
            timestamp_ms: 0,
        }));

    let book = mock.get_book("token_123").await.unwrap();
    assert_eq!(book.token_id, "token_123");
}
```

**Implementation:**
```rust
#[async_trait]
pub trait ClobRestClient: Send + Sync {
    /// Get order book for a token.
    async fn get_book(&self, token_id: &str) -> Result<BookSnapshot, ClobError>;

    /// Get order books for multiple tokens.
    async fn get_books(&self, token_ids: &[&str]) -> Result<Vec<BookSnapshot>, ClobError>;

    /// Get price for token/side.
    async fn get_price(&self, token_id: &str, side: Side) -> Result<Decimal, ClobError>;

    /// Get midpoint price for token.
    async fn get_midpoint(&self, token_id: &str) -> Result<Decimal, ClobError>;

    /// Submit a signed order.
    async fn submit_order(&self, order: &SignedOrderV1) -> Result<OrderSubmitResultV1, ClobError>;

    /// Cancel an order by ID.
    async fn cancel_order(&self, order_id: &str) -> Result<(), ClobError>;

    /// Get active orders for a wallet.
    async fn get_orders(&self, wallet: &str) -> Result<Vec<OrderInfo>, ClobError>;
}

#[derive(Debug, Clone)]
pub struct OrderInfo {
    pub order_id: String,
    pub token_id: String,
    pub side: Side,
    pub price: Decimal,
    pub size: Decimal,
    pub filled_size: Decimal,
    pub status: OrderStatus,
    pub created_at_ms: i64,
}
```

**Run:** `cargo test -p clob`

---

## Step 7: WebSocket Client Trait

### 7.1 Create client/ws.rs (TDD)

**Tests:**
```rust
#[tokio::test]
async fn test_mock_ws_client_subscribe_book() {
    let mut mock = MockClobWsClient::new();
    // Setup mock expectations

    let stream = mock.subscribe_book("token_123").await.unwrap();
    // Verify stream behavior
}

#[test]
fn test_subscription_request_format() {
    let request = SubscriptionRequest::SubscribeMarket {
        assets_ids: vec!["token_123".to_string()],
    };
    let json = serde_json::to_string(&request).unwrap();
    assert!(json.contains("token_123"));
}
```

**Implementation:**
```rust
pub type BookStream = Pin<Box<dyn Stream<Item = Result<BookSnapshot, ClobError>> + Send>>;
pub type TradeStream = Pin<Box<dyn Stream<Item = Result<WsLastTradePrice, ClobError>> + Send>>;

#[async_trait]
pub trait ClobWsClient: Send + Sync {
    /// Subscribe to order book updates for a token.
    async fn subscribe_book(&self, token_id: &str) -> Result<BookStream, ClobError>;

    /// Subscribe to order book updates for multiple tokens.
    async fn subscribe_books(&self, token_ids: &[&str]) -> Result<BookStream, ClobError>;

    /// Subscribe to trade events for a token.
    async fn subscribe_trades(&self, token_id: &str) -> Result<TradeStream, ClobError>;

    /// Disconnect from WebSocket.
    async fn disconnect(&self) -> Result<(), ClobError>;
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SubscriptionRequest {
    SubscribeMarket { assets_ids: Vec<String> },
    UnsubscribeMarket { assets_ids: Vec<String> },
}
```

**Run:** `cargo test -p clob`

---

## Step 8: Mock Implementations

### 8.1 Create client/mock.rs (TDD)

**Tests:**
```rust
#[tokio::test]
async fn test_mock_client_configurable_responses() {
    let mock = MockClobRestClientImpl::new()
        .with_book("token_123", BookSnapshot { /* ... */ })
        .with_price("token_123", Side::Buy, dec!(0.65));

    let book = mock.get_book("token_123").await.unwrap();
    assert_eq!(book.token_id, "token_123");

    let price = mock.get_price("token_123", Side::Buy).await.unwrap();
    assert_eq!(price, dec!(0.65));
}

#[tokio::test]
async fn test_mock_client_error_responses() {
    let mock = MockClobRestClientImpl::new()
        .with_error("token_123", ClobError::Api { code: 404, message: "not found".to_string() });

    let result = mock.get_book("token_123").await;
    assert!(result.is_err());
}
```

**Implementation:**
```rust
#[derive(Default)]
pub struct MockClobRestClientImpl {
    books: HashMap<String, BookSnapshot>,
    prices: HashMap<(String, Side), Decimal>,
    errors: HashMap<String, ClobError>,
}

impl MockClobRestClientImpl {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_book(mut self, token_id: &str, book: BookSnapshot) -> Self {
        self.books.insert(token_id.to_string(), book);
        self
    }

    pub fn with_price(mut self, token_id: &str, side: Side, price: Decimal) -> Self {
        self.prices.insert((token_id.to_string(), side), price);
        self
    }
}

#[async_trait]
impl ClobRestClient for MockClobRestClientImpl {
    async fn get_book(&self, token_id: &str) -> Result<BookSnapshot, ClobError> {
        if let Some(err) = self.errors.get(token_id) {
            return Err(err.clone());
        }
        self.books.get(token_id)
            .cloned()
            .ok_or_else(|| ClobError::Api { code: 404, message: "not found".to_string() })
    }
    // ... other methods
}
```

**Run:** `cargo test -p clob`

---

## Step 9: Real REST Client Implementation

### 9.1 Create client/http.rs (TDD)

**Tests (unit tests with mock server):**
```rust
#[tokio::test]
async fn test_http_client_get_book_parsing() {
    // Use a mock server or recorded response
    let response_json = r#"{
        "bids": [{"price": "0.60", "size": "100"}],
        "asks": [{"price": "0.65", "size": "150"}],
        "timestamp": "1700000000"
    }"#;

    // Parse response
    let book: ApiBookResponse = serde_json::from_str(response_json).unwrap();
    assert_eq!(book.bids.len(), 1);
}

#[tokio::test]
async fn test_http_client_url_construction() {
    let client = HttpClobClient::new("https://clob.polymarket.com");
    let url = client.build_url("/book", &[("token_id", "abc123")]);
    assert_eq!(url, "https://clob.polymarket.com/book?token_id=abc123");
}
```

**Implementation:**
```rust
pub struct HttpClobClient {
    base_url: String,
    http: reqwest::Client,
}

impl HttpClobClient {
    pub fn new(base_url: &str) -> Self {
        Self {
            base_url: base_url.to_string(),
            http: reqwest::Client::new(),
        }
    }

    pub fn polygon_mainnet() -> Self {
        Self::new("https://clob.polymarket.com")
    }

    fn build_url(&self, path: &str, params: &[(&str, &str)]) -> String {
        let mut url = format!("{}{}", self.base_url, path);
        if !params.is_empty() {
            url.push('?');
            url.push_str(&params.iter()
                .map(|(k, v)| format!("{}={}", k, v))
                .collect::<Vec<_>>()
                .join("&"));
        }
        url
    }
}

#[async_trait]
impl ClobRestClient for HttpClobClient {
    async fn get_book(&self, token_id: &str) -> Result<BookSnapshot, ClobError> {
        let url = self.build_url("/book", &[("token_id", token_id)]);
        let response = self.http.get(&url)
            .send()
            .await
            .map_err(|e| ClobError::Http(e.to_string()))?;

        if !response.status().is_success() {
            return Err(ClobError::Api {
                code: response.status().as_u16(),
                message: response.text().await.unwrap_or_default(),
            });
        }

        let api_response: ApiBookResponse = response.json()
            .await
            .map_err(|e| ClobError::Parse(e.to_string()))?;

        Ok(api_response.into_book_snapshot(token_id))
    }
    // ... other methods
}
```

**Run:** `cargo test -p clob`

---

## Step 10: Utility Functions

### 10.1 Create utils.rs (TDD)

**Tests:**
```rust
#[test]
fn test_calculate_limit_price_buy() {
    let best_ask = dec!(0.65);
    let slippage_bps = 100; // 1%
    let limit = calculate_limit_price(Side::Buy, best_ask, slippage_bps);
    assert_eq!(limit, dec!(0.6565)); // 0.65 * 1.01
}

#[test]
fn test_calculate_limit_price_sell() {
    let best_bid = dec!(0.60);
    let slippage_bps = 100; // 1%
    let limit = calculate_limit_price(Side::Sell, best_bid, slippage_bps);
    assert_eq!(limit, dec!(0.594)); // 0.60 * 0.99
}

#[test]
fn test_is_book_stale() {
    let fresh_book = BookSnapshot {
        timestamp_ms: chrono::Utc::now().timestamp_millis() - 500,
        ..Default::default()
    };
    assert!(!is_book_stale(&fresh_book, 1200));

    let stale_book = BookSnapshot {
        timestamp_ms: chrono::Utc::now().timestamp_millis() - 2000,
        ..Default::default()
    };
    assert!(is_book_stale(&stale_book, 1200));
}

#[test]
fn test_create_order_intent() {
    let intent = create_order_intent(
        Uuid::new_v4(),
        Uuid::new_v4(),
        "mkt_123",
        "token_456",
        Side::Buy,
        dec!(10.0),
        dec!(0.65),
        75,
        1500,
    );

    assert_eq!(intent.schema, "OrderIntentV1");
    assert_eq!(intent.order_type, OrderType::Fak);
}
```

**Implementation:**
```rust
/// Calculate limit price with slippage.
pub fn calculate_limit_price(side: Side, reference_price: Decimal, slippage_bps: u16) -> Decimal {
    let slippage = Decimal::from(slippage_bps) / Decimal::from(10000);
    match side {
        Side::Buy => reference_price * (Decimal::ONE + slippage),
        Side::Sell => reference_price * (Decimal::ONE - slippage),
    }
}

/// Check if book data is stale.
pub fn is_book_stale(book: &BookSnapshot, max_age_ms: i64) -> bool {
    book.age_ms() > max_age_ms
}

/// Create an OrderIntentV1 with FAK order type.
pub fn create_order_intent(
    plan_id: Uuid,
    relationship_id: Uuid,
    market_id: &str,
    token_id: &str,
    side: Side,
    size: Decimal,
    limit_price: Decimal,
    max_slippage_bps: u16,
    expiry_ms: i64,
) -> OrderIntentV1 {
    OrderIntentV1 {
        schema: "OrderIntentV1".to_string(),
        plan_id,
        relationship_id,
        client_order_id: Uuid::new_v4(),
        market_id: market_id.to_string(),
        token_id: token_id.to_string(),
        side,
        size,
        order_type: OrderType::Fak,
        limit_price,
        max_slippage_bps,
        expires_at_ms: chrono::Utc::now().timestamp_millis() + expiry_ms,
    }
}
```

**Run:** `cargo test -p clob`

---

## Step 11: Integration Tests with Live API

### 11.1 Create tests/integration_rest.rs

```rust
//! Integration tests for CLOB REST API.
//! Run with: `cargo test -p clob --test integration_rest -- --ignored --nocapture`

use clob::{ClobRestClient, HttpClobClient, Side};

/// Known active Polymarket token ID for testing.
/// This should be updated periodically to an active market.
const TEST_TOKEN_ID: &str = "21742633143463906290569050155826241533067272736897614950488156847949938836455";

const CLOB_BASE_URL: &str = "https://clob.polymarket.com";

#[tokio::test]
#[ignore = "requires network"]
async fn test_get_book_real_api() {
    let client = HttpClobClient::new(CLOB_BASE_URL);

    let book = client.get_book(TEST_TOKEN_ID).await;

    match book {
        Ok(snapshot) => {
            println!("Book for token {}:", snapshot.token_id);
            println!("  Bids: {} levels", snapshot.bids.len());
            println!("  Asks: {} levels", snapshot.asks.len());
            if let Some(bid) = snapshot.best_bid() {
                println!("  Best bid: {} @ {}", bid.size, bid.price);
            }
            if let Some(ask) = snapshot.best_ask() {
                println!("  Best ask: {} @ {}", ask.size, ask.price);
            }
            if let Some(spread) = snapshot.spread() {
                println!("  Spread: {}", spread);
            }
        }
        Err(e) => {
            println!("Error getting book: {:?}", e);
            // Don't fail test - token might not exist
        }
    }
}

#[tokio::test]
#[ignore = "requires network"]
async fn test_get_price_real_api() {
    let client = HttpClobClient::new(CLOB_BASE_URL);

    let buy_price = client.get_price(TEST_TOKEN_ID, Side::Buy).await;
    let sell_price = client.get_price(TEST_TOKEN_ID, Side::Sell).await;

    match (buy_price, sell_price) {
        (Ok(buy), Ok(sell)) => {
            println!("Token {} prices:", TEST_TOKEN_ID);
            println!("  Buy price: {}", buy);
            println!("  Sell price: {}", sell);
            assert!(buy >= sell, "Buy price should be >= sell price");
        }
        (Err(e), _) | (_, Err(e)) => {
            println!("Error getting price: {:?}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires network"]
async fn test_get_midpoint_real_api() {
    let client = HttpClobClient::new(CLOB_BASE_URL);

    let midpoint = client.get_midpoint(TEST_TOKEN_ID).await;

    match midpoint {
        Ok(mid) => {
            println!("Token {} midpoint: {}", TEST_TOKEN_ID, mid);
            assert!(mid > rust_decimal::Decimal::ZERO);
            assert!(mid < rust_decimal::Decimal::ONE);
        }
        Err(e) => {
            println!("Error getting midpoint: {:?}", e);
        }
    }
}

#[tokio::test]
#[ignore = "requires network"]
async fn test_get_multiple_books() {
    let client = HttpClobClient::new(CLOB_BASE_URL);

    // Use the same token for both (complement tokens in a market)
    let token_ids = &[TEST_TOKEN_ID];

    let books = client.get_books(token_ids).await;

    match books {
        Ok(snapshots) => {
            println!("Got {} book snapshots", snapshots.len());
            for book in &snapshots {
                println!("  Token {}: {} bids, {} asks",
                    &book.token_id[..20.min(book.token_id.len())],
                    book.bids.len(),
                    book.asks.len()
                );
            }
        }
        Err(e) => {
            println!("Error getting books: {:?}", e);
        }
    }
}
```

### 11.2 Create tests/integration_ws.rs

```rust
//! Integration tests for CLOB WebSocket API.
//! Run with: `cargo test -p clob --test integration_ws -- --ignored --nocapture`

use clob::{ClobWsClient, WsClobClient};
use futures::StreamExt;
use std::time::Duration;
use tokio::time::timeout;

const TEST_TOKEN_ID: &str = "21742633143463906290569050155826241533067272736897614950488156847949938836455";
const WS_MARKET_URL: &str = "wss://ws-subscriptions-clob.polymarket.com/ws/market";

#[tokio::test]
#[ignore = "requires network"]
async fn test_subscribe_book_real_ws() {
    let client = WsClobClient::connect(WS_MARKET_URL).await;

    match client {
        Ok(ws) => {
            let stream = ws.subscribe_book(TEST_TOKEN_ID).await;

            match stream {
                Ok(mut book_stream) => {
                    println!("Subscribed to book updates for token");

                    // Collect updates for 5 seconds
                    let result = timeout(Duration::from_secs(5), async {
                        let mut count = 0;
                        while let Some(update) = book_stream.next().await {
                            match update {
                                Ok(snapshot) => {
                                    count += 1;
                                    println!("Book update {}: {} bids, {} asks",
                                        count,
                                        snapshot.bids.len(),
                                        snapshot.asks.len()
                                    );
                                    if count >= 3 {
                                        break;
                                    }
                                }
                                Err(e) => {
                                    println!("Stream error: {:?}", e);
                                    break;
                                }
                            }
                        }
                        count
                    }).await;

                    match result {
                        Ok(count) => println!("Received {} book updates", count),
                        Err(_) => println!("Timeout waiting for updates (this is OK)"),
                    }
                }
                Err(e) => println!("Failed to subscribe: {:?}", e),
            }

            let _ = ws.disconnect().await;
        }
        Err(e) => println!("Failed to connect: {:?}", e),
    }
}

#[tokio::test]
#[ignore = "requires network"]
async fn test_ws_connection() {
    let result = WsClobClient::connect(WS_MARKET_URL).await;

    match result {
        Ok(ws) => {
            println!("Successfully connected to WebSocket");
            let _ = ws.disconnect().await;
        }
        Err(e) => {
            println!("Connection failed: {:?}", e);
            // Don't fail - might be network issues
        }
    }
}
```

### 11.3 Create tests/integration_portfolio.rs

```rust
//! Integration tests with portfolio crate.
//! Run with: `cargo test -p clob --test integration_portfolio -- --ignored --nocapture`

use clob::{
    calculate_limit_price, create_order_intent, ClobRestClient, HttpClobClient, Side,
};
use portfolio::{compute_proportional_scaling, Position, ScalingInputs};
use rust_decimal::Decimal;
use std::str::FromStr;
use uuid::Uuid;

const TEST_TOKEN_ID: &str = "21742633143463906290569050155826241533067272736897614950488156847949938836455";
const CLOB_BASE_URL: &str = "https://clob.polymarket.com";

#[tokio::test]
#[ignore = "requires network"]
async fn test_scaling_to_order_intent_pipeline() {
    // Step 1: Get current book data
    let client = HttpClobClient::new(CLOB_BASE_URL);
    let book = client.get_book(TEST_TOKEN_ID).await;

    let book = match book {
        Ok(b) => b,
        Err(e) => {
            println!("Skipping test - couldn't get book: {:?}", e);
            return;
        }
    };

    println!("Got book: {} bids, {} asks", book.bids.len(), book.asks.len());

    // Step 2: Create a mock leader position
    let leader_position = Position::new(
        alloy::primitives::Address::ZERO,
        TEST_TOKEN_ID.to_string(),
        Decimal::from(100),
    );

    // Step 3: Compute scaling (10% follower allocation)
    let inputs = ScalingInputs {
        follower_allocation_usdc: Decimal::from(1000),
        leader_reference_usdc: Decimal::from(10000),
        leader_positions: vec![leader_position],
        follower_positions: vec![],
        min_trade_size: Decimal::from_str("0.01").unwrap(),
    };

    let result = compute_proportional_scaling(inputs).unwrap();

    println!("Scaling result:");
    println!("  Scale: {}", result.scale);

    // Step 4: Convert deltas to order intents
    for delta in &result.target_deltas {
        let side = if delta.is_buy() { Side::Buy } else { Side::Sell };

        // Get reference price from book
        let reference_price = match side {
            Side::Buy => book.best_ask().map(|l| l.price),
            Side::Sell => book.best_bid().map(|l| l.price),
        };

        if let Some(ref_price) = reference_price {
            let limit_price = calculate_limit_price(side, ref_price, 75);

            let intent = create_order_intent(
                Uuid::new_v4(),
                Uuid::new_v4(),
                &delta.market_id,
                &delta.token_id,
                side,
                delta.amount_delta.abs(),
                limit_price,
                75,
                1500,
            );

            println!("Order intent:");
            println!("  Side: {:?}", intent.side);
            println!("  Size: {}", intent.size);
            println!("  Limit price: {} (ref: {})", intent.limit_price, ref_price);
            println!("  Expires: {}ms from now", 1500);
        }
    }
}
```

**Run:**
```bash
# Unit tests
cargo test -p clob

# Integration tests (requires network)
cargo test -p clob --test integration_rest -- --ignored --nocapture
cargo test -p clob --test integration_ws -- --ignored --nocapture
cargo test -p clob --test integration_portfolio -- --ignored --nocapture
```

---

## Step 12: Re-exports & Documentation

### 12.1 Update lib.rs

```rust
//! # CLOB Crate
//!
//! Polymarket CLOB API client traits, message types, and utilities.
//!
//! ## Features
//!
//! - REST API client for order book data and order submission
//! - WebSocket client for real-time book updates
//! - Message types matching PLAN.md specifications
//! - Utility functions for price calculations
//!
//! ## Example
//!
//! ```ignore
//! use clob::{ClobRestClient, HttpClobClient, Side};
//!
//! let client = HttpClobClient::polygon_mainnet();
//! let book = client.get_book("token_123").await?;
//! println!("Best bid: {:?}", book.best_bid());
//! ```

mod client;
mod error;
mod types;
mod utils;

// Error types
pub use error::ClobError;

// Client traits
pub use client::{ClobRestClient, ClobWsClient, BookStream, TradeStream};

// Client implementations
pub use client::{HttpClobClient, MockClobRestClientImpl};

#[cfg(feature = "ws")]
pub use client::WsClobClient;

// Types
pub use types::{
    // Order types
    Side, OrderType, OrderStatus, OrderInfo,
    // Book types
    BookLevel, BookSnapshot,
    // Message types (from PLAN.md)
    OrderIntentV1, SignedOrderV1, OrderSubmitResultV1, FillEventV1,
    // WebSocket types
    WsMessage, WsBookMessage, WsPriceChange, WsLastTradePrice,
};

// Utilities
pub use utils::{calculate_limit_price, is_book_stale, create_order_intent};

// Re-export commonly used types
pub use rust_decimal::Decimal;
pub use uuid::Uuid;
```

**Run:** `cargo test -p clob && cargo doc -p clob`

---

## File Structure (Final)

```
crates/clob/
├── Cargo.toml
├── IMPLEMENTATION_PLAN.md
├── src/
│   ├── lib.rs              # Re-exports, crate docs
│   ├── error.rs            # ClobError enum
│   ├── types/
│   │   ├── mod.rs          # Type module exports
│   │   ├── order.rs        # Side, OrderType, OrderStatus
│   │   ├── book.rs         # BookLevel, BookSnapshot
│   │   ├── messages.rs     # OrderIntentV1, SignedOrderV1, etc.
│   │   └── ws.rs           # WebSocket message types
│   ├── client/
│   │   ├── mod.rs          # Client module exports
│   │   ├── rest.rs         # ClobRestClient trait
│   │   ├── ws.rs           # ClobWsClient trait
│   │   ├── http.rs         # HttpClobClient implementation
│   │   ├── websocket.rs    # WsClobClient implementation
│   │   └── mock.rs         # Mock implementations
│   └── utils.rs            # Utility functions
└── tests/
    ├── integration_rest.rs     # REST API integration tests
    ├── integration_ws.rs       # WebSocket integration tests
    └── integration_portfolio.rs # Integration with portfolio crate
```

---

## Checklist

- [ ] Step 1: Error types (ClobError)
- [ ] Step 2: Order types (Side, OrderType, OrderStatus)
- [ ] Step 3: Book data types (BookLevel, BookSnapshot)
- [ ] Step 4: Message types (OrderIntentV1, SignedOrderV1, etc.)
- [ ] Step 5: WebSocket message types
- [ ] Step 6: REST client trait
- [ ] Step 7: WebSocket client trait
- [ ] Step 8: Mock implementations
- [ ] Step 9: Real REST client implementation
- [ ] Step 10: Utility functions
- [ ] Step 11: Integration tests
- [ ] Step 12: Re-exports & documentation

---

## Commands

```bash
# Run unit tests only (fast, no network)
cargo test -p clob

# Run specific test
cargo test -p clob test_book_level

# Run with output
cargo test -p clob -- --nocapture

# Run ALL tests including integration tests (requires network)
cargo test -p clob -- --include-ignored --nocapture

# Run only REST integration tests
cargo test -p clob --test integration_rest -- --ignored --nocapture

# Run only WebSocket integration tests
cargo test -p clob --test integration_ws -- --ignored --nocapture

# Run portfolio integration tests
cargo test -p clob --test integration_portfolio -- --ignored --nocapture

# Check compilation
cargo check -p clob

# Run clippy
cargo clippy -p clob

# Generate docs
cargo doc -p clob --open
```

---

## Notes

- **Decimal precision**: Use `rust_decimal` for all price/size calculations
- **Token IDs**: Polymarket uses large integer token IDs (stored as strings)
- **Authentication**: Order submission requires L2 auth (API keys) - handled by signing crate
- **WebSocket**: Market channel is public, user channel requires auth
- **Rate limits**: Be mindful of API rate limits in production
- **Book staleness**: Check book age before using for order pricing (max 1200ms)
- **Order type**: Use FAK (Fill-and-Kill) with 1500ms expiry per PLAN.md

## API Endpoints Reference

### REST (https://clob.polymarket.com)
- `GET /book?token_id=X` - Order book
- `POST /books` - Multiple order books
- `GET /price?token_id=X&side=BUY` - Price
- `GET /midpoint?token_id=X` - Midpoint
- `POST /order` - Submit order (L2 auth)
- `DELETE /cancel` - Cancel order (L2 auth)

### WebSocket
- Market: `wss://ws-subscriptions-clob.polymarket.com/ws/market`
- User: `wss://ws-subscriptions-clob.polymarket.com/ws/user`
