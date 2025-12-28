//! ERC-1155 event types for transfer events.

use alloy::primitives::U256;
use serde::{Deserialize, Serialize};

use crate::types::{Address, TokenId};

/// ERC-1155 TransferSingle event.
///
/// Emitted when a single token type is transferred.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferSingleEvent {
    /// Address that initiated the transfer (may differ from `from`).
    pub operator: Address,
    /// Address tokens are transferred from.
    pub from: Address,
    /// Address tokens are transferred to.
    pub to: Address,
    /// Token ID being transferred (as string for large uint256 values).
    pub token_id: TokenId,
    /// Amount of tokens transferred.
    pub value: U256,
}

/// ERC-1155 TransferBatch event.
///
/// Emitted when multiple token types are transferred in a single transaction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransferBatchEvent {
    /// Address that initiated the transfer (may differ from `from`).
    pub operator: Address,
    /// Address tokens are transferred from.
    pub from: Address,
    /// Address tokens are transferred to.
    pub to: Address,
    /// Token IDs being transferred.
    pub token_ids: Vec<TokenId>,
    /// Amounts of each token transferred (parallel to token_ids).
    pub values: Vec<U256>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transfer_single_event_creation() {
        let event = TransferSingleEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_id: "12345".to_string(),
            value: U256::from(1000000),
        };

        assert_eq!(event.token_id, "12345");
        assert_eq!(event.value, U256::from(1000000));
    }

    #[test]
    fn test_transfer_single_event_serialization() {
        let event = TransferSingleEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_id: "12345".to_string(),
            value: U256::from(1000000),
        };

        let json = serde_json::to_string(&event).unwrap();
        let parsed: TransferSingleEvent = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.token_id, "12345");
        assert_eq!(parsed.value, U256::from(1000000));
    }

    #[test]
    fn test_transfer_single_event_debug() {
        let event = TransferSingleEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_id: "12345".to_string(),
            value: U256::from(1000000),
        };

        let debug = format!("{:?}", event);
        assert!(debug.contains("12345"));
        assert!(debug.contains("TransferSingleEvent"));
    }

    #[test]
    fn test_transfer_single_event_clone() {
        let event = TransferSingleEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_id: "12345".to_string(),
            value: U256::from(1000000),
        };

        let cloned = event.clone();
        assert_eq!(cloned.token_id, event.token_id);
        assert_eq!(cloned.value, event.value);
    }

    #[test]
    fn test_transfer_batch_event_creation() {
        let event = TransferBatchEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_ids: vec!["111".to_string(), "222".to_string()],
            values: vec![U256::from(100), U256::from(200)],
        };

        assert_eq!(event.token_ids.len(), 2);
        assert_eq!(event.values.len(), 2);
        assert_eq!(event.token_ids[0], "111");
        assert_eq!(event.values[1], U256::from(200));
    }

    #[test]
    fn test_transfer_batch_event_serialization() {
        let event = TransferBatchEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_ids: vec!["111".to_string(), "222".to_string()],
            values: vec![U256::from(100), U256::from(200)],
        };

        let json = serde_json::to_string(&event).unwrap();
        let parsed: TransferBatchEvent = serde_json::from_str(&json).unwrap();

        assert_eq!(parsed.token_ids.len(), 2);
        assert_eq!(parsed.values.len(), 2);
    }

    #[test]
    fn test_transfer_batch_event_debug() {
        let event = TransferBatchEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_ids: vec!["111".to_string(), "222".to_string()],
            values: vec![U256::from(100), U256::from(200)],
        };

        let debug = format!("{:?}", event);
        assert!(debug.contains("TransferBatchEvent"));
        assert!(debug.contains("111"));
    }

    #[test]
    fn test_transfer_batch_event_clone() {
        let event = TransferBatchEvent {
            operator: Address::ZERO,
            from: Address::ZERO,
            to: Address::ZERO,
            token_ids: vec!["111".to_string(), "222".to_string()],
            values: vec![U256::from(100), U256::from(200)],
        };

        let cloned = event.clone();
        assert_eq!(cloned.token_ids, event.token_ids);
        assert_eq!(cloned.values, event.values);
    }
}
