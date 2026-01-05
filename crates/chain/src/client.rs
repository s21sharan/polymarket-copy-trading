//! RPC client trait and mock implementation for testing.

use async_trait::async_trait;
use futures::Stream;
use std::pin::Pin;

use alloy::rpc::types::Log;

use crate::error::ChainError;
use crate::types::LogFilter;

/// Stream of logs for subscriptions.
pub type LogStream = Pin<Box<dyn Stream<Item = Result<Log, ChainError>> + Send>>;

/// RPC client trait for Polygon interactions.
#[async_trait]
pub trait RpcClient: Send + Sync {
    /// Get the current block number.
    async fn get_block_number(&self) -> Result<u64, ChainError>;

    /// Fetch logs matching the filter.
    async fn get_logs(&self, filter: &LogFilter) -> Result<Vec<Log>, ChainError>;

    /// Subscribe to logs matching the filter (WebSocket).
    async fn subscribe_logs(&self, filter: &LogFilter) -> Result<LogStream, ChainError>;
}

/// Mock RPC client for testing.
pub struct MockRpcClient {
    block_number: u64,
    logs: Vec<Log>,
}

impl MockRpcClient {
    /// Create a new mock client with the given block number.
    pub fn new(block_number: u64) -> Self {
        Self {
            block_number,
            logs: vec![],
        }
    }

    /// Add logs to be returned by `get_logs`.
    pub fn with_logs(mut self, logs: Vec<Log>) -> Self {
        self.logs = logs;
        self
    }
}

#[async_trait]
impl RpcClient for MockRpcClient {
    async fn get_block_number(&self) -> Result<u64, ChainError> {
        Ok(self.block_number)
    }

    async fn get_logs(&self, _filter: &LogFilter) -> Result<Vec<Log>, ChainError> {
        Ok(self.logs.clone())
    }

    async fn subscribe_logs(&self, _filter: &LogFilter) -> Result<LogStream, ChainError> {
        Err(ChainError::Subscription(
            "mock does not support subscriptions".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::{Address, Bytes, B256};

    fn create_mock_log() -> Log {
        Log {
            inner: alloy::primitives::Log::new(
                Address::ZERO,
                vec![B256::ZERO],
                Bytes::new(),
            )
            .expect("failed to create log"),
            block_hash: None,
            block_number: None,
            block_timestamp: None,
            transaction_hash: None,
            transaction_index: None,
            log_index: None,
            removed: false,
        }
    }

    #[tokio::test]
    async fn test_mock_client_get_block_number() {
        let client = MockRpcClient::new(12345678);
        let block = client.get_block_number().await.unwrap();
        assert_eq!(block, 12345678);
    }

    #[tokio::test]
    async fn test_mock_client_get_block_number_zero() {
        let client = MockRpcClient::new(0);
        let block = client.get_block_number().await.unwrap();
        assert_eq!(block, 0);
    }

    #[tokio::test]
    async fn test_mock_client_get_logs_empty() {
        let client = MockRpcClient::new(1000);
        let filter = LogFilter::new().from_block(100).to_block(200);
        let logs = client.get_logs(&filter).await.unwrap();
        assert!(logs.is_empty());
    }

    #[tokio::test]
    async fn test_mock_client_get_logs_with_data() {
        let mock_log = create_mock_log();
        let client = MockRpcClient::new(1000).with_logs(vec![mock_log]);

        let filter = LogFilter::new();
        let logs = client.get_logs(&filter).await.unwrap();

        assert_eq!(logs.len(), 1);
    }

    #[tokio::test]
    async fn test_mock_client_get_logs_multiple() {
        let logs = vec![create_mock_log(), create_mock_log(), create_mock_log()];
        let client = MockRpcClient::new(1000).with_logs(logs);

        let filter = LogFilter::new();
        let result = client.get_logs(&filter).await.unwrap();

        assert_eq!(result.len(), 3);
    }

    #[tokio::test]
    async fn test_mock_client_subscribe_fails() {
        let client = MockRpcClient::new(1000);
        let filter = LogFilter::new();

        let result = client.subscribe_logs(&filter).await;
        assert!(result.is_err());

        match result {
            Err(ChainError::Subscription(msg)) => {
                assert!(msg.contains("mock"));
            }
            _ => panic!("Expected Subscription error"),
        }
    }

    #[tokio::test]
    async fn test_mock_client_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MockRpcClient>();
    }

    #[test]
    fn test_mock_client_builder_pattern() {
        let log = create_mock_log();
        let client = MockRpcClient::new(5000).with_logs(vec![log]);

        assert_eq!(client.block_number, 5000);
        assert_eq!(client.logs.len(), 1);
    }
}
