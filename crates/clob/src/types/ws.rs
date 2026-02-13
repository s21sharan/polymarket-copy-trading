//! WebSocket message types for CLOB real-time updates.
//!
//! Market channel doc: book uses `bids`/`asks` (response format); `timestamp` is string, milliseconds.

use rust_decimal::Decimal;
use serde::{Deserialize, Deserializer, Serialize};

use super::order::Side;

/// Deserialize timestamp from string or number (Polymarket sends string, e.g. "123456789000").
fn deserialize_timestamp<'de, D>(d: D) -> Result<i64, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Ts {
        S(String),
        N(i64),
    }
    let v = Ts::deserialize(d)?;
    Ok(match v {
        Ts::S(s) => s.parse().map_err(serde::de::Error::custom)?,
        Ts::N(n) => n,
    })
}

/// WebSocket connection state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WsConnectionState {
    /// Not connected.
    Disconnected,
    /// Attempting to connect.
    Connecting,
    /// Connected and ready.
    Connected,
    /// Reconnecting after disconnect.
    Reconnecting,
}

impl Default for WsConnectionState {
    fn default() -> Self {
        Self::Disconnected
    }
}

/// Channel types for WebSocket subscriptions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WsChannel {
    /// Order book updates for a market.
    Market,
    /// User-specific updates (orders, fills).
    User,
}

/// Subscribe request for WebSocket (market channel: "subscribe to more assets" format).
/// Per Polymarket docs: send {"operation": "subscribe", "assets_ids": [...]} after connection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsSubscribeRequest {
    /// Operation: "subscribe" for market channel.
    pub operation: String,
    /// Asset IDs (token IDs). Serialized as "assets_ids" per Polymarket CLOB API.
    #[serde(rename = "assets_ids")]
    pub assets: Vec<String>,
}

impl WsSubscribeRequest {
    /// Create a market subscription request (operation + assets_ids; use after connected to /ws/market).
    pub fn market(token_ids: Vec<String>) -> Self {
        Self {
            operation: "subscribe".to_string(),
            assets: token_ids,
        }
    }

    /// Create a user subscription request (for /ws/user channel; may use markets in future).
    pub fn user(token_ids: Vec<String>) -> Self {
        Self {
            operation: "subscribe".to_string(),
            assets: token_ids,
        }
    }
}

/// Unsubscribe request for WebSocket (market channel).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsUnsubscribeRequest {
    /// Operation: "unsubscribe".
    pub operation: String,
    #[serde(rename = "assets_ids")]
    pub assets: Vec<String>,
}

impl WsUnsubscribeRequest {
    /// Create a new market unsubscribe request.
    pub fn market(token_ids: Vec<String>) -> Self {
        Self {
            operation: "unsubscribe".to_string(),
            assets: token_ids,
        }
    }
}

/// Initial subscription message sent upon connecting to /ws/market.
/// Per Polymarket docs: send {"type": "market", "assets_ids": [...]} on open.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsInitialMarketRequest {
    /// Channel type: "market" (sent on connect).
    #[serde(rename = "type")]
    pub channel_type: String,
    #[serde(rename = "assets_ids")]
    pub assets: Vec<String>,
}

impl WsInitialMarketRequest {
    /// Create initial market subscription (use as first message after connecting to /ws/market).
    pub fn new(token_ids: Vec<String>) -> Self {
        Self {
            channel_type: "market".to_string(),
            assets: token_ids,
        }
    }
}

/// A single price level change in an order book update.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsBookLevel {
    /// Price at this level.
    pub price: Decimal,
    /// New size at this level (0 means remove).
    pub size: Decimal,
}

impl WsBookLevel {
    /// Check if this level should be removed (size is zero).
    pub fn is_removal(&self) -> bool {
        self.size.is_zero()
    }
}

/// Order book update from WebSocket (event_type: "book").
/// Polymarket sends `bids`/`asks` and `timestamp` as string in milliseconds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsBookUpdate {
    /// Asset (token ID) this update is for.
    pub asset_id: String,
    /// Market (condition ID).
    pub market: String,
    /// Bid levels (same as doc response).
    pub bids: Vec<WsBookLevel>,
    /// Ask levels (same as doc response).
    pub asks: Vec<WsBookLevel>,
    /// Timestamp in milliseconds (API sends as string).
    #[serde(deserialize_with = "deserialize_timestamp")]
    pub timestamp: i64,
    /// Hash summary of orderbook content.
    #[serde(default)]
    pub hash: Option<String>,
}

impl WsBookUpdate {
    /// Check if this is an empty update (no changes).
    pub fn is_empty(&self) -> bool {
        self.bids.is_empty() && self.asks.is_empty()
    }

    /// Timestamp in milliseconds (Polymarket sends ms).
    pub fn timestamp_ms(&self) -> i64 {
        self.timestamp
    }
}

