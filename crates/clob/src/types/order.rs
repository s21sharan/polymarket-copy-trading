//! Order-related types.

use serde::{Deserialize, Serialize};

/// Order side (buy or sell).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum Side {
    /// Buy order.
    Buy,
    /// Sell order.
    Sell,
}

impl Side {
    /// Returns the opposite side.
    pub fn opposite(&self) -> Self {
        match self {
            Side::Buy => Side::Sell,
            Side::Sell => Side::Buy,
        }
    }
}

/// Order type (time-in-force).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OrderType {
    /// Good-til-canceled.
    Gtc,
    /// Fill-and-kill (partial fills allowed, rest cancelled).
    Fak,
    /// Fill-or-kill (full fill or cancel entirely).
    Fok,
}

/// Order status in the order lifecycle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderStatus {
    /// Order created but not yet signed.
    Created,
    /// Order signed but not yet submitted.
    Signed,
    /// Order submitted to exchange.
    Submitted,
    /// Order accepted by exchange.
    Accepted,
    /// Order rejected by exchange.
    Rejected,
    /// Order partially filled.
    PartiallyFilled,
    /// Order fully filled.
    Filled,
    /// Order canceled.
    Canceled,
    /// Order expired.
    Expired,
    /// Order failed (internal error).
    Failed,
}

impl OrderStatus {
    /// Returns true if this is a terminal status.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            OrderStatus::Rejected
                | OrderStatus::Filled
                | OrderStatus::Canceled
                | OrderStatus::Expired
                | OrderStatus::Failed
        )
    }

    /// Returns true if this status means the order is active.
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            OrderStatus::Accepted | OrderStatus::PartiallyFilled
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ==================== Side Tests ====================

    #[test]
    fn test_side_serialization() {
        assert_eq!(serde_json::to_string(&Side::Buy).unwrap(), "\"BUY\"");
        assert_eq!(serde_json::to_string(&Side::Sell).unwrap(), "\"SELL\"");
    }

    #[test]
    fn test_side_deserialization() {
        let buy: Side = serde_json::from_str("\"BUY\"").unwrap();
        assert_eq!(buy, Side::Buy);

        let sell: Side = serde_json::from_str("\"SELL\"").unwrap();
        assert_eq!(sell, Side::Sell);
    }

    #[test]
    fn test_side_opposite() {
        assert_eq!(Side::Buy.opposite(), Side::Sell);
        assert_eq!(Side::Sell.opposite(), Side::Buy);
    }

    #[test]
    fn test_side_clone_copy() {
        let side = Side::Buy;
        let cloned = side.clone();
        let copied = side;
        assert_eq!(side, cloned);
        assert_eq!(side, copied);
    }

    #[test]
    fn test_side_debug() {
        let debug = format!("{:?}", Side::Buy);
        assert!(debug.contains("Buy"));
    }

    // ==================== OrderType Tests ====================

    #[test]
    fn test_order_type_serialization() {
        assert_eq!(serde_json::to_string(&OrderType::Gtc).unwrap(), "\"GTC\"");
        assert_eq!(serde_json::to_string(&OrderType::Fak).unwrap(), "\"FAK\"");
        assert_eq!(serde_json::to_string(&OrderType::Fok).unwrap(), "\"FOK\"");
    }

    #[test]
    fn test_order_type_deserialization() {
        let gtc: OrderType = serde_json::from_str("\"GTC\"").unwrap();
        assert_eq!(gtc, OrderType::Gtc);

        let fak: OrderType = serde_json::from_str("\"FAK\"").unwrap();
        assert_eq!(fak, OrderType::Fak);

        let fok: OrderType = serde_json::from_str("\"FOK\"").unwrap();
        assert_eq!(fok, OrderType::Fok);
    }

    #[test]
    fn test_order_type_all_variants() {
        let types = vec![OrderType::Gtc, OrderType::Fak, OrderType::Fok];
        for order_type in types {
            let json = serde_json::to_string(&order_type).unwrap();
            let parsed: OrderType = serde_json::from_str(&json).unwrap();
            assert_eq!(order_type, parsed);
        }
    }

    // ==================== OrderStatus Tests ====================

    #[test]
    fn test_order_status_serialization() {
        assert_eq!(
            serde_json::to_string(&OrderStatus::Created).unwrap(),
            "\"CREATED\""
        );
        assert_eq!(
            serde_json::to_string(&OrderStatus::PartiallyFilled).unwrap(),
            "\"PARTIALLY_FILLED\""
        );
    }

    #[test]
    fn test_order_status_deserialization() {
        let created: OrderStatus = serde_json::from_str("\"CREATED\"").unwrap();
        assert_eq!(created, OrderStatus::Created);

        let partial: OrderStatus = serde_json::from_str("\"PARTIALLY_FILLED\"").unwrap();
        assert_eq!(partial, OrderStatus::PartiallyFilled);
    }

    #[test]
    fn test_order_status_all_variants() {
        let statuses = vec![
            OrderStatus::Created,
            OrderStatus::Signed,
            OrderStatus::Submitted,
            OrderStatus::Accepted,
            OrderStatus::Rejected,
            OrderStatus::PartiallyFilled,
            OrderStatus::Filled,
            OrderStatus::Canceled,
            OrderStatus::Expired,
            OrderStatus::Failed,
        ];
        for status in statuses {
            let json = serde_json::to_string(&status).unwrap();
            let parsed: OrderStatus = serde_json::from_str(&json).unwrap();
            assert_eq!(status, parsed);
        }
    }

    #[test]
    fn test_order_status_is_terminal() {
        assert!(!OrderStatus::Created.is_terminal());
        assert!(!OrderStatus::Signed.is_terminal());
        assert!(!OrderStatus::Submitted.is_terminal());
        assert!(!OrderStatus::Accepted.is_terminal());
        assert!(OrderStatus::Rejected.is_terminal());
        assert!(!OrderStatus::PartiallyFilled.is_terminal());
        assert!(OrderStatus::Filled.is_terminal());
        assert!(OrderStatus::Canceled.is_terminal());
        assert!(OrderStatus::Expired.is_terminal());
        assert!(OrderStatus::Failed.is_terminal());
    }

    #[test]
    fn test_order_status_is_active() {
        assert!(!OrderStatus::Created.is_active());
        assert!(!OrderStatus::Signed.is_active());
        assert!(!OrderStatus::Submitted.is_active());
        assert!(OrderStatus::Accepted.is_active());
        assert!(!OrderStatus::Rejected.is_active());
        assert!(OrderStatus::PartiallyFilled.is_active());
        assert!(!OrderStatus::Filled.is_active());
        assert!(!OrderStatus::Canceled.is_active());
        assert!(!OrderStatus::Expired.is_active());
        assert!(!OrderStatus::Failed.is_active());
    }
}
