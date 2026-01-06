//! Error types for the contracts crate.

use thiserror::Error;

/// Errors that can occur when working with contract data.
#[derive(Debug, Error)]
pub enum ContractError {
    /// Invalid Ethereum address format.
    #[error("invalid address: {0}")]
    InvalidAddress(String),

    /// Invalid log data or format.
    #[error("invalid log: {0}")]
    InvalidLog(String),

    /// Failed to parse event data.
    #[error("parse error: {0}")]
    ParseError(String),

    /// Log does not match expected event signature.
    #[error("signature mismatch: expected {expected}, got {got}")]
    SignatureMismatch { expected: String, got: String },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invalid_address_error_display() {
        let err = ContractError::InvalidAddress("0xinvalid".to_string());
        let msg = err.to_string();
        assert!(msg.contains("0xinvalid"));
        assert!(msg.contains("invalid address"));
    }

    #[test]
    fn test_invalid_log_error_display() {
        let err = ContractError::InvalidLog("missing topics".to_string());
        let msg = err.to_string();
        assert!(msg.contains("missing topics"));
        assert!(msg.contains("invalid log"));
    }

    #[test]
    fn test_parse_error_display() {
        let err = ContractError::ParseError("failed to decode uint256".to_string());
        let msg = err.to_string();
        assert!(msg.contains("failed to decode uint256"));
        assert!(msg.contains("parse error"));
    }

    #[test]
    fn test_signature_mismatch_error_display() {
        let err = ContractError::SignatureMismatch {
            expected: "0xabc".to_string(),
            got: "0xdef".to_string(),
        };
        let msg = err.to_string();
        assert!(msg.contains("0xabc"));
        assert!(msg.contains("0xdef"));
        assert!(msg.contains("signature mismatch"));
    }

    #[test]
    fn test_error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ContractError>();
    }
}
