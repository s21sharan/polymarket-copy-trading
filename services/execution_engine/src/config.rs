//! Configuration for the Execution Engine service.

use std::env;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

use crate::error::{ExecutionEngineError, Result};

/// Default block time for XREADGROUP in milliseconds.
pub const DEFAULT_READ_BLOCK_MS: u64 = 5000;

/// Default maximum slippage in basis points.
pub const DEFAULT_MAX_SLIPPAGE_BPS: u32 = 75;

/// Default book stale threshold in milliseconds.
pub const DEFAULT_BOOK_STALE_MS: u64 = 1200;

/// Default initial wait after requesting token subscriptions, so clob_ws can subscribe and receive first book updates.
pub const DEFAULT_BOOK_INITIAL_WAIT_MS: u64 = 8000;

/// Default maximum price deviation from book mid (fraction). Orders with
/// limit/mid ratio outside [1 - threshold, 1 + threshold] are skipped.
pub const DEFAULT_MAX_PRICE_DEVIATION_FROM_MID: f64 = 0.20;
pub const DEFAULT_COPY_FEE_CENTS_PER_SHARE: Decimal = dec!(0);

/// Configuration for the Execution Engine service.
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

    /// Default maximum slippage in basis points.
    pub max_slippage_bps: u32,

    /// Book stale threshold in milliseconds.
    pub book_stale_ms: u64,

    /// Initial wait (ms) after pushing subscribe_tokens, before reading books (gives clob_ws time to subscribe and receive first updates).
    pub book_initial_wait_ms: u64,

    /// Maximum allowed deviation of limit price from book mid price (fraction).
    /// Orders outside this range are skipped. E.g. 0.20 = skip if > 20% from mid.
    pub max_price_deviation_from_mid: f64,

    /// Optional execution price skew to reflect platform fees in the quoted limit:
    /// buy limits are increased and sell limits are decreased by this amount.
    pub copy_fee_cents_per_share: Decimal,
}

impl Config {
    /// Load configuration from environment variables.
    ///
    /// Required environment variables:
    /// - `DATABASE_URL`: Postgres connection string
    /// - `REDIS_URL`: Redis connection URL
    ///
    /// Optional environment variables:
    /// - `CONSUMER_NAME`: Consumer name (default: "execution_engine")
    /// - `READ_BLOCK_MS`: Block time for XREADGROUP (default: 5000)
    /// - `MAX_SLIPPAGE_BPS`: Default slippage in basis points (default: 75)
    /// - `BOOK_STALE_MS`: Book stale threshold in milliseconds (default: 1200)
    /// - `BOOK_INITIAL_WAIT_MS`: Wait after requesting token subscriptions before reading books (default: 2000)
    pub fn from_env() -> Result<Self> {
        let mut database_url = env::var("DATABASE_URL")
            .map_err(|_| ExecutionEngineError::Config("DATABASE_URL is required".to_string()))?;
        if database_url.contains(":6543") {
            database_url = database_url.replace(":6543", ":5432");
        }

        let redis_url = env::var("REDIS_URL")
            .map_err(|_| ExecutionEngineError::Config("REDIS_URL is required".to_string()))?;

        let consumer_name = env::var("CONSUMER_NAME")
            .unwrap_or_else(|_| "execution_engine".to_string());

        let read_block_ms = env::var("READ_BLOCK_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_READ_BLOCK_MS);

        let max_slippage_bps = env::var("MAX_SLIPPAGE_BPS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_MAX_SLIPPAGE_BPS);

        let book_stale_ms = env::var("BOOK_STALE_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_BOOK_STALE_MS);

        let book_initial_wait_ms = env::var("BOOK_INITIAL_WAIT_MS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_BOOK_INITIAL_WAIT_MS);

        let max_price_deviation_from_mid = env::var("MAX_PRICE_DEVIATION_FROM_MID")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(DEFAULT_MAX_PRICE_DEVIATION_FROM_MID);

        let copy_fee_cents_per_share = env::var("COPY_FEE_CENTS_PER_SHARE")
            .ok()
            .and_then(|s| s.parse::<Decimal>().ok())
            .unwrap_or(DEFAULT_COPY_FEE_CENTS_PER_SHARE);

        Ok(Self {
            database_url,
            redis_url,
            consumer_name,
            read_block_ms,
            max_slippage_bps,
            book_stale_ms,
            book_initial_wait_ms,
            max_price_deviation_from_mid,
            copy_fee_cents_per_share,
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
    fn test_default_max_slippage_bps() {
        assert_eq!(DEFAULT_MAX_SLIPPAGE_BPS, 75);
    }

    #[test]
    fn test_default_book_stale_ms() {
        assert_eq!(DEFAULT_BOOK_STALE_MS, 1200);
    }

    #[test]
    fn test_config_defaults() {
        // Test that default values are reasonable
        assert!(DEFAULT_READ_BLOCK_MS > 0);
        assert!(DEFAULT_MAX_SLIPPAGE_BPS > 0 && DEFAULT_MAX_SLIPPAGE_BPS <= 1000);
        assert!(DEFAULT_BOOK_STALE_MS > 0);
    }
}

