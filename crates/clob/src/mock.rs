//! Mock implementations of CLOB clients for testing.

use async_trait::async_trait;
use futures::stream;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use crate::client::{
    CancelOrderParams, CancelOrderResponse, ClobClient, GetBookParams, GetOrdersParams,
    GetTradesParams, MidpointResponse, PostOrderParams, PostOrderResponse, PriceResponse,
    SpreadResponse, TradeRecord,
};
use crate::error::ClobError;
use crate::types::{BookLevel, BookSnapshot, OrderInfo, OrderStatus, Side, WsConnectionState};
use crate::ws_client::{ClobWsClient, WsMessageStream};

/// Mock REST client for testing.
///
/// This mock allows you to configure responses for testing various scenarios.
#[derive(Debug, Clone)]
pub struct MockClobClient {
    /// Pre-configured order books by token ID.
    books: Arc<Mutex<HashMap<String, BookSnapshot>>>,
    /// Pre-configured prices by token ID.
    prices: Arc<Mutex<HashMap<String, Decimal>>>,
    /// Pre-configured orders to return.
    orders: Arc<Mutex<Vec<OrderInfo>>>,
    /// Pre-configured trades to return.
    trades: Arc<Mutex<Vec<TradeRecord>>>,
    /// Whether to simulate errors.
    simulate_error: Arc<Mutex<Option<ClobError>>>,
    /// Counter for submitted orders.
    order_counter: Arc<Mutex<u64>>,
}

impl Default for MockClobClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MockClobClient {
    /// Create a new mock client.
    pub fn new() -> Self {
        Self {
            books: Arc::new(Mutex::new(HashMap::new())),
            prices: Arc::new(Mutex::new(HashMap::new())),
            orders: Arc::new(Mutex::new(Vec::new())),
            trades: Arc::new(Mutex::new(Vec::new())),
            simulate_error: Arc::new(Mutex::new(None)),
            order_counter: Arc::new(Mutex::new(0)),
        }
    }

    /// Set a book for a token.
    pub fn with_book(self, token_id: impl Into<String>, book: BookSnapshot) -> Self {
        self.books.lock().unwrap().insert(token_id.into(), book);
        self
    }

    /// Set a price for a token.
    pub fn with_price(self, token_id: impl Into<String>, price: Decimal) -> Self {
        self.prices.lock().unwrap().insert(token_id.into(), price);
        self
    }

    /// Set orders to return.
    pub fn with_orders(self, orders: Vec<OrderInfo>) -> Self {
        *self.orders.lock().unwrap() = orders;
        self
    }

    /// Set trades to return.
    pub fn with_trades(self, trades: Vec<TradeRecord>) -> Self {
        *self.trades.lock().unwrap() = trades;
        self
    }

    /// Configure to simulate an error.
    pub fn with_error(self, error: ClobError) -> Self {
        *self.simulate_error.lock().unwrap() = Some(error);
        self
    }

    /// Clear any configured error.
    pub fn clear_error(&self) {
        *self.simulate_error.lock().unwrap() = None;
    }

    /// Get the number of orders submitted.
    pub fn order_count(&self) -> u64 {
        *self.order_counter.lock().unwrap()
    }

    fn check_error(&self) -> Result<(), ClobError> {
        if let Some(error) = self.simulate_error.lock().unwrap().clone() {
            Err(error)
        } else {
            Ok(())
        }
    }
}

#[async_trait]
impl ClobClient for MockClobClient {
    async fn get_book(&self, params: GetBookParams) -> Result<BookSnapshot, ClobError> {
        self.check_error()?;

        let books = self.books.lock().unwrap();
        books
            .get(&params.token_id)
            .cloned()
            .ok_or_else(|| ClobError::Api {
                code: 404,
                message: format!("Book not found for token {}", params.token_id),
            })
    }

