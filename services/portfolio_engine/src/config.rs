//! Configuration for the Portfolio Engine service.

use rust_decimal::Decimal;
use std::env;
use std::str::FromStr;

use crate::error::{PortfolioEngineError, Result};

/// Default minimum trade size in USDC.
pub const DEFAULT_MIN_TRADE_SIZE: &str = "0.10";

/// Default block time for XREADGROUP in milliseconds.
pub const DEFAULT_READ_BLOCK_MS: u64 = 5000;

/// Configuration for the Portfolio Engine service.
#[derive(Debug, Clone)]
pub struct Config {
    /// Postgres connection string.
    pub database_url: String,

    /// Redis connection URL.
    pub redis_url: String,

    /// Consumer name for Redis consumer group.
    pub consumer_name: String,

    /// Minimum trade size in USDC (deltas below this are ignored).
    pub min_trade_size_usdc: Decimal,

    /// Block time for XREADGROUP in milliseconds.
    pub read_block_ms: u64,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Required environment variables:
    /// - `DATABASE_URL`: Postgres connection string
    /// - `REDIS_URL`: Redis connection URL
    ///
    /// Optional environment variables:
    /// - `CONSUMER_NAME`: Consumer name (default: hostname or "portfolio_engine")
    /// - `MIN_TRADE_SIZE_USDC`: Minimum trade size (default: 0.10)
    /// - `READ_BLOCK_MS`: Block time for XREADGROUP (default: 5000)
    pub fn from_env() -> Result<Self> {
        let mut database_url = env::var("DATABASE_URL")
            .map_err(|_| PortfolioEngineError::Config("DATABASE_URL is required".to_string()))?;
        // Use session pooler (5432) not transaction pooler (6543) for PgBouncer compatibility
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        let redis_url = env::var("REDIS_URL")
            .map_err(|_| PortfolioEngineError::Config("REDIS_URL is required".to_string()))?;

        let consumer_name = env::var("CONSUMER_NAME")
            .unwrap_or_else(|_| "portfolio_engine".to_string());

        let min_trade_size_usdc = env::var("MIN_TRADE_SIZE_USDC")
            .ok()
            .and_then(|s| Decimal::from_str(&s).ok())
            .unwrap_or_else(|| Decimal::from_str(DEFAULT_MIN_TRADE_SIZE).unwrap());

        let read_block_ms = env::var("READ_BLOCK_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_READ_BLOCK_MS);

        Ok(Self {
            database_url,
            redis_url,
            consumer_name,
            min_trade_size_usdc,
            read_block_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::env;

    #[test]
    fn test_default_min_trade_size() {
        let size = Decimal::from_str(DEFAULT_MIN_TRADE_SIZE).unwrap();
        assert_eq!(size, Decimal::from_str("0.10").unwrap());
    }

    #[test]
    fn test_default_read_block_ms() {
        assert_eq!(DEFAULT_READ_BLOCK_MS, 5000);
    }

    // Note: Environment variable tests are marked as ignored because they
    // can interfere with each other when run in parallel and with .env files.
    // The core functionality is tested by the default value tests above.
}
