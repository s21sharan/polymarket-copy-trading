//! API Service Entry Point
//!
//! Axum-based REST API for leader directory, copy relationship management,
//! session key creation, Magic Safe sessions, and relationship activation/pause/status.

use axum::{
    extract::rejection::JsonRejection,
    http::{Method, StatusCode},
    response::{IntoResponse, Response},
    routing::{delete, get, patch, post},
    Json, Router,
};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::signal;
use tower::ServiceBuilder;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing_subscriber::EnvFilter;
use serde_json::json;

use api::{config::Config, admin_handlers, discover_handlers, handlers, leaderboard_handlers};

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
    // Disable statement caching for PgBouncer compatibility (Supabase uses transaction mode)
    let connect_options = PgConnectOptions::from_str(&config.database_url)
        .map_err(|e| anyhow::anyhow!("Invalid database URL: {}", e))?
        .statement_cache_capacity(0);
    let db_pool = Arc::new(
        PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(30))
            .connect_with(connect_options)
            .await?,
    );

    tracing::info!("Database connection established");

    // Custom JSON rejection handler to provide better error messages (used when JSON extractor fails)
    #[allow(dead_code)]
    async fn handle_json_rejection(err: JsonRejection) -> Response {
        let (status, error_message) = match err {
            JsonRejection::JsonDataError(e) => {
                (StatusCode::BAD_REQUEST, format!("Invalid JSON data: {}", e))
            }
            JsonRejection::JsonSyntaxError(e) => {
                (StatusCode::BAD_REQUEST, format!("Invalid JSON syntax: {}", e))
            }
            JsonRejection::MissingJsonContentType(_) => {
                (StatusCode::BAD_REQUEST, "Missing Content-Type: application/json".to_string())
            }
            _ => (
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("JSON deserialization error: {}", err),
            ),
        };

        let body = Json(json!({
            "error": error_message,
        }));

        (status, body).into_response()
    }

    // Build application with routes. Register more specific /copy/:id/* before /copy/:id
    // so path matching is unambiguous. Register PATCH and DELETE on /copy/:id (Axum merges them).
    let app = Router::new()
        .route("/health", get(handlers::health_check))
        .route("/wallets/exists", get(handlers::check_wallet_exists))
        .route("/leaders", get(handlers::get_leaders))
        .route("/leaders/by-address", post(handlers::get_or_create_leader_by_address))
        .route("/leaders/:id/deltas", get(handlers::get_leader_deltas))
        .route("/leaders/:id/quality", get(handlers::get_leader_quality))
        .route("/copy", get(handlers::list_relationships).post(handlers::create_relationship))
        .route("/copy/:id/activate", post(handlers::activate_relationship))
        .route("/copy/:id/pause", post(handlers::pause_relationship))
        .route("/copy/:id/status", get(handlers::get_relationship_status))
        .route("/portfolio/:id", get(handlers::get_portfolio))
        .route("/portfolio/:id/history", get(handlers::get_portfolio_history))
        .route("/copy/:id", patch(handlers::update_relationship))
        .route("/copy/:id", delete(handlers::delete_relationship))
        .route("/session-keys", post(handlers::create_session_key))
        .route("/session-keys/:id/repair-policy", post(handlers::repair_session_key_policy))
        .route("/magic-sessions", post(handlers::create_magic_session))
        .route("/session-keys/approve", post(handlers::approve_session_key_exchanges))
        .route("/session-keys/withdraw", post(handlers::withdraw_session_key_funds))
        .route("/discover/recent-trades", get(discover_handlers::discover_recent_trades))
        .route("/discover/saved-trades", get(discover_handlers::get_saved_trades))
        .route("/discover/trader/:address/profile", get(discover_handlers::get_trader_profile))
        .route("/leaderboard", get(leaderboard_handlers::get_leaderboard))
        .route("/leaderboard/sync", post(leaderboard_handlers::sync_leaderboard))
        .route("/test/order", post(handlers::place_test_order))
        .route("/debug/relationships", get(handlers::debug_list_all_relationships))
        .route("/debug/fix-relationship-session", post(handlers::debug_fix_relationship_magic_session))
        // Admin mock trading routes
        .route("/admin/leaders", get(admin_handlers::get_admin_leaders))
        .route("/admin/mock-accounts", get(admin_handlers::list_mock_accounts).post(admin_handlers::create_mock_account))
        .route("/admin/mock-accounts/:id", get(admin_handlers::get_mock_account).delete(admin_handlers::delete_mock_account))
        .route("/admin/mock-accounts/:id/balance", patch(admin_handlers::update_mock_balance))
        .route("/admin/mock-accounts/:id/session-key", post(admin_handlers::create_mock_session_key))
        .route("/admin/mock-accounts/:id/relationship", post(admin_handlers::create_mock_relationship))
        .route("/admin/mock-accounts/:id/performance", get(admin_handlers::get_mock_performance))
        .route("/admin/mock-config", get(admin_handlers::get_mock_config).put(admin_handlers::update_mock_config))
        .layer(
            ServiceBuilder::new()
                .layer(TraceLayer::new_for_http())
                .layer(
                    CorsLayer::new()
                        .allow_origin(Any)
                        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::PATCH, Method::DELETE])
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