    async fn get_price(&self, token_id: &str) -> Result<PriceResponse, ClobError> {
        self.check_error()?;

        let prices = self.prices.lock().unwrap();
        let price = prices.get(token_id).copied().ok_or_else(|| ClobError::Api {
            code: 404,
            message: format!("Price not found for token {}", token_id),
        })?;

        Ok(PriceResponse {
            token_id: token_id.to_string(),
            price,
        })
    }

    async fn get_midpoint(&self, token_id: &str) -> Result<MidpointResponse, ClobError> {
        self.check_error()?;

        let books = self.books.lock().unwrap();
        let book = books.get(token_id).ok_or_else(|| ClobError::Api {
            code: 404,
            message: format!("Book not found for token {}", token_id),
        })?;

        let mid = book.midpoint().ok_or_else(|| ClobError::Api {
            code: 400,
            message: "Cannot calculate midpoint for empty book".to_string(),
        })?;

        Ok(MidpointResponse {
            token_id: token_id.to_string(),
            mid,
        })
    }

    async fn get_spread(&self, token_id: &str) -> Result<SpreadResponse, ClobError> {
        self.check_error()?;

        let books = self.books.lock().unwrap();
        let book = books.get(token_id).ok_or_else(|| ClobError::Api {
            code: 404,
            message: format!("Book not found for token {}", token_id),
        })?;

        let spread = book.spread().ok_or_else(|| ClobError::Api {
            code: 400,
            message: "Cannot calculate spread for empty book".to_string(),
        })?;

        Ok(SpreadResponse {
            token_id: token_id.to_string(),
            spread,
        })
    }

    async fn post_order(&self, _params: PostOrderParams) -> Result<PostOrderResponse, ClobError> {
        self.check_error()?;

        let mut counter = self.order_counter.lock().unwrap();
        *counter += 1;
        let order_id = format!("mock_order_{}", *counter);

        Ok(PostOrderResponse {
            success: true,
            error_msg: None,
            order_id: Some(order_id),
            tx_hash: None,
        })
    }

    async fn cancel_order(
        &self,
        params: CancelOrderParams,
    ) -> Result<CancelOrderResponse, ClobError> {
        self.check_error()?;

        Ok(CancelOrderResponse {
            success: true,
            order_id: params.order_id,
        })
    }

    async fn get_orders(&self, _params: GetOrdersParams) -> Result<Vec<OrderInfo>, ClobError> {
        self.check_error()?;
        Ok(self.orders.lock().unwrap().clone())
    }

    async fn get_trades(&self, _params: GetTradesParams) -> Result<Vec<TradeRecord>, ClobError> {
        self.check_error()?;
        Ok(self.trades.lock().unwrap().clone())
    }
}

/// Mock WebSocket client for testing.
#[derive(Debug)]
pub struct MockClobWsClient {
    /// Current connection state.
    state: WsConnectionState,
    /// Subscribed market tokens.
    market_subscriptions: Vec<String>,
    /// Subscribed user tokens.
    user_subscriptions: Vec<String>,
    /// Whether to simulate connection error.
    simulate_connect_error: bool,
}

impl Default for MockClobWsClient {
    fn default() -> Self {
        Self::new()
    }
}

impl MockClobWsClient {
    /// Create a new mock WebSocket client.
    pub fn new() -> Self {
        Self {
            state: WsConnectionState::Disconnected,
            market_subscriptions: Vec::new(),
            user_subscriptions: Vec::new(),
            simulate_connect_error: false,
        }
    }

    /// Configure to simulate connection error.
    pub fn with_connect_error(mut self) -> Self {
        self.simulate_connect_error = true;
        self
    }

    /// Get market subscriptions.
    pub fn market_subscriptions(&self) -> &[String] {
        &self.market_subscriptions
    }

    /// Get user subscriptions.
    pub fn user_subscriptions(&self) -> &[String] {
        &self.user_subscriptions
    }
}

