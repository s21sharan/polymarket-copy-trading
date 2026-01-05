# Chain Crate Implementation Plan

## Overview
Polygon RPC client wrapper providing block/log fetching and WebSocket subscriptions for the copy trading system.

## TDD Approach
For each step:
1. **RED**: Write failing test first
2. **GREEN**: Implement minimal code to pass
3. **REFACTOR**: Clean up, run tests again

---

## Step 1: Project Setup & Error Types

### 1.1 Create error.rs (TDD)

**Test first:**
```rust
#[test]
fn test_error_display_connection() {
    let err = ChainError::Connection("failed to connect".to_string());
    assert!(err.to_string().contains("failed to connect"));
}

#[test]
fn test_error_display_rpc() {
    let err = ChainError::Rpc { code: -32000, message: "execution reverted".to_string() };
    assert!(err.to_string().contains("-32000"));
    assert!(err.to_string().contains("execution reverted"));
}

#[test]
fn test_error_is_send_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ChainError>();
}
```

**Implement:**
```rust
#[derive(Debug, thiserror::Error)]
pub enum ChainError {
    #[error("connection error: {0}")]
    Connection(String),

    #[error("RPC error {code}: {message}")]
    Rpc { code: i64, message: String },

    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    #[error("subscription error: {0}")]
    Subscription(String),

    #[error("timeout after {0}ms")]
    Timeout(u64),

    #[error("invalid response: {0}")]
    InvalidResponse(String),
}
```

**Run:** `cargo test -p chain`

---

## Step 2: Log Filter Types

### 2.1 Create types.rs (TDD)

**Test first:**
```rust
#[test]
fn test_log_filter_default() {
    let filter = LogFilter::default();
    assert!(filter.from_block.is_none());
    assert!(filter.to_block.is_none());
    assert!(filter.address.is_none());
    assert!(filter.topics.is_empty());
}

#[test]
fn test_log_filter_builder() {
    let filter = LogFilter::new()
        .from_block(1000)
        .to_block(2000)
        .address(Address::ZERO)
        .topic0(B256::ZERO);

    assert_eq!(filter.from_block, Some(1000));
    assert_eq!(filter.to_block, Some(2000));
    assert!(filter.address.is_some());
    assert_eq!(filter.topics.len(), 1);
}

#[test]
fn test_log_filter_clone() {
    let filter = LogFilter::new().from_block(100);
    let cloned = filter.clone();
    assert_eq!(filter.from_block, cloned.from_block);
}

#[test]
fn test_block_id_variants() {
    let latest = BlockId::Latest;
    let number = BlockId::Number(12345);
    let hash = BlockId::Hash(B256::ZERO);

    // Just verify they can be created
    assert!(matches!(latest, BlockId::Latest));
    assert!(matches!(number, BlockId::Number(12345)));
}
```

**Implement:**
```rust
use alloy::primitives::{Address, B256};

/// Block identifier for queries
#[derive(Debug, Clone, Copy)]
pub enum BlockId {
    Latest,
    Pending,
    Earliest,
    Number(u64),
    Hash(B256),
}

/// Filter for fetching logs
#[derive(Debug, Clone, Default)]
pub struct LogFilter {
    pub from_block: Option<u64>,
    pub to_block: Option<u64>,
    pub address: Option<Address>,
    pub topics: Vec<Option<B256>>,
}

impl LogFilter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn from_block(mut self, block: u64) -> Self {
        self.from_block = Some(block);
        self
    }

    pub fn to_block(mut self, block: u64) -> Self {
        self.to_block = Some(block);
        self
    }

    pub fn address(mut self, addr: Address) -> Self {
        self.address = Some(addr);
        self
    }

    pub fn topic0(mut self, topic: B256) -> Self {
        self.topics.push(Some(topic));
        self
    }

    pub fn topic1(mut self, topic: B256) -> Self {
        while self.topics.len() < 1 {
            self.topics.push(None);
        }
        self.topics.push(Some(topic));
        self
    }

    // ... topic2, topic3
}
```

**Run:** `cargo test -p chain`

