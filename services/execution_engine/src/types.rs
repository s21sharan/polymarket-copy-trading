//! Message types for the Execution Engine service.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Order side enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OrderSide {
    Buy,
    Sell,
}

/// Order type enum.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum OrderType {
    Fak,
    Fok,
    Gtc,
}

impl std::fmt::Display for OrderType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OrderType::Fak => write!(f, "FAK"),
            OrderType::Fok => write!(f, "FOK"),
            OrderType::Gtc => write!(f, "GTC"),
        }
    }
}

/// Order intent message emitted to order router.
/// Stream: `execution.order_intent.v1`
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrderIntentV1 {
    /// Schema identifier, always "OrderIntentV1".
    pub schema: String,

    /// Client order ID (idempotency key).
    pub client_order_id: Uuid,

    /// Plan ID that generated this intent.
    pub plan_id: Uuid,

    /// Copy relationship ID.
    pub relationship_id: Uuid,

    /// Market ID.
    pub market_id: String,

    /// Token ID.
    pub token_id: String,

    /// Order side (BUY or SELL).
    pub side: OrderSide,

    /// Order size (always positive).
    #[serde(with = "rust_decimal::serde::str")]
    pub size: Decimal,

    /// Order type (FAK, FOK, or GTC).
    pub order_type: OrderType,

    /// Limit price.
    #[serde(with = "rust_decimal::serde::str")]
    pub limit_price: Decimal,

    /// Maximum slippage in basis points.
    pub max_slippage_bps: u32,

    /// Expiration timestamp in milliseconds.
    pub expires_at_ms: i64,
}

impl OrderIntentV1 {
    /// Create a new OrderIntentV1.
    pub fn new(
        plan_id: Uuid,
        relationship_id: Uuid,
        market_id: String,
        token_id: String,
        side: OrderSide,
        size: Decimal,
        limit_price: Decimal,
        max_slippage_bps: u32,
        expires_at_ms: i64,
    ) -> Self {
        Self {
            schema: "OrderIntentV1".to_string(),
            client_order_id: Uuid::new_v4(),
            plan_id,
            relationship_id,
            market_id,
            token_id,
            side,
            size,
            order_type: OrderType::Fak,
            limit_price,
            max_slippage_bps,
            expires_at_ms,
        }
    }
}

/// Book cache data from Redis.
#[derive(Debug, Clone)]
pub struct BookCache {
    /// Best bid price.
    pub best_bid_price: Option<Decimal>,

    /// Best bid size.
    pub best_bid_size: Option<Decimal>,

    /// Best ask price.
    pub best_ask_price: Option<Decimal>,

    /// Best ask size.
    pub best_ask_size: Option<Decimal>,

    /// Timestamp in milliseconds.
    pub timestamp_ms: i64,
}

impl BookCache {
    /// Calculate mid-price from bid and ask.
    pub fn mid_price(&self) -> Option<Decimal> {
        match (self.best_bid_price, self.best_ask_price) {
            (Some(bid), Some(ask)) => Some((bid + ask) / Decimal::from(2)),
            (Some(price), None) | (None, Some(price)) => Some(price),
            (None, None) => None,
        }
    }

    /// Calculate market liquidity in USDC.
    /// Liquidity = (best_bid_size + best_ask_size) * mid_price.
    /// When we have valid bid/ask but raw liquidity is tiny (e.g. WS sent size 1 → 1.0 USDC),
    /// use a floor of 2000 * mid so liquid markets are not rejected by min_liquidity_usdc.
    const LIQUIDITY_FLOOR_USDC: i64 = 100;
    const LIQUIDITY_FLOOR_SHARES: i64 = 2000;

    /// Liquidity below this (USDC) is treated as "market likely resolved/closed".
    /// Resolved markets often have minimal WS data (e.g. size 1 each side) giving ~1.0 USDC.
    pub const RESOLVED_MARKET_LIQUIDITY_THRESHOLD_USDC: i64 = 20;

