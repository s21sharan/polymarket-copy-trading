//! Log parsing and detection for ERC-1155 transfer events.

use alloy::primitives::{Log, U256};

use crate::error::ContractError;
use crate::events::{
    TransferBatchEvent, TransferSingleEvent, TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE,
};
use crate::types::Address;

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

/// Parse a TransferSingle log into a TransferSingleEvent.
///
/// # Errors
/// - `SignatureMismatch` if the log is not a TransferSingle event
/// - `InvalidLog` if the log has insufficient topics
/// - `ParseError` if the data cannot be decoded
pub fn parse_transfer_single(log: &Log) -> Result<TransferSingleEvent, ContractError> {
    let topics = log.topics();

    // Check signature
    let signature = topics
        .first()
        .ok_or_else(|| ContractError::InvalidLog("missing event signature".to_string()))?;

    if *signature != TRANSFER_SINGLE_SIGNATURE {
        return Err(ContractError::SignatureMismatch {
            expected: format!("{}", TRANSFER_SINGLE_SIGNATURE),
            got: format!("{}", signature),
        });
    }

    // TransferSingle has 4 topics: signature, operator, from, to
    if topics.len() < 4 {
        return Err(ContractError::InvalidLog(format!(
            "expected 4 topics, got {}",
            topics.len()
        )));
    }

    // Extract addresses from topics (last 20 bytes of each B256)
    let operator = Address::from_slice(&topics[1].as_slice()[12..]);
    let from = Address::from_slice(&topics[2].as_slice()[12..]);
    let to = Address::from_slice(&topics[3].as_slice()[12..]);

    // Data contains token_id (uint256) and value (uint256)
    let data = log.data.data.as_ref();
    if data.len() < 64 {
        return Err(ContractError::ParseError(format!(
            "data too short: expected 64 bytes, got {}",
            data.len()
        )));
    }

    // Parse token_id and value from data (big-endian uint256)
    let token_id = U256::from_be_slice(&data[0..32]);
    let value = U256::from_be_slice(&data[32..64]);

    Ok(TransferSingleEvent {
        operator,
        from,
        to,
        token_id: token_id.to_string(),
        value,
    })
}

/// Parse a TransferBatch log into a TransferBatchEvent.
///
/// # Errors
/// - `SignatureMismatch` if the log is not a TransferBatch event
/// - `InvalidLog` if the log has insufficient topics
/// - `ParseError` if the data cannot be decoded
pub fn parse_transfer_batch(log: &Log) -> Result<TransferBatchEvent, ContractError> {
    let topics = log.topics();

    // Check signature
    let signature = topics
        .first()
        .ok_or_else(|| ContractError::InvalidLog("missing event signature".to_string()))?;

    if *signature != TRANSFER_BATCH_SIGNATURE {
        return Err(ContractError::SignatureMismatch {
            expected: format!("{}", TRANSFER_BATCH_SIGNATURE),
            got: format!("{}", signature),
        });
    }

    // TransferBatch has 4 topics: signature, operator, from, to
    if topics.len() < 4 {
        return Err(ContractError::InvalidLog(format!(
            "expected 4 topics, got {}",
            topics.len()
        )));
    }

    // Extract addresses from topics (last 20 bytes of each B256)
    let operator = Address::from_slice(&topics[1].as_slice()[12..]);
    let from = Address::from_slice(&topics[2].as_slice()[12..]);
    let to = Address::from_slice(&topics[3].as_slice()[12..]);

    // Data is ABI-encoded with dynamic arrays:
    // - offset to ids array (uint256)
    // - offset to values array (uint256)
    // - ids array: length (uint256) + items (uint256[])
    // - values array: length (uint256) + items (uint256[])
    let data = log.data.data.as_ref();
    if data.len() < 64 {
        return Err(ContractError::ParseError(
            "data too short for batch offsets".to_string(),
        ));
    }

    // Read offsets
    let ids_offset = U256::from_be_slice(&data[0..32]).to::<usize>();
    let values_offset = U256::from_be_slice(&data[32..64]).to::<usize>();

    // Parse ids array
    let token_ids = parse_uint256_array(data, ids_offset)?;
    // Parse values array
    let values = parse_uint256_array(data, values_offset)?;

    if token_ids.len() != values.len() {
        return Err(ContractError::ParseError(format!(
            "token_ids length ({}) != values length ({})",
            token_ids.len(),
            values.len()
        )));
    }

    Ok(TransferBatchEvent {
        operator,
        from,
        to,
        token_ids: token_ids.iter().map(|id| id.to_string()).collect(),
        values,
    })
}

