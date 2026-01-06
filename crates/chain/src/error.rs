//! Error types for the chain crate.

use thiserror::Error;

/// Errors that can occur when interacting with the blockchain.
#[derive(Debug, Error)]
pub enum ChainError {
    /// Failed to establish connection to RPC endpoint.
    #[error("connection error: {0}")]
    Connection(String),

    /// RPC request returned an error.
    #[error("RPC error {code}: {message}")]
    Rpc {
        /// Error code from the RPC response.
        code: i64,
        /// Error message from the RPC response.
        message: String,
    },

    /// Invalid RPC URL provided.
    #[error("invalid URL: {0}")]
    InvalidUrl(String),

    /// WebSocket subscription error.
    #[error("subscription error: {0}")]
    Subscription(String),

    /// Request timed out.
    #[error("timeout after {0}ms")]
    Timeout(u64),

    /// Invalid or unexpected response from RPC.
    #[error("invalid response: {0}")]
    InvalidResponse(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_connection() {
        let err = ChainError::Connection("failed to connect".to_string());
        let msg = err.to_string();
        assert!(msg.contains("failed to connect"));
        assert!(msg.contains("connection"));
    }

    #[test]
    fn test_error_display_rpc() {
        let err = ChainError::Rpc {
            code: -32000,
            message: "execution reverted".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("-32000"));
        assert!(msg.contains("execution reverted"));
    }

    #[test]
    fn test_error_display_invalid_url() {
        let err = ChainError::InvalidUrl("not-a-url".to_string());
        let msg = err.to_string();
        assert!(msg.contains("not-a-url"));
    }

    #[test]
    fn test_error_display_subscription() {
        let err = ChainError::Subscription("websocket closed".to_string());
        let msg = err.to_string();
        assert!(msg.contains("websocket closed"));
    }

    #[test]
    fn test_error_display_timeout() {
        let err = ChainError::Timeout(5000);
        let msg = err.to_string();
        assert!(msg.contains("5000"));
        assert!(msg.contains("timeout"));
    }

    #[test]
    fn test_error_display_invalid_response() {
        let err = ChainError::InvalidResponse("missing field".to_string());
        let msg = err.to_string();
        assert!(msg.contains("missing field"));
    }

    #[test]
    fn test_error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ChainError>();
    }

    #[test]
    fn test_error_debug() {
        let err = ChainError::Connection("test".to_string());
        let debug = format!("{:?}", err);
        assert!(debug.contains("Connection"));
    }
}
