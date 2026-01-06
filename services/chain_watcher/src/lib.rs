//! Chain Watcher Service
//!
//! Subscribes to Polygon WebSocket logs for ERC-1155 Transfer events on the
//! Polymarket CTF contract, parses them, and emits `LeaderDeltaV1` messages
//! to Redis streams.
//!
//! ## Architecture
//!
//! ```text
//! Polygon RPC (WebSocket)
//!     ↓
//! Chain Watcher (this service)
//!     ↓ parse ERC-1155 transfers
//!     ↓ filter for leader wallets
//!     ↓ build LeaderDeltaV1
//!     ↓
//! Redis Stream (leader.delta.v1)
//!     ↓
//! Portfolio Engine (downstream consumer)
//! ```
//!
//! ## Features
//!
//! - **Real-time monitoring**: WebSocket subscription for instant updates
//! - **Catch-up on startup**: Queries missed blocks when restarting
//! - **Deduplication**: Uses `{tx_hash}:{log_index}` as idempotency key
//! - **Leader filtering**: Only processes transfers involving known leaders
//! - **Market resolution**: Queries Polymarket API for unknown tokens
//! - **Position caching**: Maintains position cache in Redis and Postgres

pub mod catchup;
pub mod config;
pub mod db;
pub mod error;
pub mod leader_cache;
pub mod polymarket_api;
pub mod redis_ops;
pub mod types;
pub mod watcher;

// Re-export commonly used types
pub use config::Config;
pub use error::{ChainWatcherError, Result};
pub use leader_cache::LeaderCache;
pub use polymarket_api::PolymarketClient;
pub use types::{LeaderDeltaV1, MarketTokenInfo, Outcome, PositionDeltaItem};
