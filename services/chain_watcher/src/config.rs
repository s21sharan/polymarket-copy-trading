//! Configuration for the Chain Watcher service.

use alloy::primitives::{address, Address};
use std::env;

use crate::error::{ChainWatcherError, Result};

/// Default Polymarket CTF (Conditional Token Framework) contract address on Polygon.
/// This is the ERC-1155 token contract where position tokens are minted/transferred.
/// Note: 0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E is the CTF Exchange (order matching).
pub const DEFAULT_CTF_ADDRESS: Address = address!("4D97DCd97eC945f40cF65F87097ACe5EA0476045");

/// Default number of blocks to look back on startup for catch-up.
pub const DEFAULT_CATCHUP_LOOKBACK: u64 = 1000;

/// Default batch size for catch-up queries.
/// Kept small to avoid WS message size limit (~64MB) when fetching CTF logs over WebSocket.
pub const DEFAULT_CATCHUP_BATCH_SIZE: u64 = 50;

/// Default maximum block gap to attempt catch-up; larger gaps skip to current block.
pub const DEFAULT_MAX_CATCHUP_BLOCKS: u64 = 5_000;

/// Default Polymarket API base URL.
pub const DEFAULT_POLYMARKET_API_URL: &str = "https://clob.polymarket.com";

/// Default public Polygon WebSocket RPC fallback.
pub const DEFAULT_POLYGON_WS_FALLBACK: &str = "wss://polygon-bor-rpc.publicnode.com";

/// Configuration for the Chain Watcher service.
#[derive(Debug, Clone)]
pub struct Config {
    /// WebSocket URL for Polygon RPC.
    pub polygon_ws_url: String,

    /// HTTP RPC URL for Polygon (used for catch-up queries).
    pub polygon_http_url: Option<String>,

    /// Polymarket CTF Exchange contract address.
    pub ctf_contract_address: Address,

    /// Postgres connection string (6543 is rewritten to 5432 for PgBouncer compatibility).
    pub database_url: String,

    /// Redis connection URL.
    pub redis_url: String,

    /// Number of blocks to look back on startup for catch-up.
    pub catchup_block_lookback: u64,

    /// Maximum number of blocks per catch-up query batch.
    pub catchup_batch_size: u64,

    /// Maximum block gap to attempt catch-up; if gap exceeds this, cursor is advanced to current.
    pub max_catchup_blocks: u64,

    /// Polymarket API base URL.
    pub polymarket_api_url: String,

    /// Fallback WebSocket URL for Polygon RPC (used when primary fails).
    pub polygon_ws_fallback_url: Option<String>,

    /// If true, skip startup catchup (use for development to save RPC calls).
    pub skip_startup_catchup: bool,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Required environment variables:
    /// - `POLYGON_WS_URL`: WebSocket URL for Polygon RPC
    /// - `DATABASE_URL`: Postgres connection string
    /// - `REDIS_URL`: Redis connection URL
    ///
    /// Optional environment variables:
    /// - `POLYGON_RPC_URL`: HTTP RPC URL for catch-up queries
    /// - `POLYMARKET_CTF_ADDRESS`: CTF contract address (default: mainnet)
    /// - `CATCHUP_BLOCK_LOOKBACK`: Blocks to look back on startup (default: 1000)
    /// - `CATCHUP_BATCH_SIZE`: Batch size for catch-up queries (default: 100)
    /// - `CATCHUP_MAX_BLOCKS`: Max gap to replay; larger gaps skip to current (default: 5000)
    /// - `POLYMARKET_API_URL`: Polymarket API base URL
    /// - `SKIP_STARTUP_CATCHUP`: If set (e.g. "true"), skip startup catchup (dev only; saves RPC)
    pub fn from_env() -> Result<Self> {
        let polygon_ws_url = env::var("POLYGON_WS_URL")
            .map_err(|_| ChainWatcherError::Config("POLYGON_WS_URL is required".to_string()))?;

        let mut database_url = env::var("DATABASE_URL")
            .map_err(|_| ChainWatcherError::Config("DATABASE_URL is required".to_string()))?;
        // Use session pooler (5432) not transaction pooler (6543) for PgBouncer compatibility
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        let redis_url = env::var("REDIS_URL")
            .map_err(|_| ChainWatcherError::Config("REDIS_URL is required".to_string()))?;

        let polygon_http_url = env::var("POLYGON_RPC_URL").ok();

        let ctf_contract_address = env::var("POLYMARKET_CTF_ADDRESS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_CTF_ADDRESS);

        let catchup_block_lookback = env::var("CATCHUP_BLOCK_LOOKBACK")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_CATCHUP_LOOKBACK);

        let catchup_batch_size = env::var("CATCHUP_BATCH_SIZE")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_CATCHUP_BATCH_SIZE);

