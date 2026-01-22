//! Signer Service Entry Point
//!
//! HTTP service for session key validation and EIP-712 signing.

use axum::{
    extract::{Path, State},
    http::{Method, StatusCode},
    response::{IntoResponse, Json},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::cors::{Any, CorsLayer};
use tracing_subscriber::EnvFilter;
use uuid::Uuid;

use signer::{SignerService, SignerServiceError};
use signing::{Signer, TypedData};

/// Application state shared across handlers.
struct AppState {
    signer: SignerService,
}

/// Request body for signing typed data.
#[derive(Debug, Deserialize)]
struct SignRequest {
    typed_data: TypedData,
}

/// Response for successful signing.
#[derive(Debug, Serialize)]
struct SignResponse {
    signature: String,
}

/// Response for key validation.
#[derive(Debug, Serialize)]
struct ValidateKeyResponse {
    valid: bool,
    public_key: String,
    valid_from: String,
    valid_until: String,
}

/// Error response.
#[derive(Debug, Serialize)]
struct ErrorResponse {
    error: String,
}

/// Health check endpoint.
async fn health_check() -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "status": "ok",
        "service": "signer"
    }))
}

/// Validate a session key.
async fn validate_key(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<Uuid>,
) -> impl IntoResponse {
    match state.signer.validate_key(&key_id).await {
        Ok(key) => {
            let response = ValidateKeyResponse {
                valid: true,
                public_key: key.public_key,
                valid_from: key.valid_from.to_rfc3339(),
                valid_until: key.valid_until.to_rfc3339(),
            };
            (StatusCode::OK, Json(serde_json::to_value(response).unwrap()))
        }
        Err(e) => {
            let response = ErrorResponse {
                error: e.to_string(),
            };
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(response).unwrap()),
            )
        }
    }
}

/// Sign typed data with a session key.
async fn sign_typed_data(
    State(state): State<Arc<AppState>>,
    Path(key_id): Path<Uuid>,
    Json(request): Json<SignRequest>,
) -> impl IntoResponse {
    match state
        .signer
        .sign_typed_data(&key_id, &request.typed_data)
        .await
    {
        Ok(signature) => {
            let response = SignResponse { signature };
            (StatusCode::OK, Json(serde_json::to_value(response).unwrap()))
        }
        Err(e) => {
            let response = ErrorResponse {
                error: e.to_string(),
            };
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::to_value(response).unwrap()),
            )
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing/logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting Signer service");

    // Load environment variables
    dotenv::dotenv().ok();

    // Load configuration
    let config = signer::config::Config::from_env()?;

    // Get host and port from environment
    let host = std::env::var("SIGNER_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("SIGNER_PORT")
        .unwrap_or_else(|_| "3001".to_string())
        .parse()
        .unwrap_or(3001);

    tracing::info!(host = %host, port = port, "Configuration loaded");

    // Initialize database pool with PgBouncer compatibility
    let connect_options = PgConnectOptions::from_str(&config.database_url)?
        .statement_cache_capacity(0);
    let db_pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(connect_options)
        .await?;

    tracing::info!("Database connection established");

    // Create signer service
    let signer = if let Some(encryption_key) = config.encryption_key {
        SignerService::with_encryption_key(db_pool, encryption_key)
    } else {
        tracing::warn!("ENCRYPTION_KEY not set - signer will use placeholder signatures for keys without private keys");
        SignerService::new(db_pool)
    };

    let state = Arc::new(AppState { signer });

    // Build router
    let app = Router::new()
        .route("/health", get(health_check))
        .route("/keys/:key_id/validate", get(validate_key))
        .route("/keys/:key_id/sign", post(sign_typed_data))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::GET, Method::POST])
                .allow_headers(Any),
        )
        .with_state(state);

    // Start server
    let addr = format!("{}:{}", host, port);
    tracing::info!(address = %addr, "Starting HTTP server");

    let listener = TcpListener::bind(&addr).await?;
    axum::serve(listener, app).await?;

    Ok(())
}