---

## Step 3: RPC Client Trait

### 3.1 Create client.rs with trait definition (TDD)

**Test first:**
```rust
// Test that a mock client can implement the trait
#[tokio::test]
async fn test_mock_client_get_block_number() {
    let client = MockRpcClient::new(1000);
    let block = client.get_block_number().await.unwrap();
    assert_eq!(block, 1000);
}

#[tokio::test]
async fn test_mock_client_get_logs_empty() {
    let client = MockRpcClient::new(1000);
    let filter = LogFilter::new().from_block(100).to_block(200);
    let logs = client.get_logs(&filter).await.unwrap();
    assert!(logs.is_empty());
}
```

**Implement:**
```rust
use async_trait::async_trait;
use alloy::primitives::Log;
use futures::Stream;
use std::pin::Pin;

/// Stream of logs for subscriptions
pub type LogStream = Pin<Box<dyn Stream<Item = Result<Log, ChainError>> + Send>>;

/// RPC client trait for Polygon interactions
#[async_trait]
pub trait RpcClient: Send + Sync {
    /// Get the current block number
    async fn get_block_number(&self) -> Result<u64, ChainError>;

    /// Fetch logs matching the filter
    async fn get_logs(&self, filter: &LogFilter) -> Result<Vec<Log>, ChainError>;

    /// Subscribe to logs matching the filter (WebSocket)
    async fn subscribe_logs(&self, filter: &LogFilter) -> Result<LogStream, ChainError>;
}

/// Mock client for testing
#[cfg(test)]
pub struct MockRpcClient {
    block_number: u64,
    logs: Vec<Log>,
}

#[cfg(test)]
impl MockRpcClient {
    pub fn new(block_number: u64) -> Self {
        Self { block_number, logs: vec![] }
    }

    pub fn with_logs(mut self, logs: Vec<Log>) -> Self {
        self.logs = logs;
        self
    }
}

#[cfg(test)]
#[async_trait]
impl RpcClient for MockRpcClient {
    async fn get_block_number(&self) -> Result<u64, ChainError> {
        Ok(self.block_number)
    }

    async fn get_logs(&self, _filter: &LogFilter) -> Result<Vec<Log>, ChainError> {
        Ok(self.logs.clone())
    }

    async fn subscribe_logs(&self, _filter: &LogFilter) -> Result<LogStream, ChainError> {
        Err(ChainError::Subscription("mock does not support subscriptions".to_string()))
    }
}
```

**Run:** `cargo test -p chain`

---

## Step 4: Alloy Provider Implementation

### 4.1 Create provider.rs with AlloyRpcClient (TDD)

**Test first (unit tests with mocks):**
```rust
#[test]
fn test_parse_rpc_url_http() {
    let result = parse_rpc_url("https://polygon-rpc.com");
    assert!(result.is_ok());
}

#[test]
fn test_parse_rpc_url_ws() {
    let result = parse_rpc_url("wss://polygon-rpc.com/ws");
    assert!(result.is_ok());
}

#[test]
fn test_parse_rpc_url_invalid() {
    let result = parse_rpc_url("not-a-url");
    assert!(result.is_err());
}

#[test]
fn test_log_filter_to_alloy_filter() {
    let filter = LogFilter::new()
        .from_block(1000)
        .to_block(2000)
        .address(Address::ZERO);

    let alloy_filter = filter.to_alloy_filter();
    // Verify conversion works
    assert!(alloy_filter.block_option.is_some());
}
```

