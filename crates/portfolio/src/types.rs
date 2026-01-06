//! Core types for portfolio management.

use alloy::primitives::Address;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};

/// Market outcome type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// Yes outcome.
    Yes,
    /// No outcome.
    No,
    /// Other/unknown outcome.
    Other,
}

/// A position representing token holdings for a wallet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Position {
    /// Wallet address that owns this position.
    pub owner_wallet: Address,
    /// Token ID (Polymarket token identifier).
    pub token_id: String,
    /// Current balance of tokens.
    pub balance: Decimal,
    /// Last block number when this position was updated.
    pub last_block: Option<u64>,
}

impl Position {
    /// Create a new position with the given parameters.
    pub fn new(owner_wallet: Address, token_id: String, balance: Decimal) -> Self {
        Self {
            owner_wallet,
            token_id,
            balance,
            last_block: None,
        }
    }

    /// Returns true if this position has zero balance.
    pub fn is_empty(&self) -> bool {
        self.balance.is_zero()
    }

    /// Apply a delta to this position, returning a new position with updated balance.
    ///
    /// The new balance is clamped to zero (cannot go negative).
    /// Updates the last_block if provided.
    pub fn apply_delta(&self, delta: Decimal, block_number: Option<u64>) -> Self {
        let new_balance = (self.balance + delta).max(Decimal::ZERO);
        Self {
            owner_wallet: self.owner_wallet,
            token_id: self.token_id.clone(),
            balance: new_balance,
            last_block: block_number.or(self.last_block),
        }
    }

    /// Apply a PositionDelta to this position if the token_id matches.
    ///
    /// Returns None if token_id doesn't match.
    pub fn apply_position_delta(
        &self,
        delta: &PositionDelta,
        block_number: Option<u64>,
    ) -> Option<Self> {
        if self.token_id != delta.token_id {
            return None;
        }
        Some(self.apply_delta(delta.amount_delta, block_number))
    }
}

/// A change in position (delta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PositionDelta {
    /// Token ID affected.
    pub token_id: String,
    /// Market ID this token belongs to.
    pub market_id: String,
    /// Outcome type (Yes/No/Other).
    pub outcome: Outcome,
    /// Amount change (positive = buy, negative = sell).
    pub amount_delta: Decimal,
}

impl PositionDelta {
    /// Returns true if this delta represents a buy (positive amount).
    pub fn is_buy(&self) -> bool {
        self.amount_delta.is_sign_positive() && !self.amount_delta.is_zero()
    }

    /// Returns true if this delta represents a sell (negative amount).
    pub fn is_sell(&self) -> bool {
        self.amount_delta.is_sign_negative()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    // ==================== Outcome Tests ====================

    #[test]
    fn test_outcome_serialization() {
        let yes = Outcome::Yes;
        let json = serde_json::to_string(&yes).unwrap();
        assert_eq!(json, "\"Yes\"");

        let parsed: Outcome = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, Outcome::Yes);
    }

    #[test]
    fn test_outcome_all_variants() {
        let outcomes = vec![Outcome::Yes, Outcome::No, Outcome::Other];
        for outcome in outcomes {
            let json = serde_json::to_string(&outcome).unwrap();
            let parsed: Outcome = serde_json::from_str(&json).unwrap();
            assert_eq!(outcome, parsed);
        }
    }

    #[test]
    fn test_outcome_debug() {
        let outcome = Outcome::Yes;
        let debug = format!("{:?}", outcome);
        assert!(debug.contains("Yes"));
    }

    #[test]
    fn test_outcome_clone_copy() {
        let outcome = Outcome::Yes;
        let cloned = outcome.clone();
        let copied = outcome;
        assert_eq!(outcome, cloned);
        assert_eq!(outcome, copied);
    }

    // ==================== Position Tests ====================

    #[test]
    fn test_position_creation() {
        let pos = Position {
            owner_wallet: Address::ZERO,
            token_id: "token_123".to_string(),
            balance: Decimal::from(100),
            last_block: Some(12345678),
        };

        assert_eq!(pos.token_id, "token_123");
        assert_eq!(pos.balance, Decimal::from(100));
        assert_eq!(pos.last_block, Some(12345678));
    }

    #[test]
    fn test_position_serialization() {
        let pos = Position {
            owner_wallet: Address::ZERO,
            token_id: "token_123".to_string(),
            balance: Decimal::from_str("100.5").unwrap(),
            last_block: Some(12345678),
        };

        let json = serde_json::to_string(&pos).unwrap();
        let parsed: Position = serde_json::from_str(&json).unwrap();

        assert_eq!(pos.token_id, parsed.token_id);
        assert_eq!(pos.balance, parsed.balance);
    }

    #[test]
    fn test_position_zero_balance() {
        let pos = Position {
            owner_wallet: Address::ZERO,
            token_id: "token_123".to_string(),
            balance: Decimal::ZERO,
            last_block: None,
        };

        assert!(pos.balance.is_zero());
        assert!(pos.last_block.is_none());
    }

    #[test]
    fn test_position_clone() {
        let pos = Position {
            owner_wallet: Address::ZERO,
            token_id: "token_123".to_string(),
            balance: Decimal::from(50),
            last_block: Some(100),
        };

        let cloned = pos.clone();
        assert_eq!(pos.token_id, cloned.token_id);
        assert_eq!(pos.balance, cloned.balance);
    }

    // ==================== PositionDelta Tests ====================

