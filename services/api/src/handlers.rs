//! Request handlers for the API endpoints.

use axum::{
    extract::{Path, State},
    response::Json,
};
use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use crate::db;
use crate::error::{ApiError, Result};
use crate::types::{
    ActivateRelationshipRequest, CreateRelationshipRequest, CreateRelationshipResponse,
    CreateSessionKeyRequest, CreateSessionKeyResponse, LeaderResponse,
    RelationshipStatusResponse, SessionKeyPolicyResponse,
};
use signing::{compute_policy_hash, SessionKeyPolicy};

/// Get all active leaders.
pub async fn get_leaders(State(pool): State<PgPool>) -> Result<Json<Vec<LeaderResponse>>> {
    let leaders = db::get_leaders(&pool).await?;
    Ok(Json(leaders))
}

/// Create a copy relationship.
pub async fn create_relationship(
    State(pool): State<PgPool>,
    Json(req): Json<CreateRelationshipRequest>,
) -> Result<Json<CreateRelationshipResponse>> {
    // Validate inputs
    if req.allocation_usdc <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "allocation_usdc must be greater than zero".to_string(),
        ));
    }
    if req.max_per_market_usdc <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "max_per_market_usdc must be greater than zero".to_string(),
        ));
    }
    if req.max_total_exposure_usdc <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "max_total_exposure_usdc must be greater than zero".to_string(),
        ));
    }
    if req.max_daily_loss_usdc <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "max_daily_loss_usdc must be greater than zero".to_string(),
        ));
    }

    // Get or create user
    let user_id = if let Some(email) = &req.user_email {
        db::get_user_or_create(&pool, email).await?
    } else {
        // Create a user with a placeholder email if none provided
        // In production, you might want to require email
        let placeholder_email = format!("user_{}@placeholder.local", Uuid::new_v4());
        db::get_user_or_create(&pool, &placeholder_email).await?
    };

    // Get or create wallet
    let wallet_id = db::get_wallet_or_create(&pool, user_id, &req.follower_wallet, "smart_wallet")
        .await?;

    // Create relationship
    let relationship_id = db::create_relationship(
        &pool,
        user_id,
        wallet_id,
        req.leader_id,
        req.allocation_usdc,
        req.leader_reference_usdc,
        req.max_per_market_usdc,
        req.max_total_exposure_usdc,
        req.max_daily_loss_usdc,
        req.max_slippage_bps.unwrap_or(75),
        req.min_liquidity_usdc.unwrap_or_else(|| Decimal::from(500)),
    )
    .await?;

    Ok(Json(CreateRelationshipResponse {
        relationship_id,
        status: "PAUSED".to_string(),
    }))
}

/// Create a session key.
pub async fn create_session_key(
    State(pool): State<PgPool>,
    Json(req): Json<CreateSessionKeyRequest>,
) -> Result<Json<CreateSessionKeyResponse>> {
    let expiry_days = req.expiry_days.unwrap_or(7);
    let valid_until = Utc::now() + Duration::days(expiry_days as i64);

    // Get risk limits from relationship if provided
    let (max_per_market, max_total, max_daily_loss) = if let Some(rel_id) = req.relationship_id {
        db::get_relationship_risk_limits(&pool, rel_id).await?
    } else {
        // Default values if no relationship provided
        (
            Decimal::from(100),
            Decimal::from(1000),
            Decimal::from(50),
        )
    };

    // Build policy
    let policy = SessionKeyPolicy {
        max_per_market_usdc: max_per_market,
        max_total_exposure_usdc: max_total,
        max_daily_loss_usdc: max_daily_loss,
        allowed_operations: vec!["trade".to_string()],
        expiry_days,
    };

    // Compute policy hash
    let policy_hash = compute_policy_hash(&policy);

    // Generate placeholder key_handle (UUID as string)
    let key_handle = Uuid::new_v4().to_string();

    // Generate placeholder public_key (hex string)
    let mut hasher = Sha256::new();
    hasher.update(key_handle.as_bytes());
    hasher.update(req.follower_wallet_id.as_bytes());
    hasher.update(valid_until.to_rfc3339().as_bytes());
    let hash = hasher.finalize();
    let public_key = format!("0x{:064x}", hash);

    // Create session key in database
    let session_key_id = db::create_session_key(
        &pool,
        req.follower_wallet_id,
        public_key.clone(),
        key_handle.clone(),
        policy_hash,
        valid_until,
    )
    .await?;

    // Link to relationship if provided
    if let Some(rel_id) = req.relationship_id {
        db::link_session_key_to_relationship(&pool, rel_id, session_key_id).await?;
    }

    Ok(Json(CreateSessionKeyResponse {
        session_key_id,
        public_key,
        key_handle,
        policy: SessionKeyPolicyResponse {
            max_per_market_usdc: policy.max_per_market_usdc,
            max_total_exposure_usdc: policy.max_total_exposure_usdc,
            max_daily_loss_usdc: policy.max_daily_loss_usdc,
            allowed_operations: policy.allowed_operations,
            expiry_days: policy.expiry_days,
        },
        valid_until,
    }))
}

/// Activate a relationship.
pub async fn activate_relationship(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
    Json(_req): Json<ActivateRelationshipRequest>,
) -> Result<Json<serde_json::Value>> {
    // Get relationship to check current status
    let relationship = db::get_relationship(&pool, relationship_id).await?;

    // Check if already active
    if relationship.status == "ACTIVE" {
        return Ok(Json(json!({
            "message": "Relationship is already active",
            "relationship_id": relationship_id,
            "status": "ACTIVE"
        })));
    }

    // Check if paused (can only activate from PAUSED)
    if relationship.status != "PAUSED" {
        return Err(ApiError::Validation(format!(
            "Cannot activate relationship with status: {}",
            relationship.status
        )));
    }

    // Verify session key is set and valid
    if relationship.session_key_required {
        if let Some(session_key_id) = relationship.session_key_id {
            let is_valid = db::is_session_key_valid(&pool, session_key_id).await?;
            if !is_valid {
                return Err(ApiError::Validation(
                    "Session key is expired or revoked".to_string(),
                ));
            }
        } else {
            return Err(ApiError::Validation(
                "Session key is required but not set".to_string(),
            ));
        }
    }

    // Update status to ACTIVE
    db::update_relationship_status(&pool, relationship_id, "ACTIVE").await?;

    Ok(Json(json!({
        "message": "Relationship activated successfully",
        "relationship_id": relationship_id,
        "status": "ACTIVE"
    })))
}

/// Pause a relationship.
pub async fn pause_relationship(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    // Verify relationship exists
    let _relationship = db::get_relationship(&pool, relationship_id).await?;

    // Update status to PAUSED
    db::update_relationship_status(&pool, relationship_id, "PAUSED").await?;

    Ok(Json(json!({
        "message": "Relationship paused successfully",
        "relationship_id": relationship_id,
        "status": "PAUSED"
    })))
}

/// Get relationship status with recent plans and orders.
pub async fn get_relationship_status(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
) -> Result<Json<RelationshipStatusResponse>> {
    let status = db::get_relationship_status(&pool, relationship_id).await?;
    Ok(Json(status))
}

/// Health check endpoint.
pub async fn health_check() -> Json<serde_json::Value> {
    Json(json!({
        "status": "ok",
        "service": "api"
    }))
}

