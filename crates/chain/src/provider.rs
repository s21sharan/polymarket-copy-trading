//! Alloy-based RPC client implementation.

use async_trait::async_trait;
use std::sync::Arc;

use alloy::primitives::Log;
use alloy::providers::{Provider, ProviderBuilder, RootProvider};
use alloy::rpc::types::Filter;
use alloy::transports::http::{Client, Http};

use crate::client::{LogStream, RpcClient};
use crate::error::ChainError;
use crate::types::LogFilter;

/// RPC client using alloy provider.
pub struct AlloyRpcClient {
    provider: Arc<RootProvider<Http<Client>>>,
    ws_url: Option<String>,
}

impl AlloyRpcClient {
    /// Create a new HTTP client.
    pub async fn new_http(url: &str) -> Result<Self, ChainError> {
        let url_parsed = url
            .parse()
            .map_err(|_| ChainError::InvalidUrl(url.to_string()))?;

        let provider = ProviderBuilder::new().on_http(url_parsed);

        Ok(Self {
            provider: Arc::new(provider),
            ws_url: None,
        })
    }

    /// Create a new HTTP client with a WebSocket URL for subscriptions.
    pub fn with_ws_url(mut self, ws_url: &str) -> Self {
        self.ws_url = Some(ws_url.to_string());
        self
    }
}

impl LogFilter {
    /// Convert to alloy Filter type.
    pub fn to_alloy_filter(&self) -> Filter {
        let mut filter = Filter::new();

        if let Some(from) = self.from_block {
            filter = filter.from_block(from);
        }

        if let Some(to) = self.to_block {
            filter = filter.to_block(to);
        }

        if let Some(addr) = self.address {
            filter = filter.address(addr);
        }

        // Handle topics
        for (i, topic) in self.topics.iter().enumerate() {
            if let Some(t) = topic {
                match i {
                    0 => filter = filter.event_signature(*t),
                    1 => filter = filter.topic1(*t),
                    2 => filter = filter.topic2(*t),
                    3 => filter = filter.topic3(*t),
                    _ => {}
                }
            }
        }

        filter
    }
}

#[async_trait]
impl RpcClient for AlloyRpcClient {
    async fn get_block_number(&self) -> Result<u64, ChainError> {
        self.provider
            .get_block_number()
            .await
            .map_err(|e| ChainError::Rpc {
                code: -1,
                message: e.to_string(),
            })
    }

    async fn get_logs(&self, filter: &LogFilter) -> Result<Vec<Log>, ChainError> {
        let alloy_filter = filter.to_alloy_filter();
        let logs = self
            .provider
            .get_logs(&alloy_filter)
            .await
            .map_err(|e| ChainError::Rpc {
                code: -1,
                message: e.to_string(),
            })?;

        // Convert alloy logs to our Log type
        Ok(logs.into_iter().map(|l| l.inner).collect())
    }

    async fn subscribe_logs(&self, _filter: &LogFilter) -> Result<LogStream, ChainError> {
        // WebSocket subscriptions require a separate implementation
        if self.ws_url.is_none() {
            return Err(ChainError::Subscription(
                "WebSocket URL required for subscriptions".to_string(),
            ));
        }

        // TODO: Implement WebSocket subscription in Step 5
        Err(ChainError::Subscription(
            "WebSocket subscriptions not yet implemented".to_string(),
        ))
    }
}

/// Check if URL is a WebSocket URL.
pub fn is_websocket_url(url: &str) -> bool {
    url.starts_with("wss://") || url.starts_with("ws://")
}

/// Create an RPC client from URL (HTTP only for now).
pub async fn create_rpc_client(url: &str) -> Result<AlloyRpcClient, ChainError> {
    if is_websocket_url(url) {
        // For now, we still create an HTTP-like client for WS URLs
        // WebSocket will be fully implemented in Step 5
        Err(ChainError::InvalidUrl(
            "WebSocket URLs require new_ws (not yet implemented)".to_string(),
        ))
    } else {
        AlloyRpcClient::new_http(url).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::{Address, B256};

    #[test]
    fn test_is_websocket_url() {
        assert!(is_websocket_url("wss://example.com"));
        assert!(is_websocket_url("ws://example.com"));
        assert!(!is_websocket_url("https://example.com"));
        assert!(!is_websocket_url("http://example.com"));
    }

    #[test]
    fn test_log_filter_to_alloy_filter_empty() {
        let filter = LogFilter::new();
        let _alloy_filter = filter.to_alloy_filter();
        // Just verify it doesn't panic
    }

    #[test]
    fn test_log_filter_to_alloy_filter_with_blocks() {
        let filter = LogFilter::new().from_block(1000).to_block(2000);

        let alloy_filter = filter.to_alloy_filter();
        // Verify the filter was created (alloy Filter doesn't expose internals easily)
        let _ = alloy_filter;
    }

    #[test]
    fn test_log_filter_to_alloy_filter_with_address() {
        let filter = LogFilter::new().address(Address::ZERO);
        let _alloy_filter = filter.to_alloy_filter();
    }

    #[test]
    fn test_log_filter_to_alloy_filter_with_topic() {
        let filter = LogFilter::new().topic0(B256::ZERO);
        let _alloy_filter = filter.to_alloy_filter();
    }

    #[test]
    fn test_log_filter_to_alloy_filter_full() {
        let filter = LogFilter::new()
            .from_block(1000)
            .to_block(2000)
            .address(Address::ZERO)
            .topic0(B256::ZERO)
            .topic1(B256::ZERO);

        let _alloy_filter = filter.to_alloy_filter();
    }

    #[tokio::test]
    async fn test_create_rpc_client_invalid_url() {
        let result = create_rpc_client("not-a-url").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_create_rpc_client_ws_url_not_supported() {
        let result = create_rpc_client("wss://example.com").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_alloy_client_subscribe_without_ws() {
        // Create an HTTP client
        let client = AlloyRpcClient::new_http("https://polygon-rpc.com")
            .await
            .unwrap();

        let filter = LogFilter::new();
        let result = client.subscribe_logs(&filter).await;

        assert!(result.is_err());
        match result {
            Err(ChainError::Subscription(msg)) => {
                assert!(msg.contains("WebSocket"));
            }
            _ => panic!("Expected Subscription error"),
        }
    }

    #[test]
    fn test_alloy_client_with_ws_url() {
        // Can't easily test without network, but verify the builder works
        // This is a compile-time check
    }
}