    #[test]
    fn test_position_delta_positive() {
        let delta = PositionDelta {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from_str("10.5").unwrap(),
        };

        assert!(delta.amount_delta.is_sign_positive());
        assert_eq!(delta.outcome, Outcome::Yes);
    }

    #[test]
    fn test_position_delta_negative() {
        let delta = PositionDelta {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::No,
            amount_delta: Decimal::from_str("-5.0").unwrap(),
        };

        assert!(delta.amount_delta.is_sign_negative());
    }

    #[test]
    fn test_position_delta_serialization() {
        let delta = PositionDelta {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from_str("10.5").unwrap(),
        };

        let json = serde_json::to_string(&delta).unwrap();
        assert!(json.contains("token_123"));
        assert!(json.contains("market_456"));
        assert!(json.contains("Yes"));

        let parsed: PositionDelta = serde_json::from_str(&json).unwrap();
        assert_eq!(delta.token_id, parsed.token_id);
        assert_eq!(delta.amount_delta, parsed.amount_delta);
    }

    #[test]
    fn test_position_delta_is_buy_sell() {
        let buy_delta = PositionDelta {
            token_id: "t1".to_string(),
            market_id: "m1".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from(10),
        };

        let sell_delta = PositionDelta {
            token_id: "t1".to_string(),
            market_id: "m1".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from(-10),
        };

        let zero_delta = PositionDelta {
            token_id: "t1".to_string(),
            market_id: "m1".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::ZERO,
        };

        assert!(buy_delta.is_buy());
        assert!(!buy_delta.is_sell());

        assert!(sell_delta.is_sell());
        assert!(!sell_delta.is_buy());

        assert!(!zero_delta.is_buy());
        assert!(!zero_delta.is_sell());
    }

    // ==================== Position Helper Tests ====================

    #[test]
    fn test_position_new() {
        let pos = Position::new(
            Address::ZERO,
            "token_123".to_string(),
            Decimal::from(100),
        );

        assert_eq!(pos.owner_wallet, Address::ZERO);
        assert_eq!(pos.token_id, "token_123");
        assert_eq!(pos.balance, Decimal::from(100));
        assert!(pos.last_block.is_none());
    }

    #[test]
    fn test_position_is_empty_zero() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::ZERO);
        assert!(pos.is_empty());
    }

    #[test]
    fn test_position_is_empty_nonzero() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(1));
        assert!(!pos.is_empty());
    }

    #[test]
    fn test_position_is_empty_negative() {
        // Negative balance shouldn't happen but test behavior
        let pos = Position::new(
            Address::ZERO,
            "token_123".to_string(),
            Decimal::from(-1),
        );
        assert!(!pos.is_empty());
    }

    #[test]
    fn test_position_apply_delta_positive() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        let new_pos = pos.apply_delta(Decimal::from(50), None);

        assert_eq!(new_pos.balance, Decimal::from(150));
        assert_eq!(new_pos.token_id, "token_123");
        assert!(new_pos.last_block.is_none());
    }

    #[test]
    fn test_position_apply_delta_negative() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        let new_pos = pos.apply_delta(Decimal::from(-30), None);

        assert_eq!(new_pos.balance, Decimal::from(70));
    }

    #[test]
    fn test_position_apply_delta_clamped_to_zero() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(50));
        let new_pos = pos.apply_delta(Decimal::from(-100), None);

        // Should be clamped to zero, not go negative
        assert_eq!(new_pos.balance, Decimal::ZERO);
        assert!(new_pos.is_empty());
    }

    #[test]
    fn test_position_apply_delta_with_block_number() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        let new_pos = pos.apply_delta(Decimal::from(10), Some(12345));

        assert_eq!(new_pos.balance, Decimal::from(110));
        assert_eq!(new_pos.last_block, Some(12345));
    }

    #[test]
    fn test_position_apply_delta_preserves_block_number() {
        let mut pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        pos.last_block = Some(100);

        let new_pos = pos.apply_delta(Decimal::from(10), None);

        // Should preserve existing block number
        assert_eq!(new_pos.last_block, Some(100));
    }

    #[test]
    fn test_position_apply_delta_updates_block_number() {
        let mut pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        pos.last_block = Some(100);

        let new_pos = pos.apply_delta(Decimal::from(10), Some(200));

        // Should update to new block number
        assert_eq!(new_pos.last_block, Some(200));
    }

    #[test]
    fn test_position_apply_position_delta_matching() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        let delta = PositionDelta {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from(25),
        };

        let result = pos.apply_position_delta(&delta, Some(500));
        assert!(result.is_some());

        let new_pos = result.unwrap();
        assert_eq!(new_pos.balance, Decimal::from(125));
        assert_eq!(new_pos.last_block, Some(500));
    }

    #[test]
    fn test_position_apply_position_delta_non_matching() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        let delta = PositionDelta {
            token_id: "different_token".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from(25),
        };

        let result = pos.apply_position_delta(&delta, Some(500));
        assert!(result.is_none());
    }

    #[test]
    fn test_position_apply_position_delta_sell() {
        let pos = Position::new(Address::ZERO, "token_123".to_string(), Decimal::from(100));
        let delta = PositionDelta {
            token_id: "token_123".to_string(),
            market_id: "market_456".to_string(),
            outcome: Outcome::Yes,
            amount_delta: Decimal::from(-40),
        };

        let result = pos.apply_position_delta(&delta, None);
        assert!(result.is_some());

        let new_pos = result.unwrap();
        assert_eq!(new_pos.balance, Decimal::from(60));
    }
}