/// Trade event from WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsTradeEvent {
    /// Asset (token ID) traded.
    pub asset_id: String,
    /// Trade ID.
    pub id: String,
    /// Trade price.
    pub price: Decimal,
    /// Trade size.
    pub size: Decimal,
    /// Side of the taker.
    pub side: Side,
    /// Timestamp of trade (microseconds since epoch).
    pub timestamp: i64,
}

impl WsTradeEvent {
    /// Get notional value of the trade.
    pub fn notional_value(&self) -> Decimal {
        self.price * self.size
    }

    /// Get timestamp in milliseconds.
    pub fn timestamp_ms(&self) -> i64 {
        self.timestamp / 1000
    }
}

/// Single asset update within a price_change message (best bid/ask snapshot).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsPriceChangeItem {
    /// Asset (token) ID.
    pub asset_id: String,
    /// Last trade price.
    pub price: Decimal,
    /// Trade size.
    pub size: Decimal,
    /// Side of the trade.
    pub side: Side,
    /// Optional hash.
    #[serde(default)]
    pub hash: Option<String>,
    /// Best bid price (optional; when present we can update book cache).
    #[serde(default)]
    pub best_bid: Option<Decimal>,
    /// Best ask price (optional).
    #[serde(default)]
    pub best_ask: Option<Decimal>,
}

/// Last trade price message from WebSocket (event_type: "last_trade_price").
/// Single-asset last trade; we parse and ignore to avoid disconnect (no book update).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsLastTradePrice {
    /// Market (condition) ID.
    pub market: String,
    /// Asset (token) ID.
    pub asset_id: String,
    /// Trade price.
    pub price: Decimal,
    /// Trade size.
    pub size: Decimal,
    /// Fee rate in bps.
    #[serde(default)]
    pub fee_rate_bps: Option<String>,
    /// Side of the trade.
    pub side: Side,
    /// Timestamp (string ms in API).
    #[serde(deserialize_with = "deserialize_timestamp")]
    pub timestamp: i64,
    /// Transaction hash.
    #[serde(default)]
    pub transaction_hash: Option<String>,
}

/// Price change message from WebSocket (event_type: "price_change").
/// Contains best_bid/best_ask per asset; we use it to update book cache when full "book" updates are rare.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsPriceChange {
    /// Market (condition) ID.
    pub market: String,
    /// Per-asset price and best bid/ask.
    #[serde(rename = "price_changes")]
    pub price_changes: Vec<WsPriceChangeItem>,
    /// Timestamp (string ms in API).
    #[serde(deserialize_with = "deserialize_timestamp")]
    pub timestamp: i64,
}

/// User order update from WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsOrderUpdate {
    /// Order ID.
    pub id: String,
    /// Asset (token ID).
    pub asset_id: String,
    /// Order side.
    pub side: Side,
    /// Order price.
    pub price: Decimal,
    /// Original order size.
    pub original_size: Decimal,
    /// Current remaining size.
    pub size_matched: Decimal,
    /// Order status.
    pub status: String,
    /// Timestamp (microseconds since epoch).
    pub timestamp: i64,
}

impl WsOrderUpdate {
    /// Get remaining unfilled size.
    pub fn remaining_size(&self) -> Decimal {
        self.original_size - self.size_matched
    }

    /// Check if the order is fully filled.
    pub fn is_filled(&self) -> bool {
        self.size_matched >= self.original_size
    }
}

/// Incoming WebSocket message types.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "event_type", rename_all = "snake_case")]
pub enum WsMessage {
    /// Order book update.
    Book(WsBookUpdate),
    /// Trade event.
    Trade(WsTradeEvent),
    /// User order update.
    Order(WsOrderUpdate),
    /// Subscription confirmation.
    #[serde(rename = "subscribed")]
    Subscribed {
        /// Channel subscribed to.
        channel: WsChannel,
        /// Assets subscribed to.
        assets: Vec<String>,
    },
    /// Unsubscription confirmation.
    #[serde(rename = "unsubscribed")]
    Unsubscribed {
        /// Channel unsubscribed from.
        channel: WsChannel,
        /// Assets unsubscribed from.
        assets: Vec<String>,
    },
    /// Error message.
    Error {
        /// Error message.
        message: String,
    },
    /// Heartbeat/ping.
    Heartbeat,
    /// Price change (best bid/ask snapshot per asset); Polymarket sends this frequently.
    #[serde(rename = "price_change")]
    PriceChange(WsPriceChange),
    /// Last trade price (single trade); parse and ignore to avoid disconnect.
    #[serde(rename = "last_trade_price")]
    LastTradePrice(WsLastTradePrice),
    /// Market resolved (behind custom_feature_enabled on CLOB). Use to skip trading resolved markets.
    #[serde(rename = "market_resolved")]
    MarketResolved(WsMarketResolved),
}