**Implement:**
```rust
use alloy::providers::{Provider, ProviderBuilder, WsConnect};
use alloy::rpc::types::Filter;

/// RPC client using alloy provider
pub struct AlloyRpcClient {
    provider: Box<dyn Provider + Send + Sync>,
    ws_url: Option<String>,
}

impl AlloyRpcClient {
    /// Create a new HTTP client
    pub async fn new_http(url: &str) -> Result<Self, ChainError> {
        let provider = ProviderBuilder::new()
            .on_http(url.parse().map_err(|_| ChainError::InvalidUrl(url.to_string()))?)
            .await
            .map_err(|e| ChainError::Connection(e.to_string()))?;

        Ok(Self {
            provider: Box::new(provider),
            ws_url: None,
        })
    }

    /// Create a new WebSocket client
    pub async fn new_ws(url: &str) -> Result<Self, ChainError> {
        let ws = WsConnect::new(url);
        let provider = ProviderBuilder::new()
            .on_ws(ws)
            .await
            .map_err(|e| ChainError::Connection(e.to_string()))?;

        Ok(Self {
            provider: Box::new(provider),
            ws_url: Some(url.to_string()),
        })
    }
}

#[async_trait]
impl RpcClient for AlloyRpcClient {
    async fn get_block_number(&self) -> Result<u64, ChainError> {
        self.provider
            .get_block_number()
            .await
            .map_err(|e| ChainError::Rpc { code: -1, message: e.to_string() })
    }

    async fn get_logs(&self, filter: &LogFilter) -> Result<Vec<Log>, ChainError> {
        let alloy_filter = filter.to_alloy_filter();
        self.provider
            .get_logs(&alloy_filter)
            .await
            .map_err(|e| ChainError::Rpc { code: -1, message: e.to_string() })
    }

    async fn subscribe_logs(&self, filter: &LogFilter) -> Result<LogStream, ChainError> {
        // Requires WebSocket connection
        if self.ws_url.is_none() {
            return Err(ChainError::Subscription("WebSocket connection required".to_string()));
        }
        // Implementation using alloy's subscription API
        todo!("Implement WebSocket subscription")
    }
}
```

**Run:** `cargo test -p chain`

---

## Step 5: WebSocket Subscription Support

### 5.1 Implement subscribe_logs (TDD)

**Test first (integration test, may need to skip in CI):**
```rust
#[tokio::test]
#[ignore] // Requires live RPC endpoint
async fn test_subscribe_logs_integration() {
    let client = AlloyRpcClient::new_ws("wss://polygon-mainnet.g.alchemy.com/v2/demo")
        .await
        .unwrap();

    let filter = LogFilter::new()
        .address(address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"));

    let mut stream = client.subscribe_logs(&filter).await.unwrap();

    // Just verify we can create the subscription
    // In real test, we'd wait for a log
}
```

**Implement:**
```rust
async fn subscribe_logs(&self, filter: &LogFilter) -> Result<LogStream, ChainError> {
    let ws_url = self.ws_url.as_ref()
        .ok_or_else(|| ChainError::Subscription("WebSocket URL required".to_string()))?;

    // Create a new WS connection for the subscription
    let ws = WsConnect::new(ws_url);
    let provider = ProviderBuilder::new()
        .on_ws(ws)
        .await
        .map_err(|e| ChainError::Connection(e.to_string()))?;

    let alloy_filter = filter.to_alloy_filter();
    let subscription = provider
        .subscribe_logs(&alloy_filter)
        .await
        .map_err(|e| ChainError::Subscription(e.to_string()))?;

    // Convert to our LogStream type
    let stream = subscription.into_stream().map(|result| {
        result.map_err(|e| ChainError::Subscription(e.to_string()))
    });

    Ok(Box::pin(stream))
}
```

**Run:** `cargo test -p chain`

---

## Step 6: Factory Function & Convenience Methods

### 6.1 Add factory and helpers (TDD)

**Test first:**
```rust
#[tokio::test]
async fn test_create_client_http() {
    // This will fail without a real endpoint, but tests the API
    let result = create_rpc_client("https://polygon-rpc.com").await;
    // In mock mode or with env var, this should succeed
}

#[test]
fn test_is_websocket_url() {
    assert!(is_websocket_url("wss://example.com"));
    assert!(is_websocket_url("ws://example.com"));
    assert!(!is_websocket_url("https://example.com"));
    assert!(!is_websocket_url("http://example.com"));
}

#[tokio::test]
async fn test_get_logs_for_address() {
    let client = MockRpcClient::new(1000);
    let logs = client.get_logs_for_address(
        Address::ZERO,
        1000,
        1100,
    ).await.unwrap();
    assert!(logs.is_empty());
}
```

