//! Message types for inter-service communication (from PLAN.md section 8).

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::order::{OrderStatus, OrderType, Side};

/// Order intent message (from Execution Engine to Order Router).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderIntentV1 {
    /// Schema identifier.
    pub schema: String,
    /// Plan ID that triggered this order.
    pub plan_id: Uuid,
    /// Copy relationship ID.
    pub relationship_id: Uuid,
    /// Client-generated order ID.
    pub client_order_id: Uuid,
    /// Market ID.
    pub market_id: String,
    /// Token ID to trade.
    pub token_id: String,
    /// Order side (buy or sell).
    pub side: Side,
    /// Order size in token units.
    pub size: Decimal,
    /// Order type (GTC, FAK, FOK).
    pub order_type: OrderType,
    /// Limit price.
    pub limit_price: Decimal,
    /// Maximum slippage in basis points.
    pub max_slippage_bps: u16,
    /// Order expiration timestamp (milliseconds since epoch).
    pub expires_at_ms: i64,
}

impl OrderIntentV1 {
    /// Schema name for this message type.
    pub const SCHEMA: &'static str = "OrderIntentV1";

    /// Create a new order intent.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        plan_id: Uuid,
        relationship_id: Uuid,
        market_id: String,
        token_id: String,
        side: Side,
        size: Decimal,
        order_type: OrderType,
        limit_price: Decimal,
        max_slippage_bps: u16,
        expires_at_ms: i64,
    ) -> Self {
        Self {
            schema: Self::SCHEMA.to_string(),
            plan_id,
            relationship_id,
            client_order_id: Uuid::new_v4(),
            market_id,
            token_id,
            side,
            size,
            order_type,
            limit_price,
            max_slippage_bps,
            expires_at_ms,
        }
    }
}

/// Signed order message (from Signer to Order Router).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SignedOrderV1 {
    /// Schema identifier.
    pub schema: String,
    /// Client-generated order ID.
    pub client_order_id: Uuid,
    /// Follower's proxy wallet address.
    pub follower_proxy_wallet: String,
    /// EIP-712 typed data.
    pub typed_data: serde_json::Value,
    /// Signature.
    pub signature: String,
    /// Signing key ID used.
    pub signing_key_id: Uuid,
    /// Timestamp when signed (milliseconds since epoch).
    pub signed_at_ms: i64,
}

impl SignedOrderV1 {
    /// Schema name for this message type.
    pub const SCHEMA: &'static str = "SignedOrderV1";
}

/// Order submission result message (from Order Router).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderSubmitResultV1 {
    /// Schema identifier.
    pub schema: String,
    /// Client-generated order ID.
    pub client_order_id: Uuid,
    /// Order status after submission.
    pub status: OrderStatus,
    /// Exchange-assigned order ID (if accepted).
    pub exchange_order_id: Option<String>,
    /// Timestamp when submitted (milliseconds since epoch).
    pub submitted_at_ms: i64,
    /// Error message (if rejected).
    pub error: Option<String>,
}

impl OrderSubmitResultV1 {
    /// Schema name for this message type.
    pub const SCHEMA: &'static str = "OrderSubmitResultV1";

    /// Create a successful result.
    pub fn accepted(client_order_id: Uuid, exchange_order_id: String) -> Self {
        Self {
            schema: Self::SCHEMA.to_string(),
            client_order_id,
            status: OrderStatus::Accepted,
            exchange_order_id: Some(exchange_order_id),
            submitted_at_ms: chrono::Utc::now().timestamp_millis(),
            error: None,
        }
    }

    /// Create a rejected result.
    pub fn rejected(client_order_id: Uuid, error: String) -> Self {
        Self {
            schema: Self::SCHEMA.to_string(),
            client_order_id,
            status: OrderStatus::Rejected,
            exchange_order_id: None,
            submitted_at_ms: chrono::Utc::now().timestamp_millis(),
            error: Some(error),
        }
    }

    /// Check if the order was accepted.
    pub fn is_accepted(&self) -> bool {
        self.status == OrderStatus::Accepted
    }
}