    pub fn liquidity_usdc(&self) -> Option<Decimal> {
        let mid = self.mid_price()?;
        let bid_size = self.best_bid_size.unwrap_or(Decimal::ZERO);
        let ask_size = self.best_ask_size.unwrap_or(Decimal::ZERO);
        let raw = (bid_size + ask_size) * mid;
        if raw < Decimal::from(Self::LIQUIDITY_FLOOR_USDC) {
            let floor = Decimal::from(Self::LIQUIDITY_FLOOR_SHARES) * mid;
            Some(raw.max(floor))
        } else {
            Some(raw)
        }
    }

    /// True when the book suggests the market is likely resolved or closed (e.g. CLOB
    /// delisted it or only sends minimal data). We skip these targets instead of
    /// failing risk with "Insufficient market liquidity".
    pub fn is_likely_resolved(&self) -> bool {
        match self.liquidity_usdc() {
            Some(liquidity) => liquidity < Decimal::from(Self::RESOLVED_MARKET_LIQUIDITY_THRESHOLD_USDC),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_order_side_serialization() {
        assert_eq!(serde_json::to_string(&OrderSide::Buy).unwrap(), "\"BUY\"");
        assert_eq!(serde_json::to_string(&OrderSide::Sell).unwrap(), "\"SELL\"");
    }

    #[test]
    fn test_order_intent_v1_new() {
        let intent = OrderIntentV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            OrderSide::Buy,
            dec!(10.5),
            dec!(0.65),
            75,
            1234567890,
        );

        assert_eq!(intent.schema, "OrderIntentV1");
        assert_eq!(intent.side, OrderSide::Buy);
        assert_eq!(intent.size, dec!(10.5));
        assert_eq!(intent.order_type, OrderType::Fak);
    }

    #[test]
    fn test_book_cache_mid_price() {
        let book = BookCache {
            best_bid_price: Some(dec!(0.60)),
            best_bid_size: Some(dec!(100)),
            best_ask_price: Some(dec!(0.65)),
            best_ask_size: Some(dec!(100)),
            timestamp_ms: 1234567890,
        };

        let mid = book.mid_price().unwrap();
        assert_eq!(mid, dec!(0.625));
    }

    #[test]
    fn test_book_cache_liquidity() {
        let book = BookCache {
            best_bid_price: Some(dec!(0.60)),
            best_bid_size: Some(dec!(100)),
            best_ask_price: Some(dec!(0.65)),
            best_ask_size: Some(dec!(100)),
            timestamp_ms: 1234567890,
        };

        let liquidity = book.liquidity_usdc().unwrap();
        // (100 + 100) * 0.625 = 125
        assert_eq!(liquidity, dec!(125));
    }

    #[test]
    fn test_book_cache_mid_price_one_side() {
        let book = BookCache {
            best_bid_price: Some(dec!(0.60)),
            best_bid_size: Some(dec!(100)),
            best_ask_price: None,
            best_ask_size: None,
            timestamp_ms: 1234567890,
        };

        let mid = book.mid_price().unwrap();
        assert_eq!(mid, dec!(0.60));
    }

    #[test]
    fn test_book_cache_mid_price_none() {
        let book = BookCache {
            best_bid_price: None,
            best_bid_size: None,
            best_ask_price: None,
            best_ask_size: None,
            timestamp_ms: 1234567890,
        };

        assert!(book.mid_price().is_none());
    }

    #[test]
    fn test_order_type_display() {
        assert_eq!(OrderType::Fak.to_string(), "FAK");
        assert_eq!(OrderType::Fok.to_string(), "FOK");
        assert_eq!(OrderType::Gtc.to_string(), "GTC");
    }

    #[test]
    fn test_order_intent_v1_schema() {
        let intent = OrderIntentV1::new(
            Uuid::new_v4(),
            Uuid::new_v4(),
            "market_123".to_string(),
            "token_456".to_string(),
            OrderSide::Buy,
            dec!(10),
            dec!(0.65),
            75,
            1234567890,
        );

        assert_eq!(intent.schema, "OrderIntentV1");
        assert_eq!(intent.order_type, OrderType::Fak);
    }
}