**Implement:**
```rust
/// Check if URL is a WebSocket URL
pub fn is_websocket_url(url: &str) -> bool {
    url.starts_with("wss://") || url.starts_with("ws://")
}

/// Create an RPC client from URL (auto-detects HTTP vs WS)
pub async fn create_rpc_client(url: &str) -> Result<AlloyRpcClient, ChainError> {
    if is_websocket_url(url) {
        AlloyRpcClient::new_ws(url).await
    } else {
        AlloyRpcClient::new_http(url).await
    }
}

// Convenience extension trait
#[async_trait]
pub trait RpcClientExt: RpcClient {
    /// Get logs for a specific contract address in a block range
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

    /// Get ERC-1155 transfer logs for a contract
    async fn get_erc1155_transfers(
        &self,
        contract: Address,
        from_block: u64,
        to_block: u64,
    ) -> Result<Vec<Log>, ChainError> {
        use contracts::{TRANSFER_SINGLE_SIGNATURE, TRANSFER_BATCH_SIGNATURE};

        // Get both TransferSingle and TransferBatch events
        let filter_single = LogFilter::new()
            .from_block(from_block)
            .to_block(to_block)
            .address(contract)
            .topic0(TRANSFER_SINGLE_SIGNATURE);

        let filter_batch = LogFilter::new()
            .from_block(from_block)
            .to_block(to_block)
            .address(contract)
            .topic0(TRANSFER_BATCH_SIGNATURE);

        let mut logs = self.get_logs(&filter_single).await?;
        logs.extend(self.get_logs(&filter_batch).await?);

        // Sort by block number, then log index
        logs.sort_by_key(|log| (log.block_number, log.log_index));

        Ok(logs)
    }
}

// Blanket implementation
impl<T: RpcClient> RpcClientExt for T {}
```

**Run:** `cargo test -p chain`

---

## Step 7: Integration with contracts crate

### 7.1 Add helper to parse fetched logs (TDD)

**Test first:**
```rust
#[tokio::test]
async fn test_fetch_and_parse_erc1155_transfers() {
    use contracts::{parse_transfer_event, TransferSingleEvent};

    // Create mock client with a real log
    let mock_log = create_mock_transfer_single_log();
    let client = MockRpcClient::new(1000).with_logs(vec![mock_log]);

    let logs = client.get_erc1155_transfers(
        Address::ZERO,
        900,
        1100,
    ).await.unwrap();

    assert_eq!(logs.len(), 1);

    // Parse using contracts crate
    let events = parse_transfer_event(&logs[0]).unwrap();
    assert_eq!(events.len(), 1);
}
```

**Run:** `cargo test -p chain`

---

## Step 8: Re-exports & Documentation

### 8.1 Update lib.rs

```rust
//! # Chain Crate
//!
//! Polygon RPC client wrapper for block/log fetching and WebSocket subscriptions.
//!
//! ## Example
//!
//! ```rust,no_run
//! use chain::{create_rpc_client, LogFilter, RpcClient};
//! use alloy::primitives::address;
//!
//! #[tokio::main]
//! async fn main() {
//!     let client = create_rpc_client("https://polygon-rpc.com").await.unwrap();
//!
//!     let block = client.get_block_number().await.unwrap();
//!     println!("Current block: {}", block);
//!
//!     let filter = LogFilter::new()
//!         .from_block(block - 100)
//!         .to_block(block)
//!         .address(address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"));
//!
//!     let logs = client.get_logs(&filter).await.unwrap();
//!     println!("Found {} logs", logs.len());
//! }
//! ```

mod error;
mod types;
mod client;
mod provider;

pub use error::ChainError;
pub use types::{BlockId, LogFilter};
pub use client::{RpcClient, RpcClientExt, LogStream};
pub use provider::AlloyRpcClient;

// Factory function
pub use provider::{create_rpc_client, is_websocket_url};