/// Fill event message (from exchange via CLOB WS).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FillEventV1 {
    /// Schema identifier.
    pub schema: String,
    /// Exchange-assigned order ID.
    pub exchange_order_id: String,
    /// Client-generated order ID.
    pub client_order_id: Uuid,
    /// Token ID traded.
    pub token_id: String,
    /// Order side.
    pub side: Side,
    /// Size filled in this event.
    pub filled_size: Decimal,
    /// Average fill price.
    pub avg_price: Decimal,
    /// Fee paid for this fill.
    pub fee_paid: Decimal,
    /// Timestamp of fill (milliseconds since epoch).
    pub fill_time_ms: i64,
}

impl FillEventV1 {
    /// Schema name for this message type.
    pub const SCHEMA: &'static str = "FillEventV1";

    /// Calculate the notional value of this fill.
    pub fn notional_value(&self) -> Decimal {
        self.filled_size * self.avg_price
    }
}

/// Order info returned from API queries.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderInfo {
    /// Exchange-assigned order ID.
    pub order_id: String,
    /// Token ID.
    pub token_id: String,
    /// Order side.
    pub side: Side,
    /// Order price.
    pub price: Decimal,
    /// Original order size.
    pub size: Decimal,
    /// Amount filled so far.
    pub filled_size: Decimal,
    /// Current order status.
    pub status: OrderStatus,
    /// Creation timestamp (milliseconds since epoch).
    pub created_at_ms: i64,
}

impl OrderInfo {
    /// Get remaining unfilled size.
    pub fn remaining_size(&self) -> Decimal {
        self.size - self.filled_size
    }

    /// Check if order is fully filled.
    pub fn is_filled(&self) -> bool {
        self.filled_size >= self.size
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== OrderIntentV1 Tests ====================

    #[test]
    fn test_order_intent_new() {
        let intent = OrderIntentV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "mkt_123".to_string(),
            "token_456".to_string(),
            Side::Buy,
            dec!(10.5),
            OrderType::Fak,
            dec!(0.65),
            75,
            1700000000000,
        );

        assert_eq!(intent.schema, "OrderIntentV1");
        assert_eq!(intent.side, Side::Buy);
        assert_eq!(intent.size, dec!(10.5));
        assert_eq!(intent.order_type, OrderType::Fak);
    }

