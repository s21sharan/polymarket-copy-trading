//! Conversion utilities for integrating with the contracts crate.
//!
//! Provides conversions from ERC-1155 transfer events to portfolio types.

use alloy::primitives::{Address, U256};
use contracts::{TransferBatchEvent, TransferSingleEvent};
use rust_decimal::Decimal;

use crate::types::{Outcome, Position, PositionDelta};

/// Convert a U256 value to a Decimal.
///
/// Note: This conversion may lose precision for very large values.
/// For ERC-1155 token amounts in Polymarket, this should be safe.
pub fn u256_to_decimal(value: U256) -> Decimal {
    // U256 to string, then parse as Decimal
    let value_str = value.to_string();
    // If parsing fails (shouldn't happen), fall back to zero
    value_str.parse::<Decimal>().unwrap_or(Decimal::ZERO)
}

/// Calculate position delta from a TransferSingleEvent for a specific wallet.
///
/// Returns None if the wallet is neither sender nor receiver.
/// Returns a positive delta for receives, negative for sends.
pub fn delta_from_transfer_single(
    event: &TransferSingleEvent,
    wallet: Address,
) -> Option<PositionDelta> {
    let amount = u256_to_decimal(event.value);

    let delta = if wallet == event.to && wallet != event.from {
        // Wallet is receiving tokens
        amount
    } else if wallet == event.from && wallet != event.to {
        // Wallet is sending tokens
        -amount
    } else if wallet == event.to && wallet == event.from {
        // Self-transfer, no net change
        return None;
    } else {
        // Wallet not involved
        return None;
    };

    if delta.is_zero() {
        return None;
    }

    Some(PositionDelta {
        token_id: event.token_id.clone(),
        // TODO: Look up market_id from token_id in market_tokens table
        market_id: String::new(),
        // TODO: Determine outcome from token_id
        outcome: Outcome::Other,
        amount_delta: delta,
    })
}

/// Calculate position deltas from a TransferBatchEvent for a specific wallet.
///
/// Returns an empty vector if the wallet is neither sender nor receiver.
/// Returns positive deltas for receives, negative for sends.
pub fn deltas_from_transfer_batch(
    event: &TransferBatchEvent,
    wallet: Address,
) -> Vec<PositionDelta> {
    let is_receiver = wallet == event.to && wallet != event.from;
    let is_sender = wallet == event.from && wallet != event.to;

    if !is_receiver && !is_sender {
        return Vec::new();
    }

    let sign = if is_receiver {
        Decimal::ONE
    } else {
        -Decimal::ONE
    };

    event
        .token_ids
        .iter()
        .zip(event.values.iter())
        .filter_map(|(token_id, value)| {
            let amount = u256_to_decimal(*value);
            let delta = sign * amount;

            if delta.is_zero() {
                return None;
            }

            Some(PositionDelta {
                token_id: token_id.clone(),
                market_id: String::new(),
                outcome: Outcome::Other,
                amount_delta: delta,
            })
        })
        .collect()
}

