//! CLOB REST API client trait and types.

use async_trait::async_trait;
use rust_decimal::Decimal;

use crate::error::ClobError;
use crate::types::{BookSnapshot, OrderInfo, Side};

/// Request parameters for fetching the order book.
#[derive(Debug, Clone)]
pub struct GetBookParams {
    /// Token ID to get book for.
    pub token_id: String,
}

/// Request parameters for submitting an order.
#[derive(Debug, Clone)]
pub struct PostOrderParams {
    /// Order payload (EIP-712 signed order).
    pub order: serde_json::Value,
    /// Owner address.
    pub owner: String,
    /// Order type (GTC, FAK, FOK).
    pub order_type: String,
}

/// Response from order submission.
#[derive(Debug, Clone)]
pub struct PostOrderResponse {
    /// Whether the order was successfully submitted.
    pub success: bool,
    /// Error message if submission failed.
    pub error_msg: Option<String>,
    /// Order ID assigned by exchange.
    pub order_id: Option<String>,
    /// Transaction hash if applicable.
    pub tx_hash: Option<String>,
}

/// Request parameters for canceling an order.
#[derive(Debug, Clone)]
pub struct CancelOrderParams {
    /// Order ID to cancel.
    pub order_id: String,
}

/// Response from order cancellation.
#[derive(Debug, Clone)]
pub struct CancelOrderResponse {
    /// Whether the cancellation was successful.
    pub success: bool,
    /// Canceled order ID.
    pub order_id: String,
}

/// Request parameters for getting orders.
#[derive(Debug, Clone, Default)]
pub struct GetOrdersParams {
    /// Filter by market (optional).
    pub market: Option<String>,
    /// Filter by asset/token (optional).
    pub asset_id: Option<String>,
    /// Maximum number of orders to return.
    pub limit: Option<u32>,
}

/// Request parameters for getting trades.
#[derive(Debug, Clone, Default)]
pub struct GetTradesParams {
    /// Filter by market (optional).
    pub market: Option<String>,
    /// Filter by asset/token (optional).
    pub asset_id: Option<String>,
    /// Maximum number of trades to return.
    pub limit: Option<u32>,
}

/// Trade record from the exchange.
#[derive(Debug, Clone)]
pub struct TradeRecord {
    /// Trade ID.
    pub id: String,
    /// Market ID.
    pub market: String,
    /// Asset (token) ID.
    pub asset_id: String,
    /// Trade side.
    pub side: Side,
    /// Trade price.
    pub price: Decimal,
    /// Trade size.
    pub size: Decimal,
    /// Fee paid.
    pub fee: Decimal,
    /// Timestamp (milliseconds since epoch).
    pub timestamp_ms: i64,
}

/// Price response from the API.
#[derive(Debug, Clone)]
pub struct PriceResponse {
    /// Token ID.
    pub token_id: String,
    /// Current price.
    pub price: Decimal,
}

/// Midpoint response from the API.
#[derive(Debug, Clone)]
pub struct MidpointResponse {
    /// Token ID.
    pub token_id: String,
    /// Midpoint price.
    pub mid: Decimal,
}

/// Spread response from the API.
#[derive(Debug, Clone)]
pub struct SpreadResponse {
    /// Token ID.
    pub token_id: String,
    /// Spread value.
    pub spread: Decimal,
}

/// Async trait for CLOB REST API operations.
///
/// This trait defines the interface for interacting with the Polymarket CLOB API.
/// Implementations can be real HTTP clients or mock clients for testing.
#[async_trait]
pub trait ClobClient: Send + Sync {
    /// Get the order book for a token.
    ///
    /// # Arguments
    /// * `params` - Parameters including the token ID
    ///
    /// # Returns
    /// The current order book snapshot
    async fn get_book(&self, params: GetBookParams) -> Result<BookSnapshot, ClobError>;

    /// Get the current price for a token.
    ///
    /// # Arguments
    /// * `token_id` - The token ID to get price for
    ///
    /// # Returns
    /// The current price
    async fn get_price(&self, token_id: &str) -> Result<PriceResponse, ClobError>;

    /// Get the midpoint price for a token.
    ///
    /// # Arguments
    /// * `token_id` - The token ID to get midpoint for
    ///
    /// # Returns
    /// The midpoint price between best bid and ask
    async fn get_midpoint(&self, token_id: &str) -> Result<MidpointResponse, ClobError>;

    /// Get the spread for a token.
    ///
    /// # Arguments
    /// * `token_id` - The token ID to get spread for
    ///
    /// # Returns
    /// The current bid-ask spread
    async fn get_spread(&self, token_id: &str) -> Result<SpreadResponse, ClobError>;

    /// Submit a new order.
    ///
    /// # Arguments
    /// * `params` - Order submission parameters
    ///
    /// # Returns
    /// The result of the order submission
    async fn post_order(&self, params: PostOrderParams) -> Result<PostOrderResponse, ClobError>;

    /// Cancel an existing order.
    ///
    /// # Arguments
    /// * `params` - Order cancellation parameters
    ///
    /// # Returns
    /// The result of the cancellation
    async fn cancel_order(
        &self,
        params: CancelOrderParams,
    ) -> Result<CancelOrderResponse, ClobError>;

    /// Get orders for the authenticated user.
    ///
    /// # Arguments
    /// * `params` - Query parameters for filtering orders
    ///
    /// # Returns
    /// List of orders matching the criteria
    async fn get_orders(&self, params: GetOrdersParams) -> Result<Vec<OrderInfo>, ClobError>;