#[async_trait]
impl ClobWsClient for MockClobWsClient {
    async fn connect(&mut self) -> Result<(), ClobError> {
        if self.simulate_connect_error {
            return Err(ClobError::Connection("Mock connection error".to_string()));
        }
        self.state = WsConnectionState::Connected;
        Ok(())
    }

    async fn disconnect(&mut self) -> Result<(), ClobError> {
        self.state = WsConnectionState::Disconnected;
        self.market_subscriptions.clear();
        self.user_subscriptions.clear();
        Ok(())
    }

    async fn subscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }
        self.market_subscriptions.extend(token_ids);
        Ok(())
    }

    async fn subscribe_user(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }
        self.user_subscriptions.extend(token_ids);
        Ok(())
    }

    async fn unsubscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }
        self.market_subscriptions
            .retain(|t| !token_ids.contains(t));
        Ok(())
    }

    fn connection_state(&self) -> WsConnectionState {
        self.state
    }

    fn message_stream(&mut self) -> Result<WsMessageStream, ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }
        // Return an empty stream for the mock
        Ok(Box::pin(stream::empty()))
    }
}

/// Builder for creating test order books.
pub struct BookBuilder {
    token_id: String,
    bids: Vec<BookLevel>,
    asks: Vec<BookLevel>,
}

impl BookBuilder {
    /// Create a new book builder.
    pub fn new(token_id: impl Into<String>) -> Self {
        Self {
            token_id: token_id.into(),
            bids: Vec::new(),
            asks: Vec::new(),
        }
    }

    /// Add a bid level.
    pub fn bid(mut self, price: Decimal, size: Decimal) -> Self {
        self.bids.push(BookLevel::new(price, size));
        self
    }

    /// Add an ask level.
    pub fn ask(mut self, price: Decimal, size: Decimal) -> Self {
        self.asks.push(BookLevel::new(price, size));
        self
    }

    /// Build the book snapshot.
    pub fn build(mut self) -> BookSnapshot {
        // Sort bids descending by price
        self.bids.sort_by(|a, b| b.price.cmp(&a.price));
        // Sort asks ascending by price
        self.asks.sort_by(|a, b| a.price.cmp(&b.price));

        BookSnapshot {
            token_id: self.token_id,
            bids: self.bids,
            asks: self.asks,
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
        }
    }
}

/// Builder for creating test orders.
pub struct OrderBuilder {
    order_id: String,
    token_id: String,
    side: Side,
    price: Decimal,
    size: Decimal,
    filled_size: Decimal,
    status: OrderStatus,
}

impl OrderBuilder {
    /// Create a new order builder.
    pub fn new(order_id: impl Into<String>, token_id: impl Into<String>) -> Self {
        Self {
            order_id: order_id.into(),
            token_id: token_id.into(),
            side: Side::Buy,
            price: Decimal::ZERO,
            size: Decimal::ZERO,
            filled_size: Decimal::ZERO,
            status: OrderStatus::Accepted,
        }
    }

    /// Set the order side.
    pub fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    /// Set the order price.
    pub fn price(mut self, price: Decimal) -> Self {
        self.price = price;
        self
    }

    /// Set the order size.
    pub fn size(mut self, size: Decimal) -> Self {
        self.size = size;
        self
    }

    /// Set the filled size.
    pub fn filled(mut self, filled_size: Decimal) -> Self {
        self.filled_size = filled_size;
        self
    }

    /// Set the order status.
    pub fn status(mut self, status: OrderStatus) -> Self {
        self.status = status;
        self
    }