/// Parse any ERC-1155 transfer log (single or batch) into a list of TransferSingleEvent.
///
/// Batch events are flattened into individual TransferSingleEvent items.
///
/// # Errors
/// - `SignatureMismatch` if the log is not an ERC-1155 transfer event
/// - `InvalidLog` if the log structure is invalid
/// - `ParseError` if the data cannot be decoded
pub fn parse_transfer_event(log: &Log) -> Result<Vec<TransferSingleEvent>, ContractError> {
    if is_transfer_single(log) {
        let event = parse_transfer_single(log)?;
        Ok(vec![event])
    } else if is_transfer_batch(log) {
        let batch = parse_transfer_batch(log)?;
        // Flatten batch into individual TransferSingleEvent items
        let events = batch
            .token_ids
            .into_iter()
            .zip(batch.values)
            .map(|(token_id, value)| TransferSingleEvent {
                operator: batch.operator,
                from: batch.from,
                to: batch.to,
                token_id,
                value,
            })
            .collect();
        Ok(events)
    } else {
        // Not an ERC-1155 transfer event
        let signature = log
            .topics()
            .first()
            .map(|s| format!("{}", s))
            .unwrap_or_else(|| "none".to_string());
        Err(ContractError::SignatureMismatch {
            expected: "TransferSingle or TransferBatch".to_string(),
            got: signature,
        })
    }
}

