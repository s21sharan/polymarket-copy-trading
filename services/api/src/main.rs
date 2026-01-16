//! API Service Entry Point
//!
//! Axum-based REST API for leader directory, copy relationship management,
//! session key creation, Magic Safe sessions, and relationship activation/pause/status.

use axum::{
    http::Method,
    routing::{get, post},
    Router,
};
use sqlx::postgres::PgPoolOptions;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::signal;
use tower::ServiceBuilder;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing_subscriber::EnvFilter;

use api::{config::Config, handlers};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing/logging
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    tracing::info!("Starting API service");

    // Load environment variables
    dotenv::dotenv().ok();

    // Load configuration
    let config = Config::from_env()?;

    tracing::info!(
        host = %config.host,
        port = config.port,
        "Configuration loaded"
    );

    // Initialize database pool
    let db_pool = Arc::new(
        PgPoolOptions::new()
            .max_connections(10)
            .connect(&config.database_url)
            .await?,
    );

    tracing::info!("Database connection established");

    // Build application with routes
    let app = Router::new()
        .route("/health", get(handlers::health_check))
        .route("/leaders", get(handlers::get_leaders))
        .route("/copy", post(handlers::create_relationship))
        .route("/session-keys", post(handlers::create_session_key))
        .route("/magic-sessions", post(handlers::create_magic_session))
        .route("/copy/:id/activate", post(handlers::activate_relationship))
        .route("/copy/:id/pause", post(handlers::pause_relationship))
        .route("/copy/:id/status", get(handlers::get_relationship_status))
        .layer(
            ServiceBuilder::new()
                .layer(TraceLayer::new_for_http())
                .layer(
                    CorsLayer::new()
                        .allow_origin(Any)
                        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
                        .allow_headers(Any),
                ),
        )
        .with_state((*db_pool).clone());

    // Create server address
    let addr = format!("{}:{}", config.host, config.port);

    tracing::info!(address = %addr, "Starting HTTP server");

    // Create TCP listener
    let listener = TcpListener::bind(&addr)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to bind to {}: {}", addr, e))?;

    // Create shutdown signal handler
    let shutdown_signal = async {
        let ctrl_c = async {
            signal::ctrl_c()
                .await
                .expect("Failed to install Ctrl+C handler");
        };

        #[cfg(unix)]
        let terminate = async {
            signal::unix::signal(signal::unix::SignalKind::terminate())
                .expect("Failed to install signal handler")
                .recv()
                .await;
        };

        #[cfg(not(unix))]
        let terminate = std::future::pending::<()>();

        tokio::select! {
            _ = ctrl_c => {},
            _ = terminate => {},
        }

        tracing::info!("Shutdown signal received");
    };

    // Start server
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal)
        .await
        .map_err(|e| anyhow::anyhow!("Server error: {}", e))?;

    tracing::info!("Server shutdown complete");
    Ok(())
}
