//! Order book types.

use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// A single price level in the order book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookLevel {
    /// Price at this level.
    pub price: Decimal,
    /// Total size available at this level.
    pub size: Decimal,
}

impl BookLevel {
    /// Create a new book level.
    pub fn new(price: Decimal, size: Decimal) -> Self {
        Self { price, size }
    }
}

/// A snapshot of the order book for a token.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookSnapshot {
    /// Token ID this book is for.
    pub token_id: String,
    /// Bid levels (sorted by price descending - best bid first).
    pub bids: Vec<BookLevel>,
    /// Ask levels (sorted by price ascending - best ask first).
    pub asks: Vec<BookLevel>,
    /// Timestamp when this snapshot was created (milliseconds since epoch).
    pub timestamp_ms: i64,
}

impl Default for BookSnapshot {
    fn default() -> Self {
        Self {
            token_id: String::new(),
            bids: Vec::new(),
            asks: Vec::new(),
            timestamp_ms: 0,
        }
    }
}

impl BookSnapshot {
    /// Create a new empty book snapshot.
    pub fn new(token_id: String) -> Self {
        Self {
            token_id,
            bids: Vec::new(),
            asks: Vec::new(),
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
        }
    }

    /// Get the best bid (highest buy price).
    pub fn best_bid(&self) -> Option<&BookLevel> {
        self.bids.first()
    }

    /// Get the best ask (lowest sell price).
    pub fn best_ask(&self) -> Option<&BookLevel> {
        self.asks.first()
    }

    /// Calculate the bid-ask spread.
    pub fn spread(&self) -> Option<Decimal> {
        match (self.best_bid(), self.best_ask()) {
            (Some(bid), Some(ask)) => Some(ask.price - bid.price),
            _ => None,
        }
    }

    /// Calculate the midpoint price.
    pub fn midpoint(&self) -> Option<Decimal> {
        match (self.best_bid(), self.best_ask()) {
            (Some(bid), Some(ask)) => Some((bid.price + ask.price) / Decimal::TWO),
            _ => None,
        }
    }

    /// Get the age of this snapshot in milliseconds.
    pub fn age_ms(&self) -> i64 {
        chrono::Utc::now().timestamp_millis() - self.timestamp_ms
    }

    /// Check if this snapshot is empty (no bids or asks).
    pub fn is_empty(&self) -> bool {
        self.bids.is_empty() && self.asks.is_empty()
    }

    /// Get total bid depth (sum of all bid sizes).
    pub fn bid_depth(&self) -> Decimal {
        self.bids.iter().map(|l| l.size).sum()
    }

    /// Get total ask depth (sum of all ask sizes).
    pub fn ask_depth(&self) -> Decimal {
        self.asks.iter().map(|l| l.size).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;
    use std::str::FromStr;

    fn make_level(price: &str, size: &str) -> BookLevel {
        BookLevel {
            price: Decimal::from_str(price).unwrap(),
            size: Decimal::from_str(size).unwrap(),
        }
    }

    // ==================== BookLevel Tests ====================

    #[test]
    fn test_book_level_creation() {
        let level = BookLevel::new(dec!(0.65), dec!(100.5));
        assert_eq!(level.price, dec!(0.65));
        assert_eq!(level.size, dec!(100.5));
    }

    #[test]
    fn test_book_level_serialization() {
        let level = make_level("0.65", "100.5");
        let json = serde_json::to_string(&level).unwrap();
        let parsed: BookLevel = serde_json::from_str(&json).unwrap();
        assert_eq!(level.price, parsed.price);
        assert_eq!(level.size, parsed.size);
    }

    #[test]
    fn test_book_level_equality() {
        let level1 = make_level("0.65", "100");
        let level2 = make_level("0.65", "100");
        let level3 = make_level("0.66", "100");
        assert_eq!(level1, level2);
        assert_ne!(level1, level3);
    }

    // ==================== BookSnapshot Tests ====================

    #[test]
    fn test_book_snapshot_new() {
        let snapshot = BookSnapshot::new("token_123".to_string());
        assert_eq!(snapshot.token_id, "token_123");
        assert!(snapshot.bids.is_empty());
        assert!(snapshot.asks.is_empty());
        assert!(snapshot.timestamp_ms > 0);
    }

    #[test]
    fn test_book_snapshot_default() {
        let snapshot = BookSnapshot::default();
        assert!(snapshot.token_id.is_empty());
        assert!(snapshot.is_empty());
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
        assert!(snapshot.midpoint().is_none());
        assert!(snapshot.is_empty());
    }

    #[test]
    fn test_book_snapshot_best_bid() {
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![
                make_level("0.60", "100"),
                make_level("0.59", "200"),
            ],
            asks: vec![],
            timestamp_ms: 1700000000000,
        };

        let best_bid = snapshot.best_bid().unwrap();
        assert_eq!(best_bid.price, dec!(0.60));
        assert_eq!(best_bid.size, dec!(100));
    }

    #[test]
    fn test_book_snapshot_best_ask() {
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![],
            asks: vec![
                make_level("0.65", "150"),
                make_level("0.66", "250"),
            ],
            timestamp_ms: 1700000000000,
        };

        let best_ask = snapshot.best_ask().unwrap();
        assert_eq!(best_ask.price, dec!(0.65));
        assert_eq!(best_ask.size, dec!(150));
    }

    #[test]
    fn test_book_snapshot_spread() {
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![make_level("0.60", "100")],
            asks: vec![make_level("0.65", "150")],
            timestamp_ms: 1700000000000,
        };

        assert_eq!(snapshot.spread().unwrap(), dec!(0.05));
    }

    #[test]
    fn test_book_snapshot_midpoint() {
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![make_level("0.60", "100")],
            asks: vec![make_level("0.65", "150")],
            timestamp_ms: 1700000000000,
        };

        assert_eq!(snapshot.midpoint().unwrap(), dec!(0.625));
    }

    #[test]
    fn test_book_snapshot_depth() {
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![
                make_level("0.60", "100"),
                make_level("0.59", "200"),
            ],
            asks: vec![
                make_level("0.65", "150"),
                make_level("0.66", "250"),
            ],
            timestamp_ms: 1700000000000,
        };

        assert_eq!(snapshot.bid_depth(), dec!(300));
        assert_eq!(snapshot.ask_depth(), dec!(400));
    }

    #[test]
    fn test_book_snapshot_age() {
        let now = chrono::Utc::now().timestamp_millis();
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![],
            asks: vec![],
            timestamp_ms: now - 1000, // 1 second ago
        };

        let age = snapshot.age_ms();
        assert!(age >= 1000);
        assert!(age < 2000);
    }

    #[test]
    fn test_book_snapshot_serialization() {
        let snapshot = BookSnapshot {
            token_id: "token_123".to_string(),
            bids: vec![make_level("0.60", "100")],
            asks: vec![make_level("0.65", "150")],
            timestamp_ms: 1700000000000,
        };

        let json = serde_json::to_string(&snapshot).unwrap();
        assert!(json.contains("token_123"));
        assert!(json.contains("0.60"));
        assert!(json.contains("0.65"));

        let parsed: BookSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.token_id, "token_123");
        assert_eq!(parsed.bids.len(), 1);
        assert_eq!(parsed.asks.len(), 1);
    }
}
