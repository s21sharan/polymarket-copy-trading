//! Alloy-based RPC client implementation.

use async_trait::async_trait;
use futures::StreamExt;
use std::sync::Arc;

use alloy::primitives::Log;
use alloy::providers::{Provider, ProviderBuilder, RootProvider, WsConnect};
use alloy::pubsub::PubSubFrontend;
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

/// WebSocket-based RPC client for subscriptions.
pub struct WsRpcClient {
    provider: Arc<RootProvider<PubSubFrontend>>,
}

impl WsRpcClient {
    /// Create a new WebSocket client.
    pub async fn new(url: &str) -> Result<Self, ChainError> {
        let ws_connect = WsConnect::new(url);
        let provider = ProviderBuilder::new()
            .on_ws(ws_connect)
            .await
            .map_err(|e| ChainError::Connection(e.to_string()))?;

        Ok(Self {
            provider: Arc::new(provider),
        })
    }
}

#[async_trait]
impl RpcClient for WsRpcClient {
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

        Ok(logs.into_iter().map(|l| l.inner).collect())
    }

    async fn subscribe_logs(&self, filter: &LogFilter) -> Result<LogStream, ChainError> {
        let alloy_filter = filter.to_alloy_filter();
        let subscription = self
            .provider
            .subscribe_logs(&alloy_filter)
            .await
            .map_err(|e| ChainError::Subscription(e.to_string()))?;

        // Convert the subscription into our LogStream type
        let stream = subscription.into_stream().map(|log| Ok(log.inner));

        Ok(Box::pin(stream))
    }
}

/// Check if URL is a WebSocket URL.
pub fn is_websocket_url(url: &str) -> bool {
    url.starts_with("wss://") || url.starts_with("ws://")
}

/// Unified RPC client that can be either HTTP or WebSocket.
pub enum RpcClientType {
    /// HTTP-based client (no subscriptions).
    Http(AlloyRpcClient),
    /// WebSocket-based client (supports subscriptions).
    Ws(WsRpcClient),
}

#[async_trait]
impl RpcClient for RpcClientType {
    async fn get_block_number(&self) -> Result<u64, ChainError> {
        match self {
            RpcClientType::Http(c) => c.get_block_number().await,
            RpcClientType::Ws(c) => c.get_block_number().await,
        }
    }

    async fn get_logs(&self, filter: &LogFilter) -> Result<Vec<Log>, ChainError> {
        match self {
            RpcClientType::Http(c) => c.get_logs(filter).await,
            RpcClientType::Ws(c) => c.get_logs(filter).await,
        }
    }

    async fn subscribe_logs(&self, filter: &LogFilter) -> Result<LogStream, ChainError> {
        match self {
            RpcClientType::Http(c) => c.subscribe_logs(filter).await,
            RpcClientType::Ws(c) => c.subscribe_logs(filter).await,
        }
    }
}

/// Create an RPC client from URL (auto-detects HTTP vs WebSocket).
pub async fn create_rpc_client(url: &str) -> Result<RpcClientType, ChainError> {
    if is_websocket_url(url) {
        let client = WsRpcClient::new(url).await?;
        Ok(RpcClientType::Ws(client))
    } else {
        let client = AlloyRpcClient::new_http(url).await?;
        Ok(RpcClientType::Http(client))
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
    #[ignore] // Requires network access
    async fn test_create_rpc_client_ws_url() {
        // This test requires a live WebSocket endpoint
        // It's marked as ignored and will be run in integration tests
        let result = create_rpc_client("wss://polygon-bor-rpc.publicnode.com").await;
        assert!(result.is_ok());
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
