//! # Chain Crate
//!
//! Polygon RPC client wrapper for block/log fetching and WebSocket subscriptions.
//!
//! ## Example
//!
//! ```rust,no_run
//! use chain::{create_rpc_client, LogFilter, RpcClient, RpcClientExt};
//! use alloy::primitives::address;
//!
//! #[tokio::main]
//! async fn main() -> Result<(), chain::ChainError> {
//!     // Create an HTTP client
//!     let client = create_rpc_client("https://polygon-rpc.com").await?;
//!
//!     // Get current block number
//!     let block = client.get_block_number().await?;
//!     println!("Current block: {}", block);
//!
//!     // Query logs with a filter
//!     let filter = LogFilter::new()
//!         .from_block(block - 100)
//!         .to_block(block)
//!         .address(address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E"));
//!
//!     let logs = client.get_logs(&filter).await?;
//!     println!("Found {} logs", logs.len());
//!
//!     Ok(())
//! }
//! ```
//!
//! ## WebSocket Subscriptions
//!
//! ```rust,no_run
//! use chain::{create_rpc_client, LogFilter, RpcClient};
//! use futures::StreamExt;
//!
//! #[tokio::main]
//! async fn main() -> Result<(), chain::ChainError> {
//!     // Create a WebSocket client
//!     let client = create_rpc_client("wss://polygon-bor-rpc.publicnode.com").await?;
//!
//!     let filter = LogFilter::new();
//!     let mut stream = client.subscribe_logs(&filter).await?;
//!
//!     while let Some(log) = stream.next().await {
//!         println!("Received log: {:?}", log?);
//!     }
//!
//!     Ok(())
//! }
//! ```

mod client;
mod error;
mod ext;
mod provider;
mod types;

// Core traits and types
pub use client::{LogStream, MockRpcClient, RpcClient};
pub use error::ChainError;
pub use ext::RpcClientExt;
pub use types::{BlockId, LogFilter};

// Provider implementations
pub use provider::{create_rpc_client, is_websocket_url, AlloyRpcClient, RpcClientType, WsRpcClient};

// Re-export commonly used alloy types
pub use alloy::primitives::{Address, B256};
pub use alloy::rpc::types::Log;