/// Parse a dynamic uint256[] array from ABI-encoded data at the given offset.
fn parse_uint256_array(data: &[u8], offset: usize) -> Result<Vec<U256>, ContractError> {
    if offset + 32 > data.len() {
        return Err(ContractError::ParseError(
            "array offset out of bounds".to_string(),
        ));
    }

    let length = U256::from_be_slice(&data[offset..offset + 32]).to::<usize>();
    let start = offset + 32;
    let end = start + length * 32;

    if end > data.len() {
        return Err(ContractError::ParseError(format!(
            "array data out of bounds: need {} bytes, have {}",
            end,
            data.len()
        )));
    }

    let mut items = Vec::with_capacity(length);
    for i in 0..length {
        let item_start = start + i * 32;
        items.push(U256::from_be_slice(&data[item_start..item_start + 32]));
    }

    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ContractError;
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

    // ==================== Step 6.1: parse_transfer_single tests ====================

    #[test]
    fn test_parse_transfer_single_success() {
        let log = create_mock_transfer_single_log();
        let event = parse_transfer_single(&log).unwrap();

        assert_eq!(event.operator, Address::ZERO);
        assert_eq!(event.from, Address::ZERO);
        assert_eq!(event.to, Address::repeat_byte(0x01));
        assert_eq!(event.token_id, "12345");
        assert_eq!(event.value, U256::from(1000000));
    }

    #[test]
    fn test_parse_transfer_single_invalid_signature() {
        let log = create_mock_other_log();
        let result = parse_transfer_single(&log);

        assert!(result.is_err());
        match result {
            Err(ContractError::SignatureMismatch { .. }) => {}
            _ => panic!("expected SignatureMismatch error"),
        }
    }

    #[test]
    fn test_parse_transfer_single_wrong_event_type() {
        // Try to parse a batch log as single
        let log = create_mock_transfer_batch_log();
        let result = parse_transfer_single(&log);

        assert!(result.is_err());
    }

    #[test]
    fn test_parse_transfer_single_insufficient_topics() {
        // Log with correct signature but missing topics
        let log = Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(
                vec![TRANSFER_SINGLE_SIGNATURE], // Only signature, no operator/from/to
                Bytes::new(),
            )
            .unwrap(),
        };

        let result = parse_transfer_single(&log);
        assert!(result.is_err());
    }

    // ==================== Step 6.2: parse_transfer_batch tests ====================

    #[test]
    fn test_parse_transfer_batch_success() {
        let log = create_mock_transfer_batch_log();
        let event = parse_transfer_batch(&log).unwrap();

        assert_eq!(event.operator, Address::ZERO);
        assert_eq!(event.from, Address::ZERO);
        assert_eq!(event.to, Address::repeat_byte(0x01));
        assert_eq!(event.token_ids.len(), 2);
        assert_eq!(event.values.len(), 2);
        assert_eq!(event.token_ids[0], "111");
        assert_eq!(event.token_ids[1], "222");
        assert_eq!(event.values[0], U256::from(100));
        assert_eq!(event.values[1], U256::from(200));
    }

    #[test]
    fn test_parse_transfer_batch_invalid_signature() {
        let log = create_mock_other_log();
        let result = parse_transfer_batch(&log);

        assert!(result.is_err());
        match result {
            Err(ContractError::SignatureMismatch { .. }) => {}
            _ => panic!("expected SignatureMismatch error"),
        }
    }

    #[test]
    fn test_parse_transfer_batch_wrong_event_type() {
        // Try to parse a single log as batch
        let log = create_mock_transfer_single_log();
        let result = parse_transfer_batch(&log);

        assert!(result.is_err());
    }

    #[test]
    fn test_parse_transfer_batch_insufficient_topics() {
        let log = Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(
                vec![TRANSFER_BATCH_SIGNATURE], // Only signature
                Bytes::new(),
            )
            .unwrap(),
        };

        let result = parse_transfer_batch(&log);
        assert!(result.is_err());
    }

    // ==================== Step 6.3: parse_transfer_event (unified) tests ====================

    #[test]
    fn test_parse_transfer_event_single() {
        let log = create_mock_transfer_single_log();
        let events = parse_transfer_event(&log).unwrap();

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].token_id, "12345");
        assert_eq!(events[0].value, U256::from(1000000));
    }

    #[test]
    fn test_parse_transfer_event_batch() {
        let log = create_mock_transfer_batch_log();
        let events = parse_transfer_event(&log).unwrap();

        // Batch with 2 tokens should produce 2 TransferSingleEvent items
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].token_id, "111");
        assert_eq!(events[0].value, U256::from(100));
        assert_eq!(events[1].token_id, "222");
        assert_eq!(events[1].value, U256::from(200));

        // All events share same operator/from/to
        assert_eq!(events[0].operator, events[1].operator);
        assert_eq!(events[0].from, events[1].from);
        assert_eq!(events[0].to, events[1].to);
    }

    #[test]
    fn test_parse_transfer_event_non_erc1155() {
        let log = create_mock_other_log();
        let result = parse_transfer_event(&log);

        assert!(result.is_err());
    }

    #[test]
    fn test_parse_transfer_event_empty_batch() {
        // Create a batch log with 0 items
        let operator = Address::ZERO;
        let from = Address::ZERO;
        let to = Address::repeat_byte(0x01);

        let mut data = Vec::new();
        // Offset to ids array (64 bytes)
        data.extend_from_slice(&U256::from(64).to_be_bytes::<32>());
        // Offset to values array (96 bytes)
        data.extend_from_slice(&U256::from(96).to_be_bytes::<32>());
        // ids array length = 0
        data.extend_from_slice(&U256::from(0).to_be_bytes::<32>());
        // values array length = 0
        data.extend_from_slice(&U256::from(0).to_be_bytes::<32>());

        let log = Log {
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
        };

        let events = parse_transfer_event(&log).unwrap();
        assert_eq!(events.len(), 0);
    }

    // ==================== Step 7: Integration tests with real Polymarket data ====================

    /// Integration test using real data from Polymarket CTF Exchange on Polygon.
    /// Transaction: 0x2764fb679f9b28c73b7161f5ffe4f053db3f0253e0490f3faffa2cd7e5751fe4
    /// Contract: 0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E (Polymarket CTF Exchange)
    #[test]
    fn test_parse_real_polymarket_transfer_single() {
        use alloy::primitives::{address, b256};

        // Real TransferSingle event from Polymarket
        // Topics:
        //   0: 0xc3d58168c5ae7397731d063d5bbf3d657854427343f4c083240f7aacaa2d0f62 (signature)
        //   1: 0x0000000000000000000000004bfb41d5b3570defd03c39a9a4d8de6bd8b8982e (operator)
        //   2: 0x0000000000000000000000004bfb41d5b3570defd03c39a9a4d8de6bd8b8982e (from)
        //   3: 0x00000000000000000000000035c0732e069faea97c11aa9cab045562eaab81d6 (to)
        // Data:
        //   token_id: 0x81b65522e51db9c5374fde5b4137edddbc98cf2aca4c64a09a05583233e6598f
        //   value: 0x0000000000000000000000000000000000000000000000000000000043f30500

        let ctf_exchange = address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");
        let recipient = address!("35C0732e069fAEA97c11aA9cAb045562Eaab81d6");

        // token_id as B256 (this is the actual on-chain token ID)
        let token_id_b256 =
            b256!("81b65522e51db9c5374fde5b4137edddbc98cf2aca4c64a09a05583233e6598f");

        // Construct the log data: token_id (32 bytes) + value (32 bytes)
        let mut data = Vec::new();
        data.extend_from_slice(token_id_b256.as_slice());
        // value: 1140000000 (0x43f30500)
        data.extend_from_slice(&U256::from(1140000000u64).to_be_bytes::<32>());

        let log = Log {
            address: ctf_exchange,
            data: alloy::primitives::LogData::new(
                vec![
                    TRANSFER_SINGLE_SIGNATURE,
                    B256::left_padding_from(ctf_exchange.as_slice()),
                    B256::left_padding_from(ctf_exchange.as_slice()),
                    B256::left_padding_from(recipient.as_slice()),
                ],
                Bytes::from(data),
            )
            .unwrap(),
        };

        // Parse the event
        let event = parse_transfer_single(&log).unwrap();

        // Verify parsed values match expected
        assert_eq!(event.operator, ctf_exchange);
        assert_eq!(event.from, ctf_exchange);
        assert_eq!(event.to, recipient);
        // Token ID as decimal string (this is a very large uint256)
        assert_eq!(
            event.token_id,
            "58670511222237437150810312030727137317904629401680594753026701991201571494287"
        );
        assert_eq!(event.value, U256::from(1140000000u64));

        // Also test via unified parse_transfer_event
        let events = parse_transfer_event(&log).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].token_id, event.token_id);
    }

    /// Integration test using real TransferBatch data from Polymarket.
    /// Transaction: 0xe8fc0ab3696f3f9503100028f9661d6f8ca3c55417cb6f1fb55ec16ad89461dc
    /// Contract: 0x4D97DCd97eC945f40cF65F87097ACe5EA0476045 (Polymarket Conditional Tokens)
    #[test]
    fn test_parse_real_polymarket_transfer_batch() {
        use alloy::primitives::{address, b256};

        // Real TransferBatch event - minting 2 conditional tokens
        // Topics:
        //   0: 0x4a39dc06d4c0dbc64b70af90fd698a233a518aa5d07e595d983b8c0526c8f7fb (signature)
        //   1: 0x0000000000000000000000004bfb41d5b3570defd03c39a9a4d8de6bd8b8982e (operator)
        //   2: 0x0000000000000000000000000000000000000000000000000000000000000000 (from = null/mint)
        //   3: 0x0000000000000000000000004bfb41d5b3570defd03c39a9a4d8de6bd8b8982e (to)

        let conditional_tokens = address!("4D97DCd97eC945f40cF65F87097ACe5EA0476045");
        let ctf_exchange = address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");

        // Token IDs from the real transaction
        let token_id_1 =
            b256!("ed96cbab20d2047757c396c41424c968792d3604aa7c03f2d8baf3f6e08e5400");
        let token_id_2 =
            b256!("babcb4ac0910fe7d97d91044baf81da86b53f5b240ba87e3ff99bdc96a60a618");

        // Construct ABI-encoded data for batch transfer:
        // offset to ids array (64) + offset to values array (160) +
        // ids array (length=2 + 2 items) + values array (length=2 + 2 items)
        let mut data = Vec::new();
        // Offset to ids array: 64 bytes
        data.extend_from_slice(&U256::from(64).to_be_bytes::<32>());
        // Offset to values array: 160 bytes
        data.extend_from_slice(&U256::from(160).to_be_bytes::<32>());
        // ids array length: 2
        data.extend_from_slice(&U256::from(2).to_be_bytes::<32>());
        // ids[0]
        data.extend_from_slice(token_id_1.as_slice());
        // ids[1]
        data.extend_from_slice(token_id_2.as_slice());
        // values array length: 2
        data.extend_from_slice(&U256::from(2).to_be_bytes::<32>());
        // values[0]: 1000000000 (1 USDC worth)
        data.extend_from_slice(&U256::from(1000000000u64).to_be_bytes::<32>());
        // values[1]: 1000000000 (1 USDC worth)
        data.extend_from_slice(&U256::from(1000000000u64).to_be_bytes::<32>());

        let log = Log {
            address: conditional_tokens,
            data: alloy::primitives::LogData::new(
                vec![
                    TRANSFER_BATCH_SIGNATURE,
                    B256::left_padding_from(ctf_exchange.as_slice()),
                    B256::ZERO, // from = null address (mint)
                    B256::left_padding_from(ctf_exchange.as_slice()),
                ],
                Bytes::from(data),
            )
            .unwrap(),
        };

        // Parse the batch event
        let batch_event = parse_transfer_batch(&log).unwrap();

        // Verify parsed values
        assert_eq!(batch_event.operator, ctf_exchange);
        assert_eq!(batch_event.from, Address::ZERO); // Mint from null
        assert_eq!(batch_event.to, ctf_exchange);
        assert_eq!(batch_event.token_ids.len(), 2);
        assert_eq!(batch_event.values.len(), 2);
        assert_eq!(batch_event.values[0], U256::from(1000000000u64));
        assert_eq!(batch_event.values[1], U256::from(1000000000u64));

        // Test via unified parse_transfer_event (should flatten to 2 events)
        let events = parse_transfer_event(&log).unwrap();
        assert_eq!(events.len(), 2);

        // First flattened event
        assert_eq!(events[0].operator, ctf_exchange);
        assert_eq!(events[0].from, Address::ZERO);
        assert_eq!(events[0].to, ctf_exchange);
        assert_eq!(events[0].value, U256::from(1000000000u64));

        // Second flattened event
        assert_eq!(events[1].operator, ctf_exchange);
        assert_eq!(events[1].from, Address::ZERO);
        assert_eq!(events[1].to, ctf_exchange);
        assert_eq!(events[1].value, U256::from(1000000000u64));

        // Token IDs should be the decimal representations
        let expected_token_id_1 = U256::from_be_slice(token_id_1.as_slice()).to_string();
        let expected_token_id_2 = U256::from_be_slice(token_id_2.as_slice()).to_string();
        assert_eq!(events[0].token_id, expected_token_id_1);
        assert_eq!(events[1].token_id, expected_token_id_2);
    }
}
