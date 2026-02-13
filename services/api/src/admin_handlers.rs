//! Admin handlers for mock trading management.

use axum::{
    extract::{Path, State},
    response::Json,
};
use rust_decimal::Decimal;
use serde::Deserialize;
use sqlx::PgPool;
use uuid::Uuid;

use crate::admin_db;
use crate::db;
use crate::error::{ApiError, Result};
use crate::types::LeaderResponse;

// ============================================================================
// Request types
// ============================================================================

#[derive(Debug, Deserialize)]
pub struct CreateMockAccountRequest {
    pub display_name: Option<String>,
    pub initial_usdc: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct UpdateMockBalanceRequest {
    /// New absolute USDC balance to set.
    pub usdc_balance: Decimal,
}

#[derive(Debug, Deserialize)]
pub struct CreateMockRelationshipRequest {
    pub leader_id: Uuid,
    pub allocation_usdc: Decimal,
    pub leader_reference_usdc: Option<Decimal>,
    pub max_per_market_usdc: Option<Decimal>,
    pub max_total_exposure_usdc: Option<Decimal>,
    pub max_daily_loss_usdc: Option<Decimal>,
}

#[derive(Debug, Deserialize)]
pub struct CreateMockSessionKeyRequest {
    pub max_per_market_usdc: Option<Decimal>,
    pub max_total_exposure_usdc: Option<Decimal>,
    pub max_daily_loss_usdc: Option<Decimal>,
    pub expiry_days: Option<u32>,
}

// ============================================================================
// Handlers
// ============================================================================

/// POST /admin/mock-accounts - Create a mock account.
pub async fn create_mock_account(
    State(pool): State<PgPool>,
    Json(req): Json<CreateMockAccountRequest>,
) -> Result<Json<admin_db::MockAccountSummary>> {
    if req.initial_usdc < Decimal::ZERO {
        return Err(ApiError::Validation("initial_usdc must be non-negative".to_string()));
    }

    let account = admin_db::create_mock_account(
        &pool,
        req.display_name.as_deref(),
        req.initial_usdc,
    )
    .await?;

    tracing::info!(
        wallet_id = %account.wallet_id,
        wallet_address = %account.wallet_address,
        initial_usdc = %req.initial_usdc,
        "Created mock account"
    );

    Ok(Json(account))
}

/// GET /admin/leaders - List all leaders (including inactive). For mock admin dropdown so any leader can be selected.
pub async fn get_admin_leaders(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<LeaderResponse>>> {
    let leaders = db::get_all_leaders(&pool).await?;
    Ok(Json(leaders))
}

/// GET /admin/mock-accounts - List all mock accounts.
pub async fn list_mock_accounts(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<admin_db::MockAccountSummary>>> {
    let accounts = admin_db::list_mock_accounts(&pool).await?;
    Ok(Json(accounts))
}

/// GET /admin/mock-accounts/:id - Get mock account detail.
pub async fn get_mock_account(
    State(pool): State<PgPool>,
    Path(wallet_id): Path<Uuid>,
) -> Result<Json<admin_db::MockAccountDetail>> {
    let account = admin_db::get_mock_account(&pool, wallet_id).await?;
    Ok(Json(account))
}

/// PATCH /admin/mock-accounts/:id/balance - Set mock USDC balance.
pub async fn update_mock_balance(
    State(pool): State<PgPool>,
    Path(wallet_id): Path<Uuid>,
    Json(req): Json<UpdateMockBalanceRequest>,
) -> Result<Json<serde_json::Value>> {
    let new_balance = admin_db::set_mock_balance(&pool, wallet_id, req.usdc_balance).await?;

    tracing::info!(
        wallet_id = %wallet_id,
        new_balance = %new_balance,
        "Updated mock USDC balance"
    );

    Ok(Json(serde_json::json!({
        "wallet_id": wallet_id,
        "usdc_balance": new_balance.to_string(),
    })))
}

/// DELETE /admin/mock-accounts/:id - Delete mock account.
pub async fn delete_mock_account(
    State(pool): State<PgPool>,
    Path(wallet_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    admin_db::delete_mock_account(&pool, wallet_id).await?;

    tracing::info!(wallet_id = %wallet_id, "Deleted mock account");

    Ok(Json(serde_json::json!({
        "deleted": true,
        "wallet_id": wallet_id,
    })))
}

/// POST /admin/mock-accounts/:id/session-key - Create session key for mock account.
pub async fn create_mock_session_key(
    State(pool): State<PgPool>,
    Path(wallet_id): Path<Uuid>,
    Json(req): Json<CreateMockSessionKeyRequest>,
) -> Result<Json<serde_json::Value>> {
    let max_per_market = req.max_per_market_usdc.unwrap_or(Decimal::new(5000, 0));
    let max_total = req.max_total_exposure_usdc.unwrap_or(Decimal::new(10000, 0));
    let max_daily_loss = req.max_daily_loss_usdc.unwrap_or(Decimal::new(1000, 0));
    let expiry_days = req.expiry_days.unwrap_or(30);

    let (session_key_id, public_key, policy_hash) = admin_db::create_mock_session_key(
        &pool,
        wallet_id,
        max_per_market,
        max_total,
        max_daily_loss,
        expiry_days,
    )
    .await?;

    tracing::info!(
        wallet_id = %wallet_id,
        session_key_id = %session_key_id,
        public_key = %public_key,
        "Created mock session key"
    );

    Ok(Json(serde_json::json!({
        "session_key_id": session_key_id,
        "public_key": public_key,
        "policy_hash": policy_hash,
    })))
}

/// POST /admin/mock-accounts/:id/relationship - Create relationship for mock account.
pub async fn create_mock_relationship(
    State(pool): State<PgPool>,
    Path(wallet_id): Path<Uuid>,
    Json(req): Json<CreateMockRelationshipRequest>,
) -> Result<Json<serde_json::Value>> {
    if req.allocation_usdc <= Decimal::ZERO {
        return Err(ApiError::Validation("allocation_usdc must be positive".to_string()));
    }

    let max_per_market = req.max_per_market_usdc.unwrap_or(req.allocation_usdc);
    let max_total = req.max_total_exposure_usdc.unwrap_or(req.allocation_usdc);
    let max_daily_loss = req.max_daily_loss_usdc.unwrap_or(req.allocation_usdc / Decimal::new(2, 0));

    let relationship_id = admin_db::create_mock_relationship(
        &pool,
        wallet_id,
        req.leader_id,
        req.allocation_usdc,
        req.leader_reference_usdc,
        max_per_market,
        max_total,
        max_daily_loss,
    )
    .await?;

    tracing::info!(
        wallet_id = %wallet_id,
        relationship_id = %relationship_id,
        leader_id = %req.leader_id,
        "Created mock relationship (auto-activated)"
    );

    Ok(Json(serde_json::json!({
        "relationship_id": relationship_id,
        "status": "ACTIVE",
        "wallet_id": wallet_id,
    })))
}

/// GET /admin/mock-config - Get simulation config.
pub async fn get_mock_config(
    State(pool): State<PgPool>,
) -> Result<Json<admin_db::SimulationConfig>> {
    let config = admin_db::get_simulation_config(&pool).await?;
    Ok(Json(config))
}

/// PUT /admin/mock-config - Update simulation config.
pub async fn update_mock_config(
    State(pool): State<PgPool>,
    Json(config): Json<admin_db::SimulationConfig>,
) -> Result<Json<admin_db::SimulationConfig>> {
    // Validation
    if config.min_fill_delay_ms < 0 || config.max_fill_delay_ms < config.min_fill_delay_ms {
        return Err(ApiError::Validation(
            "Invalid delay range: min_fill_delay_ms must be >= 0 and <= max_fill_delay_ms".to_string(),
        ));
    }
    if config.min_chunks < 1 || config.max_chunks < config.min_chunks {
        return Err(ApiError::Validation(
            "Invalid chunk range: min_chunks must be >= 1 and <= max_chunks".to_string(),
        ));
    }

    admin_db::update_simulation_config(&pool, &config).await?;

    tracing::info!("Updated mock simulation config");

    Ok(Json(config))
}

/// GET /admin/mock-accounts/:id/performance - Get mock performance data.
pub async fn get_mock_performance(
    State(pool): State<PgPool>,
    Path(wallet_id): Path<Uuid>,
) -> Result<Json<admin_db::MockPerformance>> {
    let performance = admin_db::get_mock_performance(&pool, wallet_id).await?;
    Ok(Json(performance))
}
