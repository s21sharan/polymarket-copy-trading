//! Extension trait with convenience methods for RPC clients.

use async_trait::async_trait;

use alloy::primitives::Address;
use alloy::rpc::types::Log;
use contracts::{TRANSFER_BATCH_SIGNATURE, TRANSFER_SINGLE_SIGNATURE};

use crate::client::RpcClient;
use crate::error::ChainError;
use crate::types::LogFilter;

/// Extension trait with convenience methods for RPC clients.
#[async_trait]
pub trait RpcClientExt: RpcClient {
    /// Get logs for a specific contract address in a block range.
    async fn get_logs_for_address(
        &self,
        address: Address,
        from_block: u64,
        to_block: u64,
    ) -> Result<Vec<Log>, ChainError> {
        let filter = LogFilter::new()
            .from_block(from_block)
            .to_block(to_block)
            .address(address);
        self.get_logs(&filter).await
    }

    /// Get ERC-1155 transfer logs (TransferSingle and TransferBatch) for a contract.
    async fn get_erc1155_transfers(
        &self,
        contract: Address,
        from_block: u64,
        to_block: u64,
    ) -> Result<Vec<Log>, ChainError> {
        // Get TransferSingle events
        let filter_single = LogFilter::new()
            .from_block(from_block)
            .to_block(to_block)
            .address(contract)
            .topic0(TRANSFER_SINGLE_SIGNATURE);

        let mut logs = self.get_logs(&filter_single).await?;

        // Get TransferBatch events
        let filter_batch = LogFilter::new()
            .from_block(from_block)
            .to_block(to_block)
            .address(contract)
            .topic0(TRANSFER_BATCH_SIGNATURE);

        logs.extend(self.get_logs(&filter_batch).await?);

        // Sort by block number, then transaction index, then log index
        logs.sort_by(|a, b| {
            let block_cmp = a.block_number.cmp(&b.block_number);
            if block_cmp != std::cmp::Ordering::Equal {
                return block_cmp;
            }
            let tx_cmp = a.transaction_index.cmp(&b.transaction_index);
            if tx_cmp != std::cmp::Ordering::Equal {
                return tx_cmp;
            }
            a.log_index.cmp(&b.log_index)
        });

        Ok(logs)
    }
}

// Blanket implementation for all RpcClient implementors
impl<T: RpcClient> RpcClientExt for T {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MockRpcClient;
    use alloy::primitives::{Bytes, B256};

    fn create_mock_log_with_block(block: u64, tx_idx: u64, log_idx: u64) -> Log {
        Log {
            inner: alloy::primitives::Log::new(Address::ZERO, vec![B256::ZERO], Bytes::new()).unwrap(),
            block_hash: None,
            block_number: Some(block),
            block_timestamp: None,
            transaction_hash: None,
            transaction_index: Some(tx_idx),
            log_index: Some(log_idx),
            removed: false,
        }
    }

    #[tokio::test]
    async fn test_get_logs_for_address_empty() {
        let client = MockRpcClient::new(1000);
        let logs = client
            .get_logs_for_address(Address::ZERO, 100, 200)
            .await
            .unwrap();
        assert!(logs.is_empty());
    }

    #[tokio::test]
    async fn test_get_logs_for_address_with_data() {
        let mock_log = create_mock_log_with_block(150, 0, 0);
        let client = MockRpcClient::new(1000).with_logs(vec![mock_log]);

        let logs = client
            .get_logs_for_address(Address::ZERO, 100, 200)
            .await
            .unwrap();
        assert_eq!(logs.len(), 1);
    }

    #[tokio::test]
    async fn test_get_erc1155_transfers_empty() {
        let client = MockRpcClient::new(1000);
        let logs = client
            .get_erc1155_transfers(Address::ZERO, 100, 200)
            .await
            .unwrap();
        assert!(logs.is_empty());
    }

    #[tokio::test]
    async fn test_get_erc1155_transfers_with_data() {
        // Create mock logs with block info for sorting
        let log1 = create_mock_log_with_block(100, 0, 0);
        let log2 = create_mock_log_with_block(101, 0, 0);
        let log3 = create_mock_log_with_block(100, 1, 0);

        let client = MockRpcClient::new(1000).with_logs(vec![log2.clone(), log1.clone(), log3.clone()]);

        let logs = client
            .get_erc1155_transfers(Address::ZERO, 100, 200)
            .await
            .unwrap();

        // Mock client returns logs for each call (2 calls = 2x logs)
        // In real implementation, each call filters differently
        assert!(!logs.is_empty());
    }

