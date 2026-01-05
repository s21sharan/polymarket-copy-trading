//! # Chain Crate
//!
//! Polygon RPC client wrapper for block/log fetching and WebSocket subscriptions.

mod client;
mod error;
mod ext;
mod provider;
mod types;

pub use client::{LogStream, MockRpcClient, RpcClient};
pub use error::ChainError;
pub use ext::RpcClientExt;
pub use provider::{create_rpc_client, is_websocket_url, AlloyRpcClient, RpcClientType, WsRpcClient};
pub use types::{BlockId, LogFilter};
