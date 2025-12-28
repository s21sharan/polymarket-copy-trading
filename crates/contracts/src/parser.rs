//! Log parsing and detection for ERC-1155 transfer events.

use alloy::primitives::Log;

use crate::events::{TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE};

/// Check if a log is a TransferSingle event.
///
/// Returns true if the first topic matches the TransferSingle event signature.
pub fn is_transfer_single(log: &Log) -> bool {
    log.topics()
        .first()
        .is_some_and(|topic| *topic == TRANSFER_SINGLE_SIGNATURE)
}

/// Check if a log is a TransferBatch event.
///
/// Returns true if the first topic matches the TransferBatch event signature.
pub fn is_transfer_batch(log: &Log) -> bool {
    log.topics()
        .first()
        .is_some_and(|topic| *topic == TRANSFER_BATCH_SIGNATURE)
}

/// Check if a log is any ERC-1155 transfer event (single or batch).
pub fn is_erc1155_transfer(log: &Log) -> bool {
    is_transfer_single(log) || is_transfer_batch(log)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::{Address, Bytes, B256, U256};

    // Helper to create a mock TransferSingle log
    fn create_mock_transfer_single_log() -> Log {
        let operator = Address::ZERO;
        let from = Address::ZERO;
        let to = Address::repeat_byte(0x01);

        Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(
                vec![
                    TRANSFER_SINGLE_SIGNATURE,
                    B256::left_padding_from(operator.as_slice()),
                    B256::left_padding_from(from.as_slice()),
                    B256::left_padding_from(to.as_slice()),
                ],
                // token_id (uint256) + value (uint256)
                Bytes::from(
                    [
                        U256::from(12345).to_be_bytes::<32>(),
                        U256::from(1000000).to_be_bytes::<32>(),
                    ]
                    .concat(),
                ),
            )
            .unwrap(),
        }
    }

    // Helper to create a mock TransferBatch log
    fn create_mock_transfer_batch_log() -> Log {
        let operator = Address::ZERO;
        let from = Address::ZERO;
        let to = Address::repeat_byte(0x01);

        // For batch: data contains offset to ids array, offset to values array, then the arrays
        // Simplified: just encode two token ids and two values
        let mut data = Vec::new();
        // Offset to ids array (64 bytes from start)
        data.extend_from_slice(&U256::from(64).to_be_bytes::<32>());
        // Offset to values array (160 bytes from start: 64 + 32 + 2*32 = 160)
        data.extend_from_slice(&U256::from(160).to_be_bytes::<32>());
        // ids array length
        data.extend_from_slice(&U256::from(2).to_be_bytes::<32>());
        // ids[0]
        data.extend_from_slice(&U256::from(111).to_be_bytes::<32>());
        // ids[1]
        data.extend_from_slice(&U256::from(222).to_be_bytes::<32>());
        // values array length
        data.extend_from_slice(&U256::from(2).to_be_bytes::<32>());
        // values[0]
        data.extend_from_slice(&U256::from(100).to_be_bytes::<32>());
        // values[1]
        data.extend_from_slice(&U256::from(200).to_be_bytes::<32>());

        Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(
                vec![
                    TRANSFER_BATCH_SIGNATURE,
                    B256::left_padding_from(operator.as_slice()),
                    B256::left_padding_from(from.as_slice()),
                    B256::left_padding_from(to.as_slice()),
                ],
                Bytes::from(data),
            )
            .unwrap(),
        }
    }

    // Helper to create a non-ERC1155 log
    fn create_mock_other_log() -> Log {
        Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(
                vec![B256::repeat_byte(0xff)], // Random topic
                Bytes::new(),
            )
            .unwrap(),
        }
    }

    #[test]
    fn test_is_transfer_single_valid() {
        let log = create_mock_transfer_single_log();
        assert!(is_transfer_single(&log));
        assert!(!is_transfer_batch(&log));
    }

    #[test]
    fn test_is_transfer_batch_valid() {
        let log = create_mock_transfer_batch_log();
        assert!(is_transfer_batch(&log));
        assert!(!is_transfer_single(&log));
    }

    #[test]
    fn test_is_erc1155_transfer_single() {
        let log = create_mock_transfer_single_log();
        assert!(is_erc1155_transfer(&log));
    }

    #[test]
    fn test_is_erc1155_transfer_batch() {
        let log = create_mock_transfer_batch_log();
        assert!(is_erc1155_transfer(&log));
    }

    #[test]
    fn test_is_erc1155_transfer_other() {
        let log = create_mock_other_log();
        assert!(!is_erc1155_transfer(&log));
        assert!(!is_transfer_single(&log));
        assert!(!is_transfer_batch(&log));
    }

    #[test]
    fn test_empty_topics_log() {
        let log = Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(vec![], Bytes::new()).unwrap(),
        };
        assert!(!is_transfer_single(&log));
        assert!(!is_transfer_batch(&log));
        assert!(!is_erc1155_transfer(&log));
    }
}
