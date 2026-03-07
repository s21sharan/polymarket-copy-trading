//! Error types for the Chain Watcher service.

use thiserror::Error;

/// Errors that can occur in the Chain Watcher service.
#[derive(Debug, Error)]
pub enum ChainWatcherError {
    /// Database error.
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    /// Redis error.
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    /// Configuration error.
    #[error("Configuration error: {0}")]
    Config(String),

    /// Polymarket API error.
    #[error("Polymarket API error: {0}")]
    PolymarketApi(String),

    /// HTTP request error.
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    /// JSON serialization error.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Result type alias for Chain Watcher operations.
pub type Result<T> = std::result::Result<T, ChainWatcherError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_config() {
        let err = ChainWatcherError::Config("missing DATABASE_URL".to_string());
        assert!(err.to_string().contains("Configuration error"));
        assert!(err.to_string().contains("missing DATABASE_URL"));
    }

    #[test]
    fn test_error_display_polymarket_api() {
        let err = ChainWatcherError::PolymarketApi("rate limited".to_string());
        assert!(err.to_string().contains("rate limited"));
    }
}
