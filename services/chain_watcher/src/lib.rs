//! Chain Watcher Service
//!
//! Polls the Polymarket Data API for leader trade activity and emits
//! `LeaderDeltaV1` messages to Redis streams for downstream processing.
//!
//! ## Architecture
//!
//! ```text
//! Polymarket Data API (free, public)
//!     ↓ GET /activity?user={leader}&type=TRADE
//! Chain Watcher (this service)
//!     ↓ build LeaderDeltaV1
//!     ↓
//! Redis Stream (leader.delta.v1)
//!     ↓
//! Portfolio Engine (downstream consumer)
//! ```
//!
//! ## Features
//!
//! - **Poll-based monitoring**: Queries each leader's trade activity at a configurable interval
//! - **Catch-up on startup**: Fetches missed trades since the last cursor timestamp
//! - **Deduplication**: Uses `tx_hash + token_id` as idempotency key
//! - **Leader filtering**: Only polls known leader wallets (no wasted bandwidth)
//! - **Market resolution**: Queries Polymarket API for unknown tokens
//! - **Position caching**: Maintains position cache in Redis and Postgres
//! - **Zero RPC cost**: Uses the free Polymarket Data API instead of paid Polygon RPC

pub mod catchup;
pub mod config;
pub mod data_api;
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
