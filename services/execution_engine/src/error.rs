//! Error types for the Execution Engine service.

use thiserror::Error;

/// Errors that can occur in the Execution Engine service.
#[derive(Debug, Error)]
pub enum ExecutionEngineError {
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

    /// Risk check error.
    #[error("Risk check error: {0}")]
    RiskCheck(#[from] risk::RiskError),

    /// Book cache is stale (older than allowed threshold).
    #[error("Book cache is stale: age {age_ms}ms exceeds threshold {threshold_ms}ms")]
    BookStale { age_ms: i64, threshold_ms: u64 },

    /// Book cache not found for token.
    #[error("Book cache not found for token: {0}")]
    MissingBook(String),

    /// Invalid book cache data.
    #[error("Invalid book cache data: {0}")]
    InvalidBookCache(String),

    /// Order limit price deviates too far from book mid price.
    #[error("Price deviation too large: {0}")]
    PriceDeviationTooLarge(String),

    /// Missing required field.
    #[error("Missing required field: {0}")]
    MissingField(String),

    /// Plan had targets that could not be processed (e.g. books missing), and zero intents
    /// were published. This is retryable — the plan should not be ACKed so books can arrive.
    #[error("Plan unprocessed: {targets_total} targets, {missing_book} missing books, 0 intents published")]
    PlanUnprocessed {
        targets_total: usize,
        missing_book: usize,
    },
}

/// Result type alias for Execution Engine operations.
pub type Result<T> = std::result::Result<T, ExecutionEngineError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_config() {
        let err = ExecutionEngineError::Config("missing DATABASE_URL".to_string());
        assert!(err.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn test_error_display_book_stale() {
        let err = ExecutionEngineError::BookStale {
            age_ms: 2000,
            threshold_ms: 1200,
        };
        assert!(err.to_string().contains("2000"));
        assert!(err.to_string().contains("1200"));
    }

    #[test]
    fn test_error_display_missing_book() {
        let err = ExecutionEngineError::MissingBook("token_123".to_string());
        assert!(err.to_string().contains("token_123"));
    }

    #[test]
    fn test_error_display_invalid_book_cache() {
        let err = ExecutionEngineError::InvalidBookCache("test error".to_string());
        assert!(err.to_string().contains("test error"));
    }

    #[test]
    fn test_error_display_missing_field() {
        let err = ExecutionEngineError::MissingField("field_name".to_string());
        assert!(err.to_string().contains("field_name"));
    }
}

