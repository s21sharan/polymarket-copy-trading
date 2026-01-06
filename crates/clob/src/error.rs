//! Error types for the CLOB crate.

use thiserror::Error;

/// Errors that can occur when interacting with the CLOB API.
#[derive(Debug, Error, Clone)]
pub enum ClobError {
    /// HTTP request error.
    #[error("HTTP error: {0}")]
    Http(String),

    /// WebSocket error.
    #[error("WebSocket error: {0}")]
    WebSocket(String),

    /// Response parsing error.
    #[error("parse error: {0}")]
    Parse(String),

    /// API returned an error response.
    #[error("API error (code {code}): {message}")]
    Api {
        /// HTTP status code or API error code.
        code: u16,
        /// Error message from the API.
        message: String,
    },

    /// Authentication error.
    #[error("authentication error: {0}")]
    Auth(String),

    /// Request timeout.
    #[error("timeout: {0}")]
    Timeout(String),

    /// Invalid order parameters.
    #[error("invalid order: {0}")]
    InvalidOrder(String),

    /// Connection error.
    #[error("connection error: {0}")]
    Connection(String),

    /// Subscription error.
    #[error("subscription error: {0}")]
    Subscription(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_http() {
        let err = ClobError::Http("connection refused".to_string());
        let msg = err.to_string();
        assert!(msg.contains("connection refused"));
        assert!(msg.contains("HTTP error"));
    }

    #[test]
    fn test_error_display_websocket() {
        let err = ClobError::WebSocket("connection closed".to_string());
        let msg = err.to_string();
        assert!(msg.contains("connection closed"));
        assert!(msg.contains("WebSocket error"));
    }

    #[test]
    fn test_error_display_parse() {
        let err = ClobError::Parse("invalid JSON".to_string());
        let msg = err.to_string();
        assert!(msg.contains("invalid JSON"));
        assert!(msg.contains("parse error"));
    }

    #[test]
    fn test_error_display_api() {
        let err = ClobError::Api {
            code: 400,
            message: "bad request".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("400"));
        assert!(msg.contains("bad request"));
        assert!(msg.contains("API error"));
    }

    #[test]
    fn test_error_display_auth() {
        let err = ClobError::Auth("invalid API key".to_string());
        let msg = err.to_string();
        assert!(msg.contains("invalid API key"));
        assert!(msg.contains("authentication error"));
    }

    #[test]
    fn test_error_display_timeout() {
        let err = ClobError::Timeout("request timed out after 30s".to_string());
        let msg = err.to_string();
        assert!(msg.contains("request timed out"));
        assert!(msg.contains("timeout"));
    }

    #[test]
    fn test_error_display_invalid_order() {
        let err = ClobError::InvalidOrder("size must be positive".to_string());
        let msg = err.to_string();
        assert!(msg.contains("size must be positive"));
        assert!(msg.contains("invalid order"));
    }

    #[test]
    fn test_error_display_connection() {
        let err = ClobError::Connection("failed to connect".to_string());
        let msg = err.to_string();
        assert!(msg.contains("failed to connect"));
        assert!(msg.contains("connection error"));
    }

    #[test]
    fn test_error_display_subscription() {
        let err = ClobError::Subscription("invalid token".to_string());
        let msg = err.to_string();
        assert!(msg.contains("invalid token"));
        assert!(msg.contains("subscription error"));
    }

    #[test]
    fn test_error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ClobError>();
    }

    #[test]
    fn test_error_is_clone() {
        let err = ClobError::Http("test".to_string());
        let cloned = err.clone();
        assert_eq!(err.to_string(), cloned.to_string());
    }

    #[test]
    fn test_error_debug() {
        let err = ClobError::Api {
            code: 404,
            message: "not found".to_string(),
        };
        let debug = format!("{:?}", err);
        assert!(debug.contains("Api"));
        assert!(debug.contains("404"));
    }
}