// Re-export commonly used alloy types
pub use alloy::primitives::{Address, B256, Log};
```

### 8.2 Final test - public API

**Test:**
```rust
#[test]
fn test_public_api_accessible() {
    use chain::{
        ChainError, LogFilter, BlockId,
        RpcClient, RpcClientExt, LogStream,
        AlloyRpcClient, create_rpc_client, is_websocket_url,
        Address, B256, Log,
    };

    // Verify types are accessible
    let _ = LogFilter::new();
    let _ = BlockId::Latest;
    assert!(!is_websocket_url("https://example.com"));
}
```

**Run:** `cargo test -p chain`

---

## File Structure (Final)

```
crates/chain/
├── Cargo.toml
├── IMPLEMENTATION_PLAN.md
└── src/
    ├── lib.rs          # Re-exports, crate docs
    ├── error.rs        # ChainError enum
    ├── types.rs        # LogFilter, BlockId
    ├── client.rs       # RpcClient trait, MockRpcClient
    └── provider.rs     # AlloyRpcClient, create_rpc_client()
```

---

## Step 9: Integration Tests with Real Polygon RPC

### 9.1 Public RPC Endpoints

**HTTP Endpoints (Free, rate-limited):**
```rust
const HTTP_ENDPOINTS: &[&str] = &[
    "https://polygon-rpc.com",           // Official Polygon
    "https://rpc.ankr.com/polygon",      // Ankr (free tier)
    "https://polygon.llamarpc.com",      // LlamaRPC
    "https://polygon.drpc.org",          // dRPC
    "https://polygon-bor-rpc.publicnode.com",  // PublicNode
];
```

**WebSocket Endpoints (Free):**
```rust
const WS_ENDPOINTS: &[&str] = &[
    "wss://polygon-bor-rpc.publicnode.com",  // PublicNode (free WSS)
];
```

> **Note:** Many providers (Ankr, Alchemy, etc.) require API keys for WebSocket access.
> PublicNode offers free WSS without authentication.
> See: [Polygon RPC Endpoints](https://docs.polygon.technology/pos/reference/rpc-endpoints/)

---

### 9.2 HTTP Integration Tests (TDD)

Create `src/tests/integration_http.rs`:

```rust
//! Integration tests for HTTP RPC endpoints.
//! Run with: `cargo test -p chain --test integration_http -- --ignored`

use chain::{create_rpc_client, LogFilter, RpcClient, RpcClientExt};
use alloy::primitives::address;
use std::time::Duration;
use tokio::time::timeout;

/// Polymarket CTF Exchange contract address
const POLYMARKET_CTF: &str = "4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E";

/// Test timeout for RPC calls
const RPC_TIMEOUT: Duration = Duration::from_secs(30);