    #[test]
    fn test_order_intent_serialization() {
        let intent = OrderIntentV1::new(
            Uuid::nil(),
            Uuid::nil(),
            "mkt_123".to_string(),
            "token_456".to_string(),
            Side::Buy,
            dec!(10),
            OrderType::Fak,
            dec!(0.65),
            75,
            1700000000000,
        );

        let json = serde_json::to_string(&intent).unwrap();
        assert!(json.contains("OrderIntentV1"));
        assert!(json.contains("BUY"));
        assert!(json.contains("FAK"));

        let parsed: OrderIntentV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.schema, "OrderIntentV1");
        assert_eq!(parsed.side, Side::Buy);
    }

    // ==================== SignedOrderV1 Tests ====================

    #[test]
    fn test_signed_order_creation() {
        let signed = SignedOrderV1 {
            schema: SignedOrderV1::SCHEMA.to_string(),
            client_order_id: Uuid::new_v4(),
            follower_proxy_wallet: "0x1234".to_string(),
            typed_data: serde_json::json!({"test": "data"}),
            signature: "0xsig".to_string(),
            signing_key_id: Uuid::new_v4(),
            signed_at_ms: 1700000000000,
        };

        assert_eq!(signed.schema, "SignedOrderV1");
    }

    #[test]
    fn test_signed_order_serialization() {
        let signed = SignedOrderV1 {
            schema: SignedOrderV1::SCHEMA.to_string(),
            client_order_id: Uuid::nil(),
            follower_proxy_wallet: "0x1234".to_string(),
            typed_data: serde_json::json!({}),
            signature: "0xsig".to_string(),
            signing_key_id: Uuid::nil(),
            signed_at_ms: 1700000000000,
        };

        let json = serde_json::to_string(&signed).unwrap();
        assert!(json.contains("SignedOrderV1"));
        assert!(json.contains("0x1234"));

        let parsed: SignedOrderV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.follower_proxy_wallet, "0x1234");
    }

    // ==================== OrderSubmitResultV1 Tests ====================

    #[test]
    fn test_order_submit_result_accepted() {
        let result = OrderSubmitResultV1::accepted(Uuid::new_v4(), "pm_ord_123".to_string());

        assert_eq!(result.schema, "OrderSubmitResultV1");
        assert_eq!(result.status, OrderStatus::Accepted);
        assert!(result.is_accepted());
        assert_eq!(result.exchange_order_id, Some("pm_ord_123".to_string()));
        assert!(result.error.is_none());
    }

    #[test]
    fn test_order_submit_result_rejected() {
        let result = OrderSubmitResultV1::rejected(Uuid::new_v4(), "insufficient funds".to_string());

        assert_eq!(result.status, OrderStatus::Rejected);
        assert!(!result.is_accepted());
        assert!(result.exchange_order_id.is_none());
        assert_eq!(result.error, Some("insufficient funds".to_string()));
    }

    #[test]
    fn test_order_submit_result_serialization() {
        let result = OrderSubmitResultV1::accepted(Uuid::nil(), "pm_ord_123".to_string());

        let json = serde_json::to_string(&result).unwrap();
        assert!(json.contains("OrderSubmitResultV1"));
        assert!(json.contains("ACCEPTED"));
        assert!(json.contains("pm_ord_123"));

        let parsed: OrderSubmitResultV1 = serde_json::from_str(&json).unwrap();
        assert!(parsed.is_accepted());
    }

    // ==================== FillEventV1 Tests ====================

    #[test]
    fn test_fill_event_creation() {
        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: "pm_ord_123".to_string(),
            client_order_id: Uuid::new_v4(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            filled_size: dec!(10),
            avg_price: dec!(0.65),
            fee_paid: dec!(0.01),
            fill_time_ms: 1700000000000,
        };

        assert_eq!(fill.schema, "FillEventV1");
        assert_eq!(fill.side, Side::Buy);
    }

    #[test]
    fn test_fill_event_notional_value() {
        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: "pm_ord_123".to_string(),
            client_order_id: Uuid::new_v4(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            filled_size: dec!(100),
            avg_price: dec!(0.65),
            fee_paid: dec!(0.01),
            fill_time_ms: 1700000000000,
        };

        assert_eq!(fill.notional_value(), dec!(65));
    }

    #[test]
    fn test_fill_event_serialization() {
        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: "pm_ord_123".to_string(),
            client_order_id: Uuid::nil(),
            token_id: "token_456".to_string(),
            side: Side::Sell,
            filled_size: dec!(50),
            avg_price: dec!(0.70),
            fee_paid: dec!(0.005),
            fill_time_ms: 1700000000000,
        };

        let json = serde_json::to_string(&fill).unwrap();
        assert!(json.contains("FillEventV1"));
        assert!(json.contains("SELL"));
        assert!(json.contains("pm_ord_123"));

        let parsed: FillEventV1 = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.side, Side::Sell);
    }

    // ==================== OrderInfo Tests ====================

    #[test]
    fn test_order_info_remaining_size() {
        let order = OrderInfo {
            order_id: "pm_ord_123".to_string(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            size: dec!(100),
            filled_size: dec!(40),
            status: OrderStatus::PartiallyFilled,
            created_at_ms: 1700000000000,
        };

        assert_eq!(order.remaining_size(), dec!(60));
        assert!(!order.is_filled());
    }

    #[test]
    fn test_order_info_is_filled() {
        let order = OrderInfo {
            order_id: "pm_ord_123".to_string(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            size: dec!(100),
            filled_size: dec!(100),
            status: OrderStatus::Filled,
            created_at_ms: 1700000000000,
        };

        assert_eq!(order.remaining_size(), dec!(0));
        assert!(order.is_filled());
    }

    #[test]
    fn test_order_info_serialization() {
        let order = OrderInfo {
            order_id: "pm_ord_123".to_string(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            size: dec!(100),
            filled_size: dec!(0),
            status: OrderStatus::Accepted,
            created_at_ms: 1700000000000,
        };

        let json = serde_json::to_string(&order).unwrap();
        assert!(json.contains("pm_ord_123"));
        assert!(json.contains("ACCEPTED"));

        let parsed: OrderInfo = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.order_id, "pm_ord_123");
    }
}
