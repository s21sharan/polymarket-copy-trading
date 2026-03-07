//! Configuration for the Chain Watcher service (Data API poller mode).

use std::env;

use crate::error::{ChainWatcherError, Result};

/// Default Polymarket Data API URL (free, public, no auth required).
pub const DEFAULT_DATA_API_URL: &str = "https://data-api.polymarket.com";

/// Default Polymarket CLOB API URL (for market metadata lookups).
pub const DEFAULT_POLYMARKET_API_URL: &str = "https://clob.polymarket.com";

/// Default poll interval in seconds.
pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 5;

/// Default lookback in seconds on first startup (24 hours).
pub const DEFAULT_INITIAL_LOOKBACK_SECS: i64 = 86_400;

/// Configuration for the Chain Watcher service.
#[derive(Debug, Clone)]
pub struct Config {
    /// Polymarket Data API base URL (free, public).
    pub data_api_url: String,

    /// Postgres connection string (6543 is rewritten to 5432 for PgBouncer compatibility).
    pub database_url: String,

    /// Redis connection URL.
    pub redis_url: String,

    /// How often to poll the Data API for each leader (seconds).
    pub poll_interval_secs: u64,

    /// How far back to look on first startup when no cursor exists (seconds).
    pub initial_lookback_secs: i64,

    /// Polymarket API base URL (CLOB, for market metadata).
    pub polymarket_api_url: String,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Required environment variables:
    /// - `DATABASE_URL`: Postgres connection string
    /// - `REDIS_URL`: Redis connection URL
    ///
    /// Optional environment variables:
    /// - `POLYMARKET_DATA_API_URL`: Data API base URL (default: https://data-api.polymarket.com)
    /// - `POLL_INTERVAL_SECS`: Poll interval in seconds (default: 5)
    /// - `INITIAL_LOOKBACK_SECS`: How far back to look on first start (default: 86400)
    /// - `POLYMARKET_API_URL`: CLOB API base URL for market metadata
    pub fn from_env() -> Result<Self> {
        let mut database_url = env::var("DATABASE_URL")
            .map_err(|_| ChainWatcherError::Config("DATABASE_URL is required".to_string()))?;
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        let redis_url = env::var("REDIS_URL")
            .map_err(|_| ChainWatcherError::Config("REDIS_URL is required".to_string()))?;

        let data_api_url = env::var("POLYMARKET_DATA_API_URL")
            .unwrap_or_else(|_| DEFAULT_DATA_API_URL.to_string());

        let poll_interval_secs = env::var("POLL_INTERVAL_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_POLL_INTERVAL_SECS);

        let initial_lookback_secs = env::var("INITIAL_LOOKBACK_SECS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_INITIAL_LOOKBACK_SECS);

        let polymarket_api_url = env::var("POLYMARKET_API_URL")
            .unwrap_or_else(|_| DEFAULT_POLYMARKET_API_URL.to_string());

        Ok(Self {
            data_api_url,
            database_url,
            redis_url,
            poll_interval_secs,
            initial_lookback_secs,
            polymarket_api_url,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    unsafe fn clear_env_vars() {
        unsafe {
            env::remove_var("DATABASE_URL");
            env::remove_var("REDIS_URL");
            env::remove_var("POLYMARKET_DATA_API_URL");
            env::remove_var("POLL_INTERVAL_SECS");
            env::remove_var("INITIAL_LOOKBACK_SECS");
            env::remove_var("POLYMARKET_API_URL");
        }
    }

    #[test]
    fn test_default_constants() {
        assert_eq!(DEFAULT_DATA_API_URL, "https://data-api.polymarket.com");
        assert_eq!(DEFAULT_POLL_INTERVAL_SECS, 5);
        assert_eq!(DEFAULT_INITIAL_LOOKBACK_SECS, 86_400);
    }

    #[test]
    #[ignore]
    fn test_config_missing_database_url() {
        unsafe {
            clear_env_vars();
            env::set_var("REDIS_URL", "redis://localhost");

            let result = Config::from_env();
            assert!(result.is_err());
            assert!(result.unwrap_err().to_string().contains("DATABASE_URL"));

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_missing_redis_url() {
        unsafe {
            clear_env_vars();
            env::set_var("DATABASE_URL", "postgres://localhost/test");

            let result = Config::from_env();
            assert!(result.is_err());
            assert!(result.unwrap_err().to_string().contains("REDIS_URL"));

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_with_required_vars() {
        unsafe {
            clear_env_vars();
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost");

            let config = Config::from_env().unwrap();

            assert_eq!(config.database_url, "postgres://localhost/test");
            assert_eq!(config.redis_url, "redis://localhost");
            assert_eq!(config.data_api_url, DEFAULT_DATA_API_URL);
            assert_eq!(config.poll_interval_secs, DEFAULT_POLL_INTERVAL_SECS);
            assert_eq!(config.initial_lookback_secs, DEFAULT_INITIAL_LOOKBACK_SECS);
            assert_eq!(config.polymarket_api_url, DEFAULT_POLYMARKET_API_URL);

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_with_custom_vars() {
        unsafe {
            clear_env_vars();
            env::set_var("DATABASE_URL", "postgres://localhost/test");
            env::set_var("REDIS_URL", "redis://localhost");
            env::set_var("POLYMARKET_DATA_API_URL", "https://custom-api.example.com");
            env::set_var("POLL_INTERVAL_SECS", "10");
            env::set_var("INITIAL_LOOKBACK_SECS", "3600");

            let config = Config::from_env().unwrap();

            assert_eq!(config.data_api_url, "https://custom-api.example.com");
            assert_eq!(config.poll_interval_secs, 10);
            assert_eq!(config.initial_lookback_secs, 3600);

            clear_env_vars();
        }
    }

    #[test]
    #[ignore]
    fn test_config_pgbouncer_port_rewrite() {
        unsafe {
            clear_env_vars();
            env::set_var("DATABASE_URL", "postgres://host:6543/db");
            env::set_var("REDIS_URL", "redis://localhost");

            let config = Config::from_env().unwrap();
            assert_eq!(config.database_url, "postgres://host:5432/db");

            clear_env_vars();
        }
    }
}
