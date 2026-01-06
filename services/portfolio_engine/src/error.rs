//! Error types for the Portfolio Engine service.

use thiserror::Error;

/// Errors that can occur in the Portfolio Engine service.
#[derive(Debug, Error)]
pub enum PortfolioEngineError {
    /// Database error.
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    /// Redis error.
    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    /// JSON serialization/deserialization error.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    /// Configuration error.
    #[error("Configuration error: {0}")]
    Config(String),

    /// Portfolio calculation error.
    #[error("Portfolio error: {0}")]
    Portfolio(#[from] portfolio::PortfolioError),

    /// No active relationships for leader.
    #[error("No active relationships for leader: {0}")]
    NoActiveRelationships(String),

    /// Duplicate plan detected.
    #[error("Duplicate plan for tx_hash={tx_hash}, log_index={log_index}")]
    Duplicate { tx_hash: String, log_index: u64 },

    /// Missing required field.
    #[error("Missing required field: {0}")]
    MissingField(String),
}

/// Result type alias for Portfolio Engine operations.
pub type Result<T> = std::result::Result<T, PortfolioEngineError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_config() {
        let err = PortfolioEngineError::Config("missing DATABASE_URL".to_string());
        assert!(err.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn test_error_display_no_active_relationships() {
        let err = PortfolioEngineError::NoActiveRelationships("leader-123".to_string());
        assert!(err.to_string().contains("leader-123"));
    }

    #[test]
    fn test_error_display_duplicate() {
        let err = PortfolioEngineError::Duplicate {
            tx_hash: "0xabc".to_string(),
            log_index: 42,
        };
        let msg = err.to_string();
        assert!(msg.contains("0xabc"));
        assert!(msg.contains("42"));
    }
}
