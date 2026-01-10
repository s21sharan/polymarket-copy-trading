//! Error types for the Reconciler service.

use thiserror::Error;
use uuid::Uuid;

/// Errors that can occur during reconciliation.
#[derive(Error, Debug)]
pub enum ReconcilerError {
    /// Configuration error.
    #[error("Configuration error: {0}")]
    ConfigError(String),

    /// Database error.
    #[error("Database error: {0}")]
    DatabaseError(#[from] sqlx::Error),

    /// Redis error.
    #[error("Redis error: {0}")]
    RedisError(#[from] redis::RedisError),

    /// RPC error when fetching on-chain data.
    #[error("RPC error: {0}")]
    RpcError(String),

    /// Relationship not found.
    #[error("Relationship not found: {0}")]
    RelationshipNotFound(Uuid),

    /// Leader not found.
    #[error("Leader not found: {0}")]
    LeaderNotFound(Uuid),

    /// Invalid position data.
    #[error("Invalid position data: {0}")]
    InvalidPositionData(String),

    /// Serialization error.
    #[error("Serialization error: {0}")]
    SerializationError(#[from] serde_json::Error),

    /// Contract interaction error.
    #[error("Contract error: {0}")]
    ContractError(String),

    /// Internal error.
    #[error("Internal error: {0}")]
    InternalError(String),
}

/// Result type for reconciler operations.
pub type Result<T> = std::result::Result<T, ReconcilerError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_error_display() {
        let err = ReconcilerError::ConfigError("missing DATABASE_URL".to_string());
        assert_eq!(err.to_string(), "Configuration error: missing DATABASE_URL");
    }

    #[test]
    fn test_rpc_error_display() {
        let err = ReconcilerError::RpcError("connection timeout".to_string());
        assert_eq!(err.to_string(), "RPC error: connection timeout");
    }

    #[test]
    fn test_relationship_not_found_display() {
        let id = Uuid::nil();
        let err = ReconcilerError::RelationshipNotFound(id);
        assert!(err.to_string().contains("Relationship not found"));
        assert!(err.to_string().contains(&id.to_string()));
    }

    #[test]
    fn test_leader_not_found_display() {
        let id = Uuid::nil();
        let err = ReconcilerError::LeaderNotFound(id);
        assert!(err.to_string().contains("Leader not found"));
        assert!(err.to_string().contains(&id.to_string()));
    }

    #[test]
    fn test_invalid_position_data_display() {
        let err = ReconcilerError::InvalidPositionData("negative balance".to_string());
        assert_eq!(err.to_string(), "Invalid position data: negative balance");
    }

    #[test]
    fn test_contract_error_display() {
        let err = ReconcilerError::ContractError("invalid address".to_string());
        assert_eq!(err.to_string(), "Contract error: invalid address");
    }

    #[test]
    fn test_internal_error_display() {
        let err = ReconcilerError::InternalError("unexpected state".to_string());
        assert_eq!(err.to_string(), "Internal error: unexpected state");
    }

    #[test]
    fn test_error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<ReconcilerError>();
    }
}
