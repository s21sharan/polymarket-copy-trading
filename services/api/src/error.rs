//! Error types for the API service.

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use thiserror::Error;

/// Result type alias for API operations.
pub type Result<T> = std::result::Result<T, ApiError>;

/// API error types.
#[derive(Debug, Error)]
pub enum ApiError {
    #[error("Database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Conflict: {0}")]
    Conflict(String),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("Internal error: {0}")]
    Internal(String),

    #[error("On-chain verification error: {0}")]
    OnChainVerification(String),

    #[error("Session key not authorized on-chain: {0}")]
    SessionKeyNotAuthorized(String),

    #[error("Policy hash mismatch: expected {expected}, got {got}")]
    PolicyHashMismatch { expected: String, got: String },

    #[error("Smart wallet contract interaction failed: {0}")]
    SmartWalletError(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error_message) = match self {
            ApiError::Database(e) => {
                tracing::error!("Database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, format!("Database error: {}", e))
            }
            ApiError::NotFound(msg) => (StatusCode::NOT_FOUND, msg),
            ApiError::Validation(msg) => (StatusCode::BAD_REQUEST, msg),
            ApiError::Conflict(msg) => (StatusCode::CONFLICT, msg),
            ApiError::Config(msg) => {
                tracing::error!("Configuration error: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, format!("Configuration error: {}", msg))
            }
            ApiError::Internal(msg) => {
                tracing::error!("Internal error: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, msg)
            }
            ApiError::OnChainVerification(msg) => {
                tracing::error!("On-chain verification error: {}", msg);
                (StatusCode::BAD_REQUEST, format!("On-chain verification failed: {}", msg))
            }
            ApiError::SessionKeyNotAuthorized(msg) => {
                tracing::warn!("Session key not authorized: {}", msg);
                (StatusCode::FORBIDDEN, msg)
            }
            ApiError::PolicyHashMismatch { expected, got } => {
                tracing::warn!("Policy hash mismatch: expected {}, got {}", expected, got);
                (
                    StatusCode::BAD_REQUEST,
                    format!("Policy hash mismatch: expected {}, got {}", expected, got),
                )
            }
            ApiError::SmartWalletError(msg) => {
                tracing::error!("Smart wallet error: {}", msg);
                (StatusCode::BAD_GATEWAY, format!("Smart wallet interaction failed: {}", msg))
            }
        };

        let body = Json(json!({
            "error": error_message,
        }));

        (status, body).into_response()
    }
}