/// Public HTTP RPC endpoints to test
const HTTP_ENDPOINTS: &[&str] = &[
    "https://polygon-rpc.com",
    "https://rpc.ankr.com/polygon",
    "https://polygon.llamarpc.com",
    "https://polygon.drpc.org",
    "https://polygon-bor-rpc.publicnode.com",
];

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_block_number_all_endpoints() {
    for endpoint in HTTP_ENDPOINTS {
        println!("Testing endpoint: {}", endpoint);

        let result = timeout(RPC_TIMEOUT, async {
            let client = create_rpc_client(endpoint).await?;
            client.get_block_number().await
        }).await;

        match result {
            Ok(Ok(block)) => {
                println!("  ✓ Block number: {}", block);
                assert!(block > 50_000_000, "Block number should be > 50M on Polygon mainnet");
            }
            Ok(Err(e)) => {
                println!("  ✗ RPC error: {}", e);
                // Don't fail - some public endpoints may be temporarily unavailable
            }
            Err(_) => {
                println!("  ✗ Timeout after {:?}", RPC_TIMEOUT);
            }
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_block_number_polygon_rpc() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block number");

    println!("Current Polygon block: {}", block);
    assert!(block > 50_000_000, "Block should be > 50M");
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_logs_polymarket_ctf() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block");

    // Query last 100 blocks for Polymarket CTF events
    let filter = LogFilter::new()
        .from_block(current_block - 100)
        .to_block(current_block)
        .address(address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"));

    let logs = timeout(RPC_TIMEOUT, client.get_logs(&filter))
        .await
        .expect("request timeout")
        .expect("failed to get logs");

    println!("Found {} logs in last 100 blocks", logs.len());
    // Polymarket is active, should have some logs (but don't require it)
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_get_erc1155_transfers_polymarket() {
    use contracts::{parse_transfer_event, is_erc1155_transfer};

    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block");

    // Get ERC-1155 transfers from Polymarket CTF
    let logs = timeout(
        RPC_TIMEOUT,
        client.get_erc1155_transfers(
            address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"),
            current_block - 1000,
            current_block,
        )
    )
        .await
        .expect("request timeout")
        .expect("failed to get logs");

    println!("Found {} ERC-1155 transfer logs in last 1000 blocks", logs.len());

    // Parse any logs we found
    for log in logs.iter().take(5) {
        assert!(is_erc1155_transfer(log), "Should be ERC-1155 transfer");

        let events = parse_transfer_event(log).expect("failed to parse");
        println!("  Parsed {} transfer event(s)", events.len());

        for event in &events {
            println!("    Token: {}, Value: {}", event.token_id, event.value);
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_large_block_range_query() {
    let client = timeout(RPC_TIMEOUT, create_rpc_client("https://polygon-rpc.com"))
        .await
        .expect("connection timeout")
        .expect("failed to create client");

    let current_block = timeout(RPC_TIMEOUT, client.get_block_number())
        .await
        .expect("request timeout")
        .expect("failed to get block");

    // Query a large range (may hit rate limits)
    let filter = LogFilter::new()
        .from_block(current_block - 10000)
        .to_block(current_block)
        .address(address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"));

    let result = timeout(Duration::from_secs(60), client.get_logs(&filter)).await;

    match result {
        Ok(Ok(logs)) => println!("Large query returned {} logs", logs.len()),
        Ok(Err(e)) => println!("Large query failed (expected for public RPC): {}", e),
        Err(_) => println!("Large query timed out (expected)"),
    }
}
```

---

### 9.3 WebSocket Subscription Tests (TDD)

Create `src/tests/integration_ws.rs`:

```rust
//! Integration tests for WebSocket subscriptions.
//! Run with: `cargo test -p chain --test integration_ws -- --ignored`

use chain::{create_rpc_client, LogFilter, RpcClient};
use alloy::primitives::address;
use futures::StreamExt;
use std::time::Duration;
use tokio::time::timeout;

/// WebSocket endpoints to test
const WS_ENDPOINTS: &[&str] = &[
    "wss://polygon-bor-rpc.publicnode.com",
];

/// Timeout for establishing WebSocket connection
const WS_CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Timeout for receiving a log from subscription
const WS_LOG_TIMEOUT: Duration = Duration::from_secs(60);

#[tokio::test]
#[ignore] // Requires network access + may take time
async fn test_ws_connection() {
    for endpoint in WS_ENDPOINTS {
        println!("Testing WebSocket endpoint: {}", endpoint);

        let result = timeout(WS_CONNECT_TIMEOUT, create_rpc_client(endpoint)).await;

        match result {
            Ok(Ok(client)) => {
                println!("  ✓ Connected successfully");

                // Verify we can make a basic RPC call
                let block_result = timeout(
                    Duration::from_secs(10),
                    client.get_block_number()
                ).await;

                match block_result {
                    Ok(Ok(block)) => println!("  ✓ Block number: {}", block),
                    Ok(Err(e)) => println!("  ✗ RPC call failed: {}", e),
                    Err(_) => println!("  ✗ RPC call timeout"),
                }
            }
            Ok(Err(e)) => println!("  ✗ Connection failed: {}", e),
            Err(_) => println!("  ✗ Connection timeout after {:?}", WS_CONNECT_TIMEOUT),
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access + takes time waiting for logs
async fn test_ws_subscribe_logs_with_timeout() {
    let client = timeout(
        WS_CONNECT_TIMEOUT,
        create_rpc_client("wss://polygon-bor-rpc.publicnode.com")
    )
        .await
        .expect("connection timeout")
        .expect("failed to create WS client");

    // Subscribe to Polymarket CTF events
    let filter = LogFilter::new()
        .address(address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"));

    println!("Subscribing to Polymarket CTF logs...");

    let mut stream = timeout(Duration::from_secs(10), client.subscribe_logs(&filter))
        .await
        .expect("subscribe timeout")
        .expect("failed to subscribe");

    println!("Subscription active. Waiting for logs (timeout: {:?})...", WS_LOG_TIMEOUT);
    println!("(Polymarket must have activity for logs to appear)");

    // Wait for at least one log or timeout
    let log_result = timeout(WS_LOG_TIMEOUT, stream.next()).await;

    match log_result {
        Ok(Some(Ok(log))) => {
            println!("  ✓ Received log!");
            println!("    Block: {:?}", log.block_number);
            println!("    Tx: {:?}", log.transaction_hash);
            println!("    Topics: {}", log.topics().len());
        }
        Ok(Some(Err(e))) => {
            println!("  ✗ Stream error: {}", e);
        }
        Ok(None) => {
            println!("  ✗ Stream ended unexpectedly");
        }
        Err(_) => {
            println!("  ⚠ No logs received within {:?} (this is OK if Polymarket is quiet)", WS_LOG_TIMEOUT);
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_ws_subscribe_any_logs() {
    // Subscribe to ANY logs (not filtered) to verify subscription works
    let client = timeout(
        WS_CONNECT_TIMEOUT,
        create_rpc_client("wss://polygon-bor-rpc.publicnode.com")
    )
        .await
        .expect("connection timeout")
        .expect("failed to create WS client");

    // Empty filter = all logs
    let filter = LogFilter::new();

    println!("Subscribing to all Polygon logs...");

    let mut stream = timeout(Duration::from_secs(10), client.subscribe_logs(&filter))
        .await
        .expect("subscribe timeout")
        .expect("failed to subscribe");

    println!("Waiting for any log (should be fast on Polygon)...");

    // Polygon has high throughput, should get a log quickly
    let log_result = timeout(Duration::from_secs(30), stream.next()).await;

    match log_result {
        Ok(Some(Ok(log))) => {
            println!("  ✓ Received log from block {:?}", log.block_number);
        }
        Ok(Some(Err(e))) => {
            panic!("Stream error: {}", e);
        }
        Ok(None) => {
            panic!("Stream ended unexpectedly");
        }
        Err(_) => {
            panic!("No logs received within 30s - Polygon should have activity");
        }
    }
}

#[tokio::test]
#[ignore] // Requires network access
async fn test_ws_multiple_logs() {
    let client = timeout(
        WS_CONNECT_TIMEOUT,
        create_rpc_client("wss://polygon-bor-rpc.publicnode.com")
    )
        .await
        .expect("connection timeout")
        .expect("failed to create WS client");

    // Subscribe to all logs
    let filter = LogFilter::new();

    let mut stream = timeout(Duration::from_secs(10), client.subscribe_logs(&filter))
        .await
        .expect("subscribe timeout")
        .expect("failed to subscribe");

    println!("Collecting logs for 10 seconds...");

    let mut count = 0;
    let collection_timeout = Duration::from_secs(10);
    let start = std::time::Instant::now();

    while start.elapsed() < collection_timeout {
        match timeout(Duration::from_secs(2), stream.next()).await {
            Ok(Some(Ok(_))) => {
                count += 1;
                if count % 100 == 0 {
                    println!("  Received {} logs...", count);
                }
            }
            Ok(Some(Err(e))) => {
                println!("  Stream error after {} logs: {}", count, e);
                break;
            }
            Ok(None) => {
                println!("  Stream ended after {} logs", count);
                break;
            }
            Err(_) => {
                // Timeout waiting for next log, continue
            }
        }
    }

    println!("  ✓ Collected {} logs in {:?}", count, start.elapsed());
    assert!(count > 0, "Should receive at least some logs on Polygon");
}
```

---

### 9.4 Unit Tests with Mocks (Already in Step 3)

The `MockRpcClient` from Step 3 is used for unit tests. Here are additional mock tests:

```rust
// In src/client.rs tests module

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::{Address, Bytes, B256, U256};

    fn create_mock_log() -> Log {
        Log {
            address: Address::ZERO,
            data: alloy::primitives::LogData::new(
                vec![B256::ZERO],
                Bytes::new(),
            ).unwrap(),
        }
    }

    #[tokio::test]
    async fn test_mock_client_get_block_number() {
        let client = MockRpcClient::new(12345678);
        let block = client.get_block_number().await.unwrap();
        assert_eq!(block, 12345678);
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
        let client = MockRpcClient::new(1000).with_logs(vec![mock_log.clone()]);

        let filter = LogFilter::new();
        let logs = client.get_logs(&filter).await.unwrap();

        assert_eq!(logs.len(), 1);
    }

    #[tokio::test]
    async fn test_mock_client_subscribe_fails() {
        let client = MockRpcClient::new(1000);
        let filter = LogFilter::new();

        let result = client.subscribe_logs(&filter).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_mock_client_ext_methods() {
        let client = MockRpcClient::new(1000);

        let logs = client.get_logs_for_address(
            Address::ZERO,
            100,
            200
        ).await.unwrap();

        assert!(logs.is_empty());
    }
}
```

---

## Checklist

- [ ] Step 1: Error types (`ChainError`)
- [ ] Step 2: Log filter types (`LogFilter`, `BlockId`)
- [ ] Step 3: RPC client trait (`RpcClient`, `MockRpcClient`)
- [ ] Step 4: Alloy provider implementation (`AlloyRpcClient`)
- [ ] Step 5: WebSocket subscription support
- [ ] Step 6: Factory function & convenience methods
- [ ] Step 7: Integration with contracts crate
- [ ] Step 8: Re-exports & documentation
- [ ] Step 9: Integration tests (HTTP + WebSocket)

---

## Dependencies

The crate already has required dependencies in `Cargo.toml`:
- `tokio` - async runtime
- `alloy` - Ethereum client library
- `async-trait` - async trait support
- `futures` - Stream types
- `thiserror` - error handling
- `tracing` - logging

**Additional dependency needed:**
```toml
[dependencies]
contracts = { path = "../contracts" }  # For ERC-1155 signatures in helpers
```

---

## Commands

```bash
# Run unit tests only (fast, no network)
cargo test -p chain

# Run specific test
cargo test -p chain test_log_filter

# Run with output
cargo test -p chain -- --nocapture

# Run ALL tests including integration tests (requires network)
cargo test -p chain -- --ignored --nocapture

# Run only HTTP integration tests
cargo test -p chain integration_http -- --ignored --nocapture

# Run only WebSocket integration tests
cargo test -p chain integration_ws -- --ignored --nocapture

# Run a specific integration test
cargo test -p chain test_get_block_number_polygon_rpc -- --ignored --nocapture

# Check compilation
cargo check -p chain

# Run clippy
cargo clippy -p chain
```

### Test Categories

| Category | Command | Network Required | Duration |
|----------|---------|------------------|----------|
| Unit tests | `cargo test -p chain` | No | Fast (~1s) |
| HTTP integration | `cargo test -p chain integration_http -- --ignored` | Yes | Medium (~30s) |
| WebSocket integration | `cargo test -p chain integration_ws -- --ignored` | Yes | Slow (~60s+) |
| All tests | `cargo test -p chain -- --ignored` | Yes | Slow |

---

## Notes

- **Mock client**: Used for unit tests without network calls
- **Integration tests**: Marked with `#[ignore]` - run manually with `--ignored`
- **WebSocket**: Requires separate connection for subscriptions (alloy limitation)
- **Error handling**: All errors are wrapped in `ChainError` for consistent handling
- **Reconnection**: Not handled in this crate - chain_watcher service handles reconnect logic
