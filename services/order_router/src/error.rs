//! Error types for the Order Router service.

use thiserror::Error;

/// Errors that can occur in the Order Router service.
#[derive(Debug, Error)]
pub enum OrderRouterError {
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

    /// Signing error.
    #[error("Signing error: {0}")]
    Signing(#[from] signing::SigningError),

    /// CLOB API error.
    #[error("CLOB error: {0}")]
    Clob(#[from] clob::ClobError),

    /// Missing required field.
    #[error("Missing required field: {0}")]
    MissingField(String),

    /// Invalid order.
    #[error("Invalid order: {0}")]
    InvalidOrder(String),

    /// Signing service error.
    #[error("Signing service error: {0}")]
    SigningService(String),

    /// HTTP client error.
    #[error("HTTP error: {0}")]
    Http(String),
}

/// Result type alias for Order Router operations.
pub type Result<T> = std::result::Result<T, OrderRouterError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_config() {
        let err = OrderRouterError::Config("missing DATABASE_URL".to_string());
        assert!(err.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn test_error_display_missing_field() {
        let err = OrderRouterError::MissingField("client_order_id".to_string());
        assert!(err.to_string().contains("client_order_id"));
    }

    #[test]
    fn test_error_display_invalid_order() {
        let err = OrderRouterError::InvalidOrder("expired order".to_string());
        assert!(err.to_string().contains("expired order"));
    }
}

