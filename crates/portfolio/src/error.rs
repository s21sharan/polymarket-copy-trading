//! Error types for the portfolio crate.

use thiserror::Error;

/// Errors that can occur in portfolio calculations.
#[derive(Debug, Error)]
pub enum PortfolioError {
    /// Invalid position data.
    #[error("invalid position: {0}")]
    InvalidPosition(String),

    /// Error during scaling calculation.
    #[error("scaling error: {0}")]
    ScalingError(String),

    /// Invalid delta operation.
    #[error("invalid delta: {0}")]
    InvalidDelta(String),

    /// Calculation overflow.
    #[error("calculation overflow: {0}")]
    Overflow(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_invalid_position() {
        let err = PortfolioError::InvalidPosition("negative balance".to_string());
        let msg = err.to_string();
        assert!(msg.contains("negative balance"));
        assert!(msg.contains("invalid position"));
    }

    #[test]
    fn test_error_display_scaling() {
        let err = PortfolioError::ScalingError("division by zero".to_string());
        let msg = err.to_string();
        assert!(msg.contains("division by zero"));
        assert!(msg.contains("scaling error"));
    }

    #[test]
    fn test_error_display_invalid_delta() {
        let err = PortfolioError::InvalidDelta("token mismatch".to_string());
        let msg = err.to_string();
        assert!(msg.contains("token mismatch"));
        assert!(msg.contains("invalid delta"));
    }

    #[test]
    fn test_error_display_overflow() {
        let err = PortfolioError::Overflow("value too large".to_string());
        let msg = err.to_string();
        assert!(msg.contains("value too large"));
        assert!(msg.contains("overflow"));
    }

    #[test]
    fn test_error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<PortfolioError>();
    }

    #[test]
    fn test_error_debug() {
        let err = PortfolioError::InvalidPosition("test".to_string());
        let debug = format!("{:?}", err);
        assert!(debug.contains("InvalidPosition"));
    }
}