/// Market resolved message from WebSocket (event_type: "market_resolved").
/// Emitted when a market is resolved; both outcome tokens are then untradeable.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsMarketResolved {
    /// Condition ID of the market.
    pub market: String,
    /// Asset (token) IDs for both outcomes; all are resolved.
    #[serde(rename = "assets_ids")]
    pub assets_ids: Vec<String>,
    /// Winning asset ID (optional in API).
    #[serde(default)]
    pub winning_asset_id: Option<String>,
    /// Winning outcome label (e.g. "Yes").
    #[serde(default)]
    pub winning_outcome: Option<String>,
}

/// Outgoing WebSocket message types.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WsOutgoingMessage {
    /// Initial subscription on connect to /ws/market: {"type": "market", "assets_ids": [...]}.
    InitialMarket(WsInitialMarketRequest),
    /// Subscribe to more assets (after connected): {"operation": "subscribe", "assets_ids": [...]}.
    Subscribe(WsSubscribeRequest),
    /// Unsubscribe: {"operation": "unsubscribe", "assets_ids": [...]}.
    Unsubscribe(WsUnsubscribeRequest),
    /// Ping message.
    Ping { ping: bool },
}

impl WsOutgoingMessage {
    /// Create a ping message.
    pub fn ping() -> Self {
        Self::Ping { ping: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== WsConnectionState Tests ====================

    #[test]
    fn test_connection_state_default() {
        let state = WsConnectionState::default();
        assert_eq!(state, WsConnectionState::Disconnected);
    }

    #[test]
    fn test_connection_state_equality() {
        assert_eq!(WsConnectionState::Connected, WsConnectionState::Connected);
        assert_ne!(WsConnectionState::Connected, WsConnectionState::Disconnected);
    }

    // ==================== WsChannel Tests ====================

    #[test]
    fn test_channel_serialization() {
        assert_eq!(
            serde_json::to_string(&WsChannel::Market).unwrap(),
            "\"market\""
        );
        assert_eq!(serde_json::to_string(&WsChannel::User).unwrap(), "\"user\"");
    }

    #[test]
    fn test_channel_deserialization() {
        let market: WsChannel = serde_json::from_str("\"market\"").unwrap();
        assert_eq!(market, WsChannel::Market);

        let user: WsChannel = serde_json::from_str("\"user\"").unwrap();
        assert_eq!(user, WsChannel::User);
    }

    // ==================== WsSubscribeRequest Tests ====================

    #[test]
    fn test_subscribe_request_market() {
        let req = WsSubscribeRequest::market(vec!["token_123".to_string()]);
        assert_eq!(req.operation, "subscribe");
        assert_eq!(req.assets, vec!["token_123"]);
    }

    #[test]
    fn test_subscribe_request_user() {
        let req = WsSubscribeRequest::user(vec!["token_123".to_string(), "token_456".to_string()]);
        assert_eq!(req.operation, "subscribe");
        assert_eq!(req.assets.len(), 2);
    }

    #[test]
    fn test_subscribe_request_serialization() {
        let req = WsSubscribeRequest::market(vec!["token_123".to_string()]);
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("\"operation\":\"subscribe\""));
        assert!(json.contains("\"assets_ids\""), "Polymarket CLOB expects assets_ids");
        assert!(json.contains("token_123"));
    }

    // ==================== WsUnsubscribeRequest Tests ====================

    #[test]
    fn test_unsubscribe_request() {
        let req = WsUnsubscribeRequest::market(vec!["token_123".to_string()]);
        assert_eq!(req.operation, "unsubscribe");
        assert_eq!(req.assets, vec!["token_123"]);
    }

    #[test]
    fn test_initial_market_serialization() {
        let req = WsInitialMarketRequest::new(vec!["token_123".to_string()]);
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("\"type\":\"market\""));
        assert!(json.contains("\"assets_ids\""));
        assert!(json.contains("token_123"));
    }

    // ==================== WsBookLevel Tests ====================

    #[test]
    fn test_book_level_is_removal() {
        let level = WsBookLevel {
            price: dec!(0.65),
            size: dec!(0),
        };
        assert!(level.is_removal());

        let level2 = WsBookLevel {
            price: dec!(0.65),
            size: dec!(100),
        };
        assert!(!level2.is_removal());
    }

    // ==================== WsBookUpdate Tests ====================

    #[test]
    fn test_book_update_empty() {
        let update = WsBookUpdate {
            asset_id: "token_123".to_string(),
            market: "mkt_123".to_string(),
            bids: vec![],
            asks: vec![],
            timestamp: 1700000000000,
            hash: None,
        };
        assert!(update.is_empty());
    }