    /// Get trades for the authenticated user.
    ///
    /// # Arguments
    /// * `params` - Query parameters for filtering trades
    ///
    /// # Returns
    /// List of trades matching the criteria
    async fn get_trades(&self, params: GetTradesParams) -> Result<Vec<TradeRecord>, ClobError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    // ==================== GetBookParams Tests ====================

    #[test]
    fn test_get_book_params_creation() {
        let params = GetBookParams {
            token_id: "token_123".to_string(),
        };
        assert_eq!(params.token_id, "token_123");
    }

    #[test]
    fn test_get_book_params_clone() {
        let params = GetBookParams {
            token_id: "token_123".to_string(),
        };
        let cloned = params.clone();
        assert_eq!(params.token_id, cloned.token_id);
    }

    // ==================== PostOrderParams Tests ====================

    #[test]
    fn test_post_order_params_creation() {
        let params = PostOrderParams {
            order: serde_json::json!({"test": "data"}),
            owner: "0x1234".to_string(),
            order_type: "FAK".to_string(),
        };
        assert_eq!(params.owner, "0x1234");
        assert_eq!(params.order_type, "FAK");
    }

    // ==================== PostOrderResponse Tests ====================

    #[test]
    fn test_post_order_response_success() {
        let response = PostOrderResponse {
            success: true,
            error_msg: None,
            order_id: Some("order_123".to_string()),
            tx_hash: None,
        };
        assert!(response.success);
        assert!(response.order_id.is_some());
    }

    #[test]
    fn test_post_order_response_failure() {
        let response = PostOrderResponse {
            success: false,
            error_msg: Some("insufficient funds".to_string()),
            order_id: None,
            tx_hash: None,
        };
        assert!(!response.success);
        assert!(response.error_msg.is_some());
    }

    // ==================== CancelOrderParams Tests ====================

    #[test]
    fn test_cancel_order_params() {
        let params = CancelOrderParams {
            order_id: "order_123".to_string(),
        };
        assert_eq!(params.order_id, "order_123");
    }

    // ==================== CancelOrderResponse Tests ====================

    #[test]
    fn test_cancel_order_response() {
        let response = CancelOrderResponse {
            success: true,
            order_id: "order_123".to_string(),
        };
        assert!(response.success);
        assert_eq!(response.order_id, "order_123");
    }

    // ==================== GetOrdersParams Tests ====================

    #[test]
    fn test_get_orders_params_default() {
        let params = GetOrdersParams::default();
        assert!(params.market.is_none());
        assert!(params.asset_id.is_none());
        assert!(params.limit.is_none());
    }

    #[test]
    fn test_get_orders_params_with_filters() {
        let params = GetOrdersParams {
            market: Some("mkt_123".to_string()),
            asset_id: Some("token_123".to_string()),
            limit: Some(50),
        };
        assert_eq!(params.market, Some("mkt_123".to_string()));
        assert_eq!(params.limit, Some(50));
    }

    // ==================== GetTradesParams Tests ====================

    #[test]
    fn test_get_trades_params_default() {
        let params = GetTradesParams::default();
        assert!(params.market.is_none());
        assert!(params.asset_id.is_none());
        assert!(params.limit.is_none());
    }

    // ==================== TradeRecord Tests ====================

    #[test]
    fn test_trade_record_creation() {
        let trade = TradeRecord {
            id: "trade_123".to_string(),
            market: "mkt_123".to_string(),
            asset_id: "token_123".to_string(),
            side: Side::Buy,
            price: Decimal::new(65, 2), // 0.65
            size: Decimal::new(100, 0),
            fee: Decimal::new(1, 2), // 0.01
            timestamp_ms: 1700000000000,
        };
        assert_eq!(trade.id, "trade_123");
        assert_eq!(trade.side, Side::Buy);
    }

    // ==================== PriceResponse Tests ====================

    #[test]
    fn test_price_response() {
        let response = PriceResponse {
            token_id: "token_123".to_string(),
            price: Decimal::new(65, 2),
        };
        assert_eq!(response.token_id, "token_123");
        assert_eq!(response.price, Decimal::new(65, 2));
    }

    // ==================== MidpointResponse Tests ====================

    #[test]
    fn test_midpoint_response() {
        let response = MidpointResponse {
            token_id: "token_123".to_string(),
            mid: Decimal::new(625, 3), // 0.625
        };
        assert_eq!(response.token_id, "token_123");
    }

    // ==================== SpreadResponse Tests ====================

    #[test]
    fn test_spread_response() {
        let response = SpreadResponse {
            token_id: "token_123".to_string(),
            spread: Decimal::new(5, 2), // 0.05
        };
        assert_eq!(response.token_id, "token_123");
        assert_eq!(response.spread, Decimal::new(5, 2));
    }

    // ==================== Trait Object Tests ====================

    // Verify the trait is object-safe by checking it can be used as a trait object
    fn _assert_trait_object_safe(_client: &dyn ClobClient) {}

    #[test]
    fn test_trait_is_send_sync() {
        // ClobClient requires Send + Sync, so any implementation must be Send + Sync
        // The trait definition enforces this at compile time
        fn _assert_send_sync<T: Send + Sync + ?Sized>() {}
        _assert_send_sync::<dyn ClobClient>();
    }
}
