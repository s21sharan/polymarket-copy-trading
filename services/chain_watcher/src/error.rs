//! Error types for the Chain Watcher service.

use thiserror::Error;

/// Errors that can occur in the Chain Watcher service.
#[derive(Debug, Error)]
pub enum ChainWatcherError {
    /// RPC/blockchain connection error.
    #[error("RPC error: {0}")]
    Rpc(#[from] chain::ChainError),

    /// Database error.
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    /// Redis error.
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    /// Contract/event parsing error.
    #[error("Parse error: {0}")]
    Parse(#[from] contracts::ContractError),

    /// Configuration error.
    #[error("Configuration error: {0}")]
    Config(String),

    /// WebSocket disconnected.
    #[error("WebSocket disconnected")]
    Disconnected,

    /// Missing log metadata.
    #[error("Missing log metadata: {0}")]
    MissingMetadata(String),

    /// Leader not found.
    #[error("Leader not found for wallet: {0}")]
    LeaderNotFound(String),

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
        let err = ChainWatcherError::Config("missing POLYGON_WS_URL".to_string());
        assert!(err.to_string().contains("Configuration error"));
        assert!(err.to_string().contains("missing POLYGON_WS_URL"));
    }

    #[test]
    fn test_error_display_disconnected() {
        let err = ChainWatcherError::Disconnected;
        assert_eq!(err.to_string(), "WebSocket disconnected");
    }

    #[test]
    fn test_error_display_missing_metadata() {
        let err = ChainWatcherError::MissingMetadata("tx_hash".to_string());
        assert!(err.to_string().contains("tx_hash"));
    }

    #[test]
    fn test_error_display_leader_not_found() {
        let err = ChainWatcherError::LeaderNotFound("0x1234".to_string());
        assert!(err.to_string().contains("0x1234"));
    }

    #[test]
    fn test_error_display_polymarket_api() {
        let err = ChainWatcherError::PolymarketApi("rate limited".to_string());
        assert!(err.to_string().contains("rate limited"));
    }
}