    #[test]
    fn test_book_update_not_empty() {
        let update = WsBookUpdate {
            asset_id: "token_123".to_string(),
            market: "mkt_123".to_string(),
            bids: vec![WsBookLevel {
                price: dec!(0.60),
                size: dec!(100),
            }],
            asks: vec![],
            timestamp: 1700000000000,
            hash: None,
        };
        assert!(!update.is_empty());
    }

    #[test]
    fn test_book_update_timestamp_ms() {
        let update = WsBookUpdate {
            asset_id: "token_123".to_string(),
            market: "mkt_123".to_string(),
            bids: vec![],
            asks: vec![],
            timestamp: 1700000000000, // microseconds
            hash: None,
        };
        assert_eq!(update.timestamp_ms(), 1700000000000); // milliseconds
    }

    // ==================== WsTradeEvent Tests ====================

    #[test]
    fn test_trade_event_notional_value() {
        let trade = WsTradeEvent {
            asset_id: "token_123".to_string(),
            id: "trade_1".to_string(),
            price: dec!(0.65),
            size: dec!(100),
            side: Side::Buy,
            timestamp: 1700000000000,
        };
        assert_eq!(trade.notional_value(), dec!(65));
    }

    #[test]
    fn test_trade_event_timestamp_ms() {
        let trade = WsTradeEvent {
            asset_id: "token_123".to_string(),
            id: "trade_1".to_string(),
            price: dec!(0.65),
            size: dec!(100),
            side: Side::Buy,
            timestamp: 1700000000000,
        };
        assert_eq!(trade.timestamp_ms(), 1700000000000);
    }

    // ==================== WsOrderUpdate Tests ====================

    #[test]
    fn test_order_update_remaining_size() {
        let order = WsOrderUpdate {
            id: "order_1".to_string(),
            asset_id: "token_123".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            original_size: dec!(100),
            size_matched: dec!(40),
            status: "live".to_string(),
            timestamp: 1700000000000,
        };
        assert_eq!(order.remaining_size(), dec!(60));
        assert!(!order.is_filled());
    }

    #[test]
    fn test_order_update_is_filled() {
        let order = WsOrderUpdate {
            id: "order_1".to_string(),
            asset_id: "token_123".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            original_size: dec!(100),
            size_matched: dec!(100),
            status: "matched".to_string(),
            timestamp: 1700000000000,
        };
        assert!(order.is_filled());
    }

    // ==================== WsOutgoingMessage Tests ====================

    #[test]
    fn test_outgoing_ping() {
        let ping = WsOutgoingMessage::ping();
        let json = serde_json::to_string(&ping).unwrap();
        assert!(json.contains("\"ping\":true"));
    }

    #[test]
    fn test_outgoing_subscribe_serialization() {
        let msg = WsOutgoingMessage::Subscribe(WsSubscribeRequest::market(vec![
            "token_123".to_string(),
        ]));
        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains("\"operation\":\"subscribe\""));
        assert!(json.contains("\"assets_ids\""));
    }

    // ==================== Serialization Round-trip Tests ====================

    #[test]
    fn test_book_update_serialization() {
        let update = WsBookUpdate {
            asset_id: "token_123".to_string(),
            market: "mkt_123".to_string(),
            bids: vec![WsBookLevel {
                price: dec!(0.60),
                size: dec!(100),
            }],
            asks: vec![WsBookLevel {
                price: dec!(0.65),
                size: dec!(150),
            }],
            timestamp: 1700000000000,
            hash: Some("abc123".to_string()),
        };

        let json = serde_json::to_string(&update).unwrap();
        let parsed: WsBookUpdate = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.asset_id, "token_123");
        assert_eq!(parsed.bids.len(), 1);
        assert_eq!(parsed.asks.len(), 1);
        assert_eq!(parsed.hash, Some("abc123".to_string()));
    }

    #[test]
    fn test_trade_event_serialization() {
        let trade = WsTradeEvent {
            asset_id: "token_123".to_string(),
            id: "trade_1".to_string(),
            price: dec!(0.65),
            size: dec!(100),
            side: Side::Sell,
            timestamp: 1700000000000,
        };

        let json = serde_json::to_string(&trade).unwrap();
        let parsed: WsTradeEvent = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.id, "trade_1");
        assert_eq!(parsed.side, Side::Sell);
    }

    #[test]
    fn test_order_update_serialization() {
        let order = WsOrderUpdate {
            id: "order_1".to_string(),
            asset_id: "token_123".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            original_size: dec!(100),
            size_matched: dec!(50),
            status: "live".to_string(),
            timestamp: 1700000000000,
        };

        let json = serde_json::to_string(&order).unwrap();
        let parsed: WsOrderUpdate = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.id, "order_1");
        assert_eq!(parsed.remaining_size(), dec!(50));
    }
}