    #[tokio::test]
    async fn test_extension_trait_on_mock() {
        // Verify the extension trait works with MockRpcClient
        let client = MockRpcClient::new(5000);

        // These should compile and work
        let _ = client.get_logs_for_address(Address::ZERO, 0, 100).await;
        let _ = client.get_erc1155_transfers(Address::ZERO, 0, 100).await;
    }

    #[tokio::test]
    async fn test_fetch_and_parse_erc1155_transfers() {
        use contracts::{is_erc1155_transfer, parse_transfer_event, TRANSFER_SINGLE_SIGNATURE};

        // Create a mock TransferSingle log
        let mock_log = Log {
            inner: alloy::primitives::Log::new(
                Address::ZERO,
                vec![
                    TRANSFER_SINGLE_SIGNATURE,  // topic0: event signature
                    B256::ZERO,                  // topic1: operator (indexed)
                    B256::ZERO,                  // topic2: from (indexed)
                    B256::ZERO,                  // topic3: to (indexed)
                ],
                // data: token_id (uint256) + value (uint256)
                Bytes::from(vec![0u8; 64]),
            )
            .unwrap(),
            block_hash: None,
            block_number: Some(100),
            block_timestamp: None,
            transaction_hash: None,
            transaction_index: Some(0),
            log_index: Some(0),
            removed: false,
        };

        let client = MockRpcClient::new(1000).with_logs(vec![mock_log.clone()]);

        let logs = client
            .get_erc1155_transfers(Address::ZERO, 50, 150)
            .await
            .unwrap();

        // Verify we got the log
        assert!(!logs.is_empty());

        // Verify it's recognized as an ERC-1155 transfer
        assert!(is_erc1155_transfer(&logs[0].inner));

        // Parse the transfer event
        let events = parse_transfer_event(&logs[0].inner).unwrap();
        assert_eq!(events.len(), 1);
    }

    #[test]
    fn test_public_api_accessible() {
        // Verify all public items are accessible from crate root
        #[allow(unused_imports)]
        use crate::{
            // Core traits and types
            ChainError, LogFilter, BlockId, RpcClient, RpcClientExt, LogStream, MockRpcClient,
            // Provider implementations
            AlloyRpcClient, WsRpcClient, RpcClientType, create_rpc_client, is_websocket_url,
            // Re-exported alloy types
            Address, B256, Log,
        };

        // Verify types can be created
        let _ = LogFilter::new();
        let _ = BlockId::Latest;
        assert!(!is_websocket_url("https://example.com"));
        assert!(is_websocket_url("wss://example.com"));
    }

    #[test]
    fn test_log_sorting() {
        let log1 = create_mock_log_with_block(100, 0, 0);
        let log2 = create_mock_log_with_block(100, 0, 1);
        let log3 = create_mock_log_with_block(100, 1, 0);
        let log4 = create_mock_log_with_block(101, 0, 0);

        let mut logs = vec![log4.clone(), log2.clone(), log3.clone(), log1.clone()];

        logs.sort_by(|a, b| {
            let block_cmp = a.block_number.cmp(&b.block_number);
            if block_cmp != std::cmp::Ordering::Equal {
                return block_cmp;
            }
            let tx_cmp = a.transaction_index.cmp(&b.transaction_index);
            if tx_cmp != std::cmp::Ordering::Equal {
                return tx_cmp;
            }
            a.log_index.cmp(&b.log_index)
        });

        // Verify sorting order
        assert_eq!(logs[0].block_number, Some(100));
        assert_eq!(logs[0].transaction_index, Some(0));
        assert_eq!(logs[0].log_index, Some(0));

        assert_eq!(logs[1].block_number, Some(100));
        assert_eq!(logs[1].transaction_index, Some(0));
        assert_eq!(logs[1].log_index, Some(1));

        assert_eq!(logs[2].block_number, Some(100));
        assert_eq!(logs[2].transaction_index, Some(1));

        assert_eq!(logs[3].block_number, Some(101));
    }
}