/// Create a Position from a TransferSingleEvent for a wallet.
///
/// This creates an initial position - for ongoing tracking, use `delta_from_transfer_single`
/// and apply deltas to existing positions.
pub fn position_from_transfer_single(
    event: &TransferSingleEvent,
    wallet: Address,
) -> Option<Position> {
    let delta = delta_from_transfer_single(event, wallet)?;

    // Only create position if it's a receive (positive balance)
    if !delta.is_buy() {
        return None;
    }

    Some(Position::new(wallet, delta.token_id, delta.amount_delta))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn make_single_event(from: Address, to: Address, value: u64) -> TransferSingleEvent {
        TransferSingleEvent {
            operator: Address::ZERO,
            from,
            to,
            token_id: "token_123".to_string(),
            value: U256::from(value),
        }
    }

    fn make_batch_event(
        from: Address,
        to: Address,
        values: Vec<u64>,
    ) -> TransferBatchEvent {
        let token_ids: Vec<String> = values
            .iter()
            .enumerate()
            .map(|(i, _)| format!("token_{}", i))
            .collect();
        let u256_values: Vec<U256> = values.iter().map(|v| U256::from(*v)).collect();

        TransferBatchEvent {
            operator: Address::ZERO,
            from,
            to,
            token_ids,
            values: u256_values,
        }
    }

    // ==================== U256 Conversion Tests ====================

    #[test]
    fn test_u256_to_decimal_zero() {
        let result = u256_to_decimal(U256::ZERO);
        assert_eq!(result, Decimal::ZERO);
    }

    #[test]
    fn test_u256_to_decimal_small() {
        let result = u256_to_decimal(U256::from(1000));
        assert_eq!(result, Decimal::from(1000));
    }

    #[test]
    fn test_u256_to_decimal_large() {
        // Test with a large but reasonable value (1 trillion)
        let result = u256_to_decimal(U256::from(1_000_000_000_000u64));
        assert_eq!(result, Decimal::from(1_000_000_000_000i64));
    }

    // ==================== TransferSingle Delta Tests ====================

    #[test]
    fn test_delta_from_transfer_single_receive() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_single_event(sender, receiver, 100);
        let delta = delta_from_transfer_single(&event, receiver);

        assert!(delta.is_some());
        let delta = delta.unwrap();
        assert!(delta.is_buy());
        assert_eq!(delta.amount_delta, Decimal::from(100));
        assert_eq!(delta.token_id, "token_123");
    }

    #[test]
    fn test_delta_from_transfer_single_send() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_single_event(sender, receiver, 100);
        let delta = delta_from_transfer_single(&event, sender);

        assert!(delta.is_some());
        let delta = delta.unwrap();
        assert!(delta.is_sell());
        assert_eq!(delta.amount_delta, Decimal::from(-100));
    }

    #[test]
    fn test_delta_from_transfer_single_not_involved() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();
        let other = Address::from_str("0x3333333333333333333333333333333333333333").unwrap();

        let event = make_single_event(sender, receiver, 100);
        let delta = delta_from_transfer_single(&event, other);

        assert!(delta.is_none());
    }

    #[test]
    fn test_delta_from_transfer_single_self_transfer() {
        let wallet = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();

        let event = make_single_event(wallet, wallet, 100);
        let delta = delta_from_transfer_single(&event, wallet);

        // Self-transfers should return None (no net change)
        assert!(delta.is_none());
    }

    #[test]
    fn test_delta_from_transfer_single_zero_value() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_single_event(sender, receiver, 0);
        let delta = delta_from_transfer_single(&event, receiver);

        // Zero value transfers should return None
        assert!(delta.is_none());
    }

    // ==================== TransferBatch Delta Tests ====================

    #[test]
    fn test_deltas_from_transfer_batch_receive() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_batch_event(sender, receiver, vec![100, 200, 300]);
        let deltas = deltas_from_transfer_batch(&event, receiver);

        assert_eq!(deltas.len(), 3);
        assert!(deltas.iter().all(|d| d.is_buy()));
        assert_eq!(deltas[0].amount_delta, Decimal::from(100));
        assert_eq!(deltas[1].amount_delta, Decimal::from(200));
        assert_eq!(deltas[2].amount_delta, Decimal::from(300));
    }

    #[test]
    fn test_deltas_from_transfer_batch_send() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_batch_event(sender, receiver, vec![100, 200]);
        let deltas = deltas_from_transfer_batch(&event, sender);

        assert_eq!(deltas.len(), 2);
        assert!(deltas.iter().all(|d| d.is_sell()));
        assert_eq!(deltas[0].amount_delta, Decimal::from(-100));
        assert_eq!(deltas[1].amount_delta, Decimal::from(-200));
    }

    #[test]
    fn test_deltas_from_transfer_batch_not_involved() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();
        let other = Address::from_str("0x3333333333333333333333333333333333333333").unwrap();

        let event = make_batch_event(sender, receiver, vec![100, 200]);
        let deltas = deltas_from_transfer_batch(&event, other);

        assert!(deltas.is_empty());
    }

    #[test]
    fn test_deltas_from_transfer_batch_with_zero_values() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_batch_event(sender, receiver, vec![100, 0, 200]);
        let deltas = deltas_from_transfer_batch(&event, receiver);

        // Zero values should be filtered out
        assert_eq!(deltas.len(), 2);
        assert_eq!(deltas[0].amount_delta, Decimal::from(100));
        assert_eq!(deltas[1].amount_delta, Decimal::from(200));
    }

    // ==================== Position Creation Tests ====================

    #[test]
    fn test_position_from_transfer_single_receive() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_single_event(sender, receiver, 100);
        let position = position_from_transfer_single(&event, receiver);

        assert!(position.is_some());
        let pos = position.unwrap();
        assert_eq!(pos.owner_wallet, receiver);
        assert_eq!(pos.balance, Decimal::from(100));
        assert_eq!(pos.token_id, "token_123");
    }

    #[test]
    fn test_position_from_transfer_single_send_returns_none() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();

        let event = make_single_event(sender, receiver, 100);
        let position = position_from_transfer_single(&event, sender);

        // Sending doesn't create a position (negative balance)
        assert!(position.is_none());
    }

    #[test]
    fn test_position_from_transfer_single_not_involved() {
        let sender = Address::from_str("0x1111111111111111111111111111111111111111").unwrap();
        let receiver = Address::from_str("0x2222222222222222222222222222222222222222").unwrap();
        let other = Address::from_str("0x3333333333333333333333333333333333333333").unwrap();

        let event = make_single_event(sender, receiver, 100);
        let position = position_from_transfer_single(&event, other);

        assert!(position.is_none());
    }
}
