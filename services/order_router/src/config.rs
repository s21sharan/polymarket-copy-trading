//! Configuration for the Order Router service.

use std::env;

use crate::error::{Result, OrderRouterError};

/// Default block time for XREADGROUP in milliseconds.
pub const DEFAULT_READ_BLOCK_MS: u64 = 5000;

/// Default CLOB REST API URL.
pub const DEFAULT_CLOB_REST_URL: &str = "https://clob.polymarket.com";

/// Configuration for the Order Router service.
#[derive(Debug, Clone)]
pub struct Config {
    /// Postgres connection string.
    pub database_url: String,

    /// Redis connection URL.
    pub redis_url: String,

    /// Consumer name for Redis consumer group.
    pub consumer_name: String,

    /// Block time for XREADGROUP in milliseconds.
    pub read_block_ms: u64,

    /// CLOB REST API base URL.
    pub clob_rest_url: String,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Required environment variables:
    /// - `DATABASE_URL`: Postgres connection string
    /// - `REDIS_URL`: Redis connection URL
    ///
    /// Optional environment variables:
    /// - `CONSUMER_NAME`: Consumer name (default: "order_router")
    /// - `READ_BLOCK_MS`: Block time for XREADGROUP (default: 5000)
    /// - `CLOB_REST_URL`: CLOB REST API URL (default: "https://clob.polymarket.com")
    pub fn from_env() -> Result<Self> {
        let database_url = env::var("DATABASE_URL")
            .map_err(|_| OrderRouterError::Config("DATABASE_URL is required".to_string()))?;

        let redis_url = env::var("REDIS_URL")
            .map_err(|_| OrderRouterError::Config("REDIS_URL is required".to_string()))?;

        let consumer_name = env::var("CONSUMER_NAME")
            .unwrap_or_else(|_| "order_router".to_string());

        let read_block_ms = env::var("READ_BLOCK_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_READ_BLOCK_MS);

        let clob_rest_url = env::var("CLOB_REST_URL")
            .unwrap_or_else(|_| DEFAULT_CLOB_REST_URL.to_string());

        Ok(Self {
            database_url,
            redis_url,
            consumer_name,
            read_block_ms,
            clob_rest_url,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_read_block_ms() {
        assert_eq!(DEFAULT_READ_BLOCK_MS, 5000);
    }

    #[test]
    fn test_default_clob_rest_url() {
        assert_eq!(DEFAULT_CLOB_REST_URL, "https://clob.polymarket.com");
    }
}

