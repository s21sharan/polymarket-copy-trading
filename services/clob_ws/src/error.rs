//! Service-specific error types for CLOB WS client.

use thiserror::Error;

use clob::ClobError;

/// Errors that can occur in the CLOB WS service.
#[derive(Debug, Error)]
#[allow(dead_code)]
pub enum ClobWsError {
    #[error("WebSocket error: {0}")]
    WebSocket(#[from] tokio_tungstenite::tungstenite::Error),

    #[error("CLOB error: {0}")]
    Clob(#[from] ClobError),

    #[error("Redis error: {0}")]
    Redis(#[from] redis::RedisError),

    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Connection error: {0}")]
    Connection(String),

    #[error("Invalid message: {0}")]
    InvalidMessage(String),

    #[error("Book state error: {0}")]
    BookState(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use clob::ClobError;

    // ==================== Error Display Tests ====================

    #[test]
    fn test_websocket_error_display() {
        let err = tokio_tungstenite::tungstenite::Error::ConnectionClosed;
        let clob_ws_err = ClobWsError::WebSocket(err);
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("WebSocket error"));
    }

    #[test]
    fn test_clob_error_display() {
        let err = ClobError::Connection("test".to_string());
        let clob_ws_err = ClobWsError::Clob(err);
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("CLOB error"));
    }

    #[test]
    fn test_redis_error_display() {
        let err = redis::RedisError::from((redis::ErrorKind::IoError, "test"));
        let clob_ws_err = ClobWsError::Redis(err);
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("Redis error"));
    }

    #[test]
    fn test_serialization_error_display() {
        let json = "invalid json {";
        let err = serde_json::from_str::<serde_json::Value>(json).unwrap_err();
        let clob_ws_err = ClobWsError::Serialization(err);
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("Serialization error"));
    }

    #[test]
    fn test_config_error_display() {
        let clob_ws_err = ClobWsError::Config("test config error".to_string());
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("Configuration error"));
        assert!(msg.contains("test config error"));
    }

    #[test]
    fn test_connection_error_display() {
        let clob_ws_err = ClobWsError::Connection("connection failed".to_string());
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("Connection error"));
        assert!(msg.contains("connection failed"));
    }

    #[test]
    fn test_invalid_message_error_display() {
        let clob_ws_err = ClobWsError::InvalidMessage("bad message".to_string());
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("Invalid message"));
        assert!(msg.contains("bad message"));
    }

    #[test]
    fn test_book_state_error_display() {
        let clob_ws_err = ClobWsError::BookState("book error".to_string());
        let msg = clob_ws_err.to_string();
        assert!(msg.contains("Book state error"));
        assert!(msg.contains("book error"));
    }

    // ==================== Error Conversion Tests ====================

    #[test]
    fn test_error_from_clob_error() {
        let clob_err = ClobError::Connection("test".to_string());
        let clob_ws_err: ClobWsError = clob_err.into();
        assert!(matches!(clob_ws_err, ClobWsError::Clob(_)));
    }

    #[test]
    fn test_error_from_redis_error() {
        let redis_err = redis::RedisError::from((redis::ErrorKind::IoError, "test"));
        let clob_ws_err: ClobWsError = redis_err.into();
        assert!(matches!(clob_ws_err, ClobWsError::Redis(_)));
    }

    #[test]
    fn test_error_from_serde_error() {
        let json = "invalid";
        let serde_err = serde_json::from_str::<serde_json::Value>(json).unwrap_err();
        let clob_ws_err: ClobWsError = serde_err.into();
        assert!(matches!(clob_ws_err, ClobWsError::Serialization(_)));
    }
}

