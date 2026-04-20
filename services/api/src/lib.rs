//! API service library.

pub mod admin_db;
pub mod admin_handlers;
pub mod clob_auth;
pub mod config;
pub mod db;
pub mod discover_db;
pub mod discover_handlers;
pub mod error;
pub mod handlers;
pub mod leader_quality;
pub mod leaderboard_db;
pub mod leaderboard_fetcher;
pub mod leaderboard_handlers;
pub mod onchain_quality;
pub mod onchain_tx;
pub mod onchain_verification;
pub mod polymarket_client;
pub mod types;

pub use config::Config;
pub use error::{ApiError, Result};

