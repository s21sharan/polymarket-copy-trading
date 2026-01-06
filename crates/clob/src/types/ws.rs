//! WebSocket message types for CLOB real-time updates.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

use super::order::Side;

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

/// Subscribe request for WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsSubscribeRequest {
    /// Message type (always "subscribe").
    #[serde(rename = "type")]
    pub msg_type: String,
    /// Channel to subscribe to.
    pub channel: WsChannel,
    /// Assets (token IDs) to subscribe to.
    pub assets: Vec<String>,
}

impl WsSubscribeRequest {
    /// Create a new market subscription request.
    pub fn market(token_ids: Vec<String>) -> Self {
        Self {
            msg_type: "subscribe".to_string(),
            channel: WsChannel::Market,
            assets: token_ids,
        }
    }

    /// Create a new user subscription request.
    pub fn user(token_ids: Vec<String>) -> Self {
        Self {
            msg_type: "subscribe".to_string(),
            channel: WsChannel::User,
            assets: token_ids,
        }
    }
}

/// Unsubscribe request for WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsUnsubscribeRequest {
    /// Message type (always "unsubscribe").
    #[serde(rename = "type")]
    pub msg_type: String,
    /// Channel to unsubscribe from.
    pub channel: WsChannel,
    /// Assets (token IDs) to unsubscribe from.
    pub assets: Vec<String>,
}

impl WsUnsubscribeRequest {
    /// Create a new market unsubscribe request.
    pub fn market(token_ids: Vec<String>) -> Self {
        Self {
            msg_type: "unsubscribe".to_string(),
            channel: WsChannel::Market,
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

/// Order book update from WebSocket.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WsBookUpdate {
    /// Asset (token ID) this update is for.
    pub asset_id: String,
    /// Market ID.
    pub market: String,
    /// Bid level changes.
    pub bids: Vec<WsBookLevel>,
    /// Ask level changes.
    pub asks: Vec<WsBookLevel>,
    /// Timestamp of update (microseconds since epoch).
    pub timestamp: i64,
    /// Hash for consistency verification.
    #[serde(default)]
    pub hash: Option<String>,
}

impl WsBookUpdate {
    /// Check if this is an empty update (no changes).
    pub fn is_empty(&self) -> bool {
        self.bids.is_empty() && self.asks.is_empty()
    }

    /// Get timestamp in milliseconds.
    pub fn timestamp_ms(&self) -> i64 {
        self.timestamp / 1000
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
}

/// Outgoing WebSocket message types.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WsOutgoingMessage {
    /// Subscribe request.
    Subscribe(WsSubscribeRequest),
    /// Unsubscribe request.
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
        assert_eq!(req.msg_type, "subscribe");
        assert_eq!(req.channel, WsChannel::Market);
        assert_eq!(req.assets, vec!["token_123"]);
    }

    #[test]
    fn test_subscribe_request_user() {
        let req = WsSubscribeRequest::user(vec!["token_123".to_string(), "token_456".to_string()]);
        assert_eq!(req.channel, WsChannel::User);
        assert_eq!(req.assets.len(), 2);
    }

    #[test]
    fn test_subscribe_request_serialization() {
        let req = WsSubscribeRequest::market(vec!["token_123".to_string()]);
        let json = serde_json::to_string(&req).unwrap();
        assert!(json.contains("\"type\":\"subscribe\""));
        assert!(json.contains("\"channel\":\"market\""));
        assert!(json.contains("token_123"));
    }

    // ==================== WsUnsubscribeRequest Tests ====================

    #[test]
    fn test_unsubscribe_request() {
        let req = WsUnsubscribeRequest::market(vec!["token_123".to_string()]);
        assert_eq!(req.msg_type, "unsubscribe");
        assert_eq!(req.channel, WsChannel::Market);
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000, // microseconds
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000,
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
        assert!(json.contains("subscribe"));
        assert!(json.contains("market"));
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000,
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
            timestamp: 1700000000000000,
        };

        let json = serde_json::to_string(&order).unwrap();
        let parsed: WsOrderUpdate = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.id, "order_1");
        assert_eq!(parsed.remaining_size(), dec!(50));
    }
}