        let max_catchup_blocks = env::var("CATCHUP_MAX_BLOCKS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_MAX_CATCHUP_BLOCKS);

        let polymarket_api_url = env::var("POLYMARKET_API_URL")
            .unwrap_or_else(|_| DEFAULT_POLYMARKET_API_URL.to_string());

        let polygon_ws_fallback_url = Some(
            env::var("POLYGON_WS_FALLBACK_URL")
                .unwrap_or_else(|_| DEFAULT_POLYGON_WS_FALLBACK.to_string()),
        );

        let skip_startup_catchup = env::var("SKIP_STARTUP_CATCHUP")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(true);

        Ok(Self {
            polygon_ws_url,
            polygon_http_url,
            ctf_contract_address,
            database_url,
            redis_url,
            catchup_block_lookback,
            catchup_batch_size,
            max_catchup_blocks,
            polymarket_api_url,
            polygon_ws_fallback_url,
            skip_startup_catchup,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    // SAFETY: These tests manipulate environment variables which is inherently
    // unsafe in multi-threaded contexts. Tests should be run with --test-threads=1
    // or these specific tests should be run in isolation.

    unsafe fn clear_env_vars() {
        unsafe {
            env::remove_var("POLYGON_WS_URL");
            env::remove_var("POLYGON_RPC_URL");
            env::remove_var("DATABASE_URL");
            env::remove_var("REDIS_URL");
            env::remove_var("POLYMARKET_CTF_ADDRESS");
            env::remove_var("CATCHUP_BLOCK_LOOKBACK");
            env::remove_var("CATCHUP_BATCH_SIZE");
            env::remove_var("POLYMARKET_API_URL");
        }
    }

    #[test]
    fn test_default_ctf_address() {
        // Verify the default address is correct (Polymarket CTF Token contract on Polygon)
        // Note: alloy formats addresses in lowercase
        assert_eq!(
            format!("{:?}", DEFAULT_CTF_ADDRESS).to_lowercase(),
            "0x4d97dcd97ec945f40cf65f87097ace5ea0476045"
        );
    }

    // The following tests manipulate environment variables and should be run
    // with --test-threads=1 to avoid race conditions.
    // They are marked as #[ignore] for safety in parallel test runs.

    #[test]
    #[ignore]
    fn test_config_missing_polygon_ws_url() {
        unsafe {
            clear_env_vars();
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost");

            let result = Config::from_env();
            assert!(result.is_err());
            let err = result.unwrap_err();
            assert!(err.to_string().contains("POLYGON_WS_URL"));

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_missing_database_url() {
        unsafe {
            clear_env_vars();
            env::set_var("POLYGON_WS_URL", "wss://polygon.example.com");
            env::set_var("REDIS_URL", "redis://localhost");

            let result = Config::from_env();
            assert!(result.is_err());
            let err = result.unwrap_err();
            assert!(err.to_string().contains("DATABASE_URL"));

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_missing_redis_url() {
        unsafe {
            clear_env_vars();
            env::set_var("POLYGON_WS_URL", "wss://polygon.example.com");
            env::set_var("DATABASE_URL", "postgres://localhost/test");

            let result = Config::from_env();
            assert!(result.is_err());
            let err = result.unwrap_err();
            assert!(err.to_string().contains("REDIS_URL"));

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_with_required_vars() {
        unsafe {
            clear_env_vars();
            env::set_var("POLYGON_WS_URL", "wss://polygon.example.com");
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost");

            let config = Config::from_env().unwrap();

            assert_eq!(config.polygon_ws_url, "wss://polygon.example.com");
            assert_eq!(config.database_url, "postgres://localhost/test");
            assert_eq!(config.redis_url, "redis://localhost");
            assert!(config.polygon_http_url.is_none());
            assert_eq!(config.ctf_contract_address, DEFAULT_CTF_ADDRESS);
            assert_eq!(config.catchup_block_lookback, DEFAULT_CATCHUP_LOOKBACK);
            assert_eq!(config.catchup_batch_size, DEFAULT_CATCHUP_BATCH_SIZE);
            assert_eq!(config.polymarket_api_url, DEFAULT_POLYMARKET_API_URL);
            assert!(config.skip_startup_catchup); // default: skip startup catch-up

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_with_all_vars() {
        unsafe {
            clear_env_vars();
            env::set_var("POLYGON_WS_URL", "wss://polygon.example.com");
            env::set_var("POLYGON_RPC_URL", "https://polygon.example.com");
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost");
            env::set_var("CATCHUP_BLOCK_LOOKBACK", "500");
            env::set_var("CATCHUP_BATCH_SIZE", "50");
            env::set_var("POLYMARKET_API_URL", "https://api.example.com");

            let config = Config::from_env().unwrap();

            assert_eq!(
                config.polygon_http_url,
                Some("https://polygon.example.com".to_string())
            );
            assert_eq!(config.catchup_block_lookback, 500);
            assert_eq!(config.catchup_batch_size, 50);
            assert_eq!(config.polymarket_api_url, "https://api.example.com");

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_skip_startup_catchup() {
        unsafe {
            clear_env_vars();
            env::set_var("POLYGON_WS_URL", "wss://polygon.example.com");
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost");
            env::set_var("SKIP_STARTUP_CATCHUP", "true");
            let config = Config::from_env().unwrap();
            assert!(config.skip_startup_catchup);

            clear_env_vars();
        }
    }
}