    /// Build the order info.
    pub fn build(self) -> OrderInfo {
        OrderInfo {
            order_id: self.order_id,
            token_id: self.token_id,
            side: self.side,
            price: self.price,
            size: self.size,
            filled_size: self.filled_size,
            status: self.status,
            created_at_ms: chrono::Utc::now().timestamp_millis(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== MockClobClient Tests ====================

    #[tokio::test]
    async fn test_mock_client_new() {
        let client = MockClobClient::new();
        assert_eq!(client.order_count(), 0);
    }

    #[tokio::test]
    async fn test_mock_client_get_book() {
        let book = BookBuilder::new("token_123")
            .bid(dec!(0.60), dec!(100))
            .ask(dec!(0.65), dec!(150))
            .build();

        let client = MockClobClient::new().with_book("token_123", book);

        let result = client
            .get_book(GetBookParams {
                token_id: "token_123".to_string(),
            })
            .await;

        assert!(result.is_ok());
        let snapshot = result.unwrap();
        assert_eq!(snapshot.token_id, "token_123");
        assert_eq!(snapshot.bids.len(), 1);
        assert_eq!(snapshot.asks.len(), 1);
    }

    #[tokio::test]
    async fn test_mock_client_get_book_not_found() {
        let client = MockClobClient::new();

        let result = client
            .get_book(GetBookParams {
                token_id: "unknown".to_string(),
            })
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_mock_client_get_price() {
        let client = MockClobClient::new().with_price("token_123", dec!(0.65));

        let result = client.get_price("token_123").await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().price, dec!(0.65));
    }

    #[tokio::test]
    async fn test_mock_client_get_midpoint() {
        let book = BookBuilder::new("token_123")
            .bid(dec!(0.60), dec!(100))
            .ask(dec!(0.70), dec!(150))
            .build();

        let client = MockClobClient::new().with_book("token_123", book);

        let result = client.get_midpoint("token_123").await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().mid, dec!(0.65));
    }

    #[tokio::test]
    async fn test_mock_client_get_spread() {
        let book = BookBuilder::new("token_123")
            .bid(dec!(0.60), dec!(100))
            .ask(dec!(0.65), dec!(150))
            .build();

        let client = MockClobClient::new().with_book("token_123", book);

        let result = client.get_spread("token_123").await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().spread, dec!(0.05));
    }

    #[tokio::test]
    async fn test_mock_client_post_order() {
        let client = MockClobClient::new();

        let result = client
            .post_order(PostOrderParams {
                order: serde_json::json!({}),
                owner: "0x1234".to_string(),
                order_type: "FAK".to_string(),
            })
            .await;

        assert!(result.is_ok());
        assert!(result.unwrap().success);
        assert_eq!(client.order_count(), 1);
    }

    #[tokio::test]
    async fn test_mock_client_cancel_order() {
        let client = MockClobClient::new();

        let result = client
            .cancel_order(CancelOrderParams {
                order_id: "order_123".to_string(),
            })
            .await;

        assert!(result.is_ok());
        assert!(result.unwrap().success);
    }

    #[tokio::test]
    async fn test_mock_client_get_orders() {
        let orders = vec![
            OrderBuilder::new("order_1", "token_123")
                .side(Side::Buy)
                .price(dec!(0.65))
                .size(dec!(100))
                .build(),
        ];

        let client = MockClobClient::new().with_orders(orders);

        let result = client.get_orders(GetOrdersParams::default()).await;
        assert!(result.is_ok());
        assert_eq!(result.unwrap().len(), 1);
    }

    #[tokio::test]
    async fn test_mock_client_with_error() {
        let client =
            MockClobClient::new().with_error(ClobError::Http("Simulated error".to_string()));

        let result = client.get_price("token_123").await;
        assert!(result.is_err());

        client.clear_error();
        let client = client.with_price("token_123", dec!(0.65));
        let result = client.get_price("token_123").await;
        assert!(result.is_ok());
    }

    // ==================== MockClobWsClient Tests ====================

    #[tokio::test]
    async fn test_mock_ws_client_new() {
        let client = MockClobWsClient::new();
        assert_eq!(client.connection_state(), WsConnectionState::Disconnected);
    }

    #[tokio::test]
    async fn test_mock_ws_client_connect() {
        let mut client = MockClobWsClient::new();
        assert!(client.connect().await.is_ok());
        assert_eq!(client.connection_state(), WsConnectionState::Connected);
        assert!(client.is_connected());
    }

    #[tokio::test]
    async fn test_mock_ws_client_connect_error() {
        let mut client = MockClobWsClient::new().with_connect_error();
        assert!(client.connect().await.is_err());
        assert!(!client.is_connected());
    }

    #[tokio::test]
    async fn test_mock_ws_client_disconnect() {
        let mut client = MockClobWsClient::new();
        client.connect().await.unwrap();
        client.disconnect().await.unwrap();
        assert_eq!(client.connection_state(), WsConnectionState::Disconnected);
    }

    #[tokio::test]
    async fn test_mock_ws_client_subscribe_market() {
        let mut client = MockClobWsClient::new();
        client.connect().await.unwrap();

        client
            .subscribe_market(vec!["token_1".to_string(), "token_2".to_string()])
            .await
            .unwrap();

        assert_eq!(client.market_subscriptions().len(), 2);
    }

    #[tokio::test]
    async fn test_mock_ws_client_subscribe_not_connected() {
        let mut client = MockClobWsClient::new();

        let result = client
            .subscribe_market(vec!["token_1".to_string()])
            .await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_mock_ws_client_subscribe_user() {
        let mut client = MockClobWsClient::new();
        client.connect().await.unwrap();

        client
            .subscribe_user(vec!["token_1".to_string()])
            .await
            .unwrap();

        assert_eq!(client.user_subscriptions().len(), 1);
    }

    #[tokio::test]
    async fn test_mock_ws_client_unsubscribe_market() {
        let mut client = MockClobWsClient::new();
        client.connect().await.unwrap();
        client
            .subscribe_market(vec!["token_1".to_string(), "token_2".to_string()])
            .await
            .unwrap();

        client
            .unsubscribe_market(vec!["token_1".to_string()])
            .await
            .unwrap();

        assert_eq!(client.market_subscriptions().len(), 1);
        assert_eq!(client.market_subscriptions()[0], "token_2");
    }

    #[tokio::test]
    async fn test_mock_ws_client_message_stream_not_connected() {
        let mut client = MockClobWsClient::new();
        assert!(client.message_stream().is_err());
    }

    #[tokio::test]
    async fn test_mock_ws_client_message_stream_connected() {
        let mut client = MockClobWsClient::new();
        client.connect().await.unwrap();
        assert!(client.message_stream().is_ok());
    }

    // ==================== BookBuilder Tests ====================

    #[test]
    fn test_book_builder() {
        let book = BookBuilder::new("token_123")
            .bid(dec!(0.60), dec!(100))
            .bid(dec!(0.59), dec!(200))
            .ask(dec!(0.65), dec!(150))
            .ask(dec!(0.66), dec!(250))
            .build();

        assert_eq!(book.token_id, "token_123");
        assert_eq!(book.bids.len(), 2);
        assert_eq!(book.asks.len(), 2);
        // Bids should be sorted descending
        assert_eq!(book.bids[0].price, dec!(0.60));
        assert_eq!(book.bids[1].price, dec!(0.59));
        // Asks should be sorted ascending
        assert_eq!(book.asks[0].price, dec!(0.65));
        assert_eq!(book.asks[1].price, dec!(0.66));
    }

    // ==================== OrderBuilder Tests ====================

    #[test]
    fn test_order_builder() {
        let order = OrderBuilder::new("order_123", "token_456")
            .side(Side::Sell)
            .price(dec!(0.70))
            .size(dec!(50))
            .filled(dec!(25))
            .status(OrderStatus::PartiallyFilled)
            .build();

        assert_eq!(order.order_id, "order_123");
        assert_eq!(order.token_id, "token_456");
        assert_eq!(order.side, Side::Sell);
        assert_eq!(order.price, dec!(0.70));
        assert_eq!(order.size, dec!(50));
        assert_eq!(order.filled_size, dec!(25));
        assert_eq!(order.status, OrderStatus::PartiallyFilled);
    }
}
