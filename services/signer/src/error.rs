//! Error types for the Signer service.

use thiserror::Error;

/// Errors that can occur in the Signer service.
#[derive(Debug, Error)]
pub enum SignerServiceError {
    /// Database error.
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    /// Signing error from the signing crate.
    #[error("Signing error: {0}")]
    Signing(#[from] signing::SigningError),

    /// Configuration error.
    #[error("Configuration error: {0}")]
    Config(String),
}

/// Result type alias for Signer service operations.
pub type Result<T> = std::result::Result<T, SignerServiceError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_config() {
        let err = SignerServiceError::Config("missing DATABASE_URL".to_string());
        assert!(err.to_string().contains("DATABASE_URL"));
    }

    #[test]
    fn test_error_display_database() {
        let db_err = sqlx::Error::PoolClosed;
        let err = SignerServiceError::Database(db_err);
        assert!(err.to_string().contains("Database error"));
    }

    #[test]
    fn test_error_display_signing() {
        let signing_err = signing::SigningError::PolicyHashMismatch;
        let err = SignerServiceError::Signing(signing_err);
        assert!(err.to_string().contains("Policy hash mismatch"));
    }
}

