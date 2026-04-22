//! Request handlers for the API endpoints.

use axum::{
    extract::{Path, Query, State},
    response::Json,
};
use chrono::{Duration, Utc};
use rust_decimal::Decimal;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

use crate::db;
use crate::error::{ApiError, Result};
use crate::leader_quality::compute_leader_quality;
use crate::onchain_verification::OnChainVerifier;
use crate::polymarket_client::PolymarketClient;
use crate::types::{
    ActivateRelationshipRequest, ApproveSessionKeyRequest, ApproveSessionKeyResponse,
    CheckWalletExistsQuery, CreateMagicSessionRequest, CreateMagicSessionResponse,
    CreateRelationshipRequest, CreateRelationshipResponse, CreateSessionKeyRequest,
    CreateSessionKeyResponse, DeleteRelationshipQuery, GetOrCreateLeaderByAddressRequest,
    LeaderDeltaResponse, LeaderQualityResponse, LeaderResponse, ListRelationshipsQuery, PortfolioPosition,
    PortfolioResponse, PortfolioSummary, RelationshipDetail,
    RelationshipListItem, RelationshipStatusResponse, SessionKeyPolicyResponse, TestOrderRequest,
    TestOrderResponse, UpdateRelationshipRequest, WithdrawSessionKeyRequest,
    WithdrawSessionKeyResponse,
};
use rust_decimal::prelude::ToPrimitive;
use signing::{compute_policy_hash, SessionKeyPolicy};

/// Get all active leaders.
pub async fn get_leaders(State(pool): State<PgPool>) -> Result<Json<Vec<LeaderResponse>>> {
    let leaders = db::get_leaders(&pool).await?;
    Ok(Json(leaders))
}

/// Debug: List all relationships with magic_session info (development only).
pub async fn debug_list_all_relationships(
    State(pool): State<PgPool>,
) -> Result<Json<Vec<serde_json::Value>>> {
    let items = db::list_all_relationships_debug(&pool).await?;
    Ok(Json(items))
}

/// Debug: Fix a relationship by linking it to a specific magic_session (development only).
pub async fn debug_fix_relationship_magic_session(
    State(pool): State<PgPool>,
    Json(req): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>> {
    let relationship_id: Uuid = req
        .get("relationship_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::Validation("relationship_id required".to_string()))?
        .parse()
        .map_err(|_| ApiError::Validation("Invalid relationship_id".to_string()))?;

    let magic_session_id: Uuid = req
        .get("magic_session_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| ApiError::Validation("magic_session_id required".to_string()))?
        .parse()
        .map_err(|_| ApiError::Validation("Invalid magic_session_id".to_string()))?;

    db::debug_fix_relationship_magic_session(&pool, relationship_id, magic_session_id).await?;

    Ok(Json(serde_json::json!({
        "message": "Relationship magic_session updated",
        "relationship_id": relationship_id.to_string(),
        "magic_session_id": magic_session_id.to_string()
    })))
}

/// Get or create a leader by proxy address. Use when user pastes a wallet address.
pub async fn get_or_create_leader_by_address(
    State(pool): State<PgPool>,
    Json(req): Json<GetOrCreateLeaderByAddressRequest>,
) -> Result<Json<LeaderResponse>> {
    let normalized = contracts::normalize_address(&req.leader_proxy_addr)
        .map_err(|e| ApiError::Validation(format!("Invalid leader address: {}", e)))?;
    let addr_str = normalized.to_string();
    let leader = db::get_or_create_leader_by_proxy_addr(&pool, &addr_str).await?;
    Ok(Json(leader))
}

/// Get leader deltas (position changes) for a specific leader.
pub async fn get_leader_deltas(
    State(pool): State<PgPool>,
    Path(leader_id): Path<Uuid>,
) -> Result<Json<Vec<LeaderDeltaResponse>>> {
    // Fetch the most recent 100 deltas
    let deltas = db::get_leader_deltas(&pool, leader_id, 100).await?;
    Ok(Json(deltas))
}

/// Get leader quality report (high-frequency trading detection).
///
/// First checks the database for stored leader_deltas. If insufficient data
/// (< 10 events), falls back to querying Polygon on-chain Transfer events
/// for the leader's wallet address.
pub async fn get_leader_quality(
    State(pool): State<PgPool>,
    Path(leader_id): Path<Uuid>,
) -> Result<Json<LeaderQualityResponse>> {
    // Try DB timestamps first
    let mut timestamps = db::get_leader_delta_timestamps(&pool, leader_id).await?;

    // If insufficient DB data, try on-chain fallback
    if timestamps.len() < 10 {
        let leader = db::get_leader_by_id(&pool, leader_id).await?;
        match crate::onchain_quality::fetch_onchain_trade_timestamps(&leader.leader_proxy_addr)
            .await
        {
            Ok(onchain_ts) => {
                tracing::info!(
                    leader_id = %leader_id,
                    db_count = timestamps.len(),
                    onchain_count = onchain_ts.len(),
                    "Using on-chain fallback for leader quality"
                );
                timestamps = onchain_ts;
            }
            Err(e) => {
                tracing::warn!(
                    leader_id = %leader_id,
                    error = %e,
                    "On-chain quality fallback failed, using DB data"
                );
            }
        }
    }

    let report = compute_leader_quality(&timestamps);
    Ok(Json(LeaderQualityResponse {
        leader_id,
        has_sufficient_data: report.has_sufficient_data,
        high_frequency: report.high_frequency,
        max_trades_per_hour: report.max_trades_per_hour,
        trades_in_24h: report.trades_in_24h,
        median_interval_secs: report.median_interval_secs,
        burst_window_count: report.burst_window_count,
        data_points: report.data_points,
        exceeded_thresholds: report.exceeded_thresholds,
    }))
}

/// Check if a wallet exists (for determining if user is new or existing).
pub async fn check_wallet_exists(
    State(pool): State<PgPool>,
    Query(params): Query<CheckWalletExistsQuery>,
) -> Result<Json<serde_json::Value>> {
    let exists = db::wallet_exists(&pool, &params.wallet_address).await?;
    Ok(Json(json!({ "exists": exists })))
}

/// Create a copy relationship. Requires session_key_id and verifies session key on-chain before creating.
pub async fn create_relationship(
    State(pool): State<PgPool>,
    Json(req): Json<CreateRelationshipRequest>,
) -> Result<Json<CreateRelationshipResponse>> {
    // Require session key so we only create after on-chain authorization
    let session_key_id = req.session_key_id.ok_or_else(|| {
        ApiError::Validation(
            "session_key_id is required. Create a session key, authorize it on-chain, then create the relationship.".to_string(),
        )
    })?;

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

    // Session key must belong to the same follower wallet
    let key_wallet = db::get_wallet_address_for_session_key(&pool, session_key_id).await?;
    let req_wallet = req.follower_wallet.trim().to_lowercase();
    let key_wallet_norm = key_wallet.trim().to_lowercase();
    if req_wallet != key_wallet_norm {
        return Err(ApiError::Validation(
            "session_key_id does not belong to follower_wallet".to_string(),
        ));
    }

    // Verify session key is authorized on-chain before creating the relationship
    let (session_key_address, policy_hash) = db::get_session_key_details(&pool, session_key_id).await?;
    let verifier = OnChainVerifier::from_env()
        .map_err(|e| ApiError::Config(format!("Failed to create verifier: {}", e)))?;
    verifier
        .verify_session_key_authorization(
            &req.follower_wallet,
            &session_key_address,
            &policy_hash,
        )
        .await?;

    // Get or create user
    let user_id = if let Some(email) = &req.user_email {
        db::get_user_or_create(&pool, email).await?
    } else {
        let placeholder_email = format!("user_{}@placeholder.local", Uuid::new_v4());
        db::get_user_or_create(&pool, &placeholder_email).await?
    };

    // Get or create wallet
    let wallet_id = db::get_wallet_or_create(&pool, user_id, &req.follower_wallet, "smart_wallet")
        .await?;

    let auth_strategy = req
        .auth_strategy
        .clone()
        .unwrap_or_else(|| "session_key".to_string());
    if auth_strategy != "magic_safe" && auth_strategy != "session_key" {
        return Err(ApiError::Validation(
            "auth_strategy must be 'magic_safe' or 'session_key'".to_string(),
        ));
    }
    let session_key_required = true;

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
        &auth_strategy,
        session_key_required,
    )
    .await?;

    // Link the verified session key to the relationship
    db::link_session_key_to_relationship(&pool, relationship_id, session_key_id).await?;

    // Link any existing magic_session for this wallet to the relationship
    // This ensures CLOB API credentials are available for order submission
    if let Some(magic_session_id) = db::get_latest_magic_session_for_wallet(&pool, wallet_id).await? {
        tracing::info!(
            relationship_id = %relationship_id,
            magic_session_id = %magic_session_id,
            "Linking existing magic_session to relationship"
        );
        db::link_magic_session_to_relationship(&pool, relationship_id, magic_session_id).await?;
    }

    Ok(Json(CreateRelationshipResponse {
        relationship_id,
        status: "PAUSED".to_string(),
    }))
}

/// Create a session key.
///
/// Wallet addresses are normalized to lowercase for storage.
pub async fn create_session_key(
    State(pool): State<PgPool>,
    Json(req): Json<CreateSessionKeyRequest>,
) -> Result<Json<CreateSessionKeyResponse>> {
    // Validate address format
    contracts::normalize_address(&req.follower_wallet_address)
        .map_err(|e| ApiError::Validation(format!("Invalid wallet address: {}", e)))?;
    
    // Get or create wallet - if wallet doesn't exist, create it with a placeholder user
    let follower_wallet_id = match db::get_wallet_by_address(&pool, &req.follower_wallet_address).await {
        Ok(wallet_id) => wallet_id,
        Err(ApiError::NotFound(_)) => {
            // Wallet doesn't exist, create it with a placeholder user
            let placeholder_email = format!("wallet_{}@placeholder.local", req.follower_wallet_address.to_lowercase());
            let user_id = db::get_user_or_create(&pool, &placeholder_email).await?;
            db::get_wallet_or_create(&pool, user_id, &req.follower_wallet_address, "smart_wallet").await?
        }
        Err(e) => return Err(e),
    };

    // Use fixed expiry_days=7 so policy hash matches signer (signer uses hardcoded 7).
    let expiry_days = 7u32;
    let valid_until = Utc::now() + Duration::days(expiry_days as i64);

    // Get risk limits from relationship or from request (when creating key before relationship)
    let (max_per_market, max_total, max_daily_loss) = if let Some(rel_id) = req.relationship_id {
        db::get_relationship_risk_limits(&pool, rel_id).await?
    } else if let (Some(m), Some(t), Some(d)) = (
        req.max_per_market_usdc,
        req.max_total_exposure_usdc,
        req.max_daily_loss_usdc,
    ) {
        if m <= Decimal::ZERO || t <= Decimal::ZERO || d <= Decimal::ZERO {
            return Err(ApiError::Validation(
                "max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc must be positive when creating key without a relationship".to_string(),
            ));
        }
        (m, t, d)
    } else {
        return Err(ApiError::Validation(
            "Either relationship_id or (max_per_market_usdc, max_total_exposure_usdc, max_daily_loss_usdc) must be provided".to_string(),
        ));
    };

    // Build policy
    let policy = SessionKeyPolicy {
        max_per_market_usdc: max_per_market,
        max_total_exposure_usdc: max_total,
        max_daily_loss_usdc: max_daily_loss,
        allowed_operations: vec!["trade".to_string()],
        expiry_days,
    };

    // Compute policy hash (returned to frontend so it can use the exact same hash on-chain)
    let policy_hash = compute_policy_hash(&policy);
    let policy_hash_for_response = policy_hash.clone();

    // Generate real Ethereum keypair
    use k256::ecdsa::SigningKey;
    use k256::elliptic_curve::sec1::ToEncodedPoint;
    use rand::rngs::OsRng;
    use sha3::{Keccak256, Digest};

    let signing_key = SigningKey::random(&mut OsRng);
    let verifying_key = signing_key.verifying_key();
    
    // Get private key bytes
    let private_key_bytes = signing_key.to_bytes();
    
    // Derive Ethereum address from public key
    let public_key_point = verifying_key.to_encoded_point(false);
    let public_key_bytes = public_key_point.as_bytes();
    // Remove the 0x04 prefix (uncompressed point indicator)
    let public_key_no_prefix = &public_key_bytes[1..];
    // Hash with Keccak256 and take last 20 bytes
    let hash = Keccak256::digest(public_key_no_prefix);
    let address = format!("0x{}", hex::encode(&hash[12..]));
    
    // Use address as public_key (Ethereum address)
    let public_key = address.clone();
    
    // Generate key_handle (use address or a UUID)
    let key_handle = format!("sk_{}", Uuid::new_v4());

    // Encrypt private key if encryption key is available
    let private_key_encrypted = if let Ok(encryption_key_hex) = std::env::var("ENCRYPTION_KEY") {
        let hex_trimmed = encryption_key_hex.strip_prefix("0x").unwrap_or(&encryption_key_hex);
        if let Ok(encryption_key) = hex::decode(hex_trimmed) {
            if encryption_key.len() == 32 {
                use signer::encryption::encrypt_private_key;
                match encrypt_private_key(&private_key_bytes, &encryption_key) {
                    Ok(encrypted) => Some(encrypted),
                    Err(e) => {
                        tracing::warn!("Failed to encrypt private key: {}", e);
                        None
                    }
                }
            } else {
                tracing::warn!("ENCRYPTION_KEY must be 32 bytes (64 hex chars)");
                None
            }
        } else {
            tracing::warn!("ENCRYPTION_KEY is not valid hex");
            None
        }
    } else {
        tracing::warn!("ENCRYPTION_KEY not set - private key will not be encrypted");
        None
    };

    // Store exact policy JSON so signer can verify hash from same inputs (avoids mismatch if relationship limits change later).
    let policy_snapshot = serde_json::to_value(&policy).map_err(|e| {
        ApiError::Internal(format!("Failed to serialize policy for snapshot: {}", e))
    })?;

    // Create session key in database
    let session_key_id = db::create_session_key(
        &pool,
        follower_wallet_id,
        public_key.clone(),
        key_handle.clone(),
        policy_hash,
        valid_until,
        private_key_encrypted,
        Some(policy_snapshot),
    )
    .await?;

    // Derive CLOB API credentials from Polymarket using the session key
    let clob_base_url = std::env::var("CLOB_REST_URL")
        .unwrap_or_else(|_| "https://clob.polymarket.com".to_string());

    match crate::clob_auth::derive_clob_api_key(
        &private_key_bytes,
        &public_key,
        &clob_base_url,
    )
    .await
    {
        Ok(creds) => {
            tracing::info!(
                session_key_id = %session_key_id,
                api_key_prefix = %creds.api_key.chars().take(8).collect::<String>(),
                "Derived CLOB API credentials for session key"
            );
            if let Err(e) = db::update_session_key_clob_credentials(
                &pool,
                session_key_id,
                &creds.api_key,
                &creds.secret,
                &creds.passphrase,
            )
            .await
            {
                tracing::error!(
                    session_key_id = %session_key_id,
                    error = %e,
                    "Failed to store CLOB credentials — session key created without CLOB creds"
                );
            }
        }
        Err(e) => {
            tracing::error!(
                session_key_id = %session_key_id,
                error = %e,
                "Failed to derive CLOB API credentials — session key created without CLOB creds"
            );
        }
    }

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
        policy_hash: policy_hash_for_response,
        valid_until,
    }))
}

/// Create a Magic Safe session for Magic Link based authentication.
pub async fn create_magic_session(
    State(pool): State<PgPool>,
    Json(req): Json<CreateMagicSessionRequest>,
) -> Result<Json<CreateMagicSessionResponse>> {
    tracing::info!(
        "Creating magic session: follower={}, magic_eoa={}, safe={}, has_creds={}",
        req.follower_wallet_address,
        req.magic_eoa_address,
        req.safe_proxy_address,
        !req.clob_api_key.is_empty()
    );
    // Validate address format
    contracts::normalize_address(&req.follower_wallet_address)
        .map_err(|e| ApiError::Validation(format!("Invalid wallet address: {}", e)))?;
    contracts::normalize_address(&req.magic_eoa_address)
        .map_err(|e| ApiError::Validation(format!("Invalid Magic EOA address: {}", e)))?;
    contracts::normalize_address(&req.safe_proxy_address)
        .map_err(|e| ApiError::Validation(format!("Invalid Safe proxy address: {}", e)))?;

    // Get or create wallet - if wallet doesn't exist, create it with a placeholder user
    let follower_wallet_id = match db::get_wallet_by_address(&pool, &req.follower_wallet_address).await {
        Ok(wallet_id) => wallet_id,
        Err(ApiError::NotFound(_)) => {
            // Wallet doesn't exist, create it with a placeholder user
            let placeholder_email = format!("wallet_{}@placeholder.local", req.follower_wallet_address.to_lowercase());
            let user_id = db::get_user_or_create(&pool, &placeholder_email).await?;
            db::get_wallet_or_create(&pool, user_id, &req.follower_wallet_address, "smart_wallet").await?
        }
        Err(e) => return Err(e),
    };

    let magic_session_id = db::create_magic_session(
        &pool,
        follower_wallet_id,
        req.magic_eoa_address,
        req.safe_proxy_address,
        req.clob_api_key,
        req.clob_api_secret,
        req.clob_api_passphrase,
    )
    .await?;

    if let Some(relationship_id) = req.relationship_id {
        db::link_magic_session_to_relationship(&pool, relationship_id, magic_session_id).await?;
    }

    Ok(Json(CreateMagicSessionResponse { magic_session_id }))
}

/// Activate a relationship.
///
/// Performs on-chain verification of session key authorization unless
/// `skip_verification` is set to true (for testing only).
pub async fn activate_relationship(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
    Json(req): Json<ActivateRelationshipRequest>,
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
    // For Magic Safe, we require both Magic session AND session key
    if relationship.auth_strategy == "magic_safe" {
        // Check Magic session is active
        if let Some(magic_session_id) = relationship.magic_session_id {
            let is_active = db::is_magic_session_active(&pool, magic_session_id).await?;
            if !is_active {
                return Err(ApiError::Validation(
                    "Magic Safe session is revoked".to_string(),
                ));
            }
        } else {
            return Err(ApiError::Validation(
                "Magic Safe session is required but not set".to_string(),
            ));
        }
        
        // Check session key is set and valid (required for Magic Safe)
        if let Some(session_key_id) = relationship.session_key_id {
            let is_valid = db::is_session_key_valid(&pool, session_key_id).await?;
            if !is_valid {
                return Err(ApiError::Validation(
                    "Session key is expired or revoked".to_string(),
                ));
            }
            
            // Perform on-chain verification unless skipped
            if !req.skip_verification {
                let (session_key_address, policy_hash) =
                    db::get_session_key_details(&pool, session_key_id).await?;

                // Get follower wallet address (Safe proxy address for Magic Safe)
                let follower_wallet_address =
                    db::get_follower_wallet_address_for_relationship(&pool, relationship_id)
                        .await?;

                // Create on-chain verifier
                let verifier = OnChainVerifier::from_env()
                    .map_err(|e| ApiError::Config(format!("Failed to create verifier: {}", e)))?;

                // Verify session key authorization on-chain
                verifier
                    .verify_session_key_authorization(
                        &follower_wallet_address,
                        &session_key_address,
                        &policy_hash,
                    )
                    .await?;
            }
        } else {
            return Err(ApiError::Validation(
                "Session key is required for Magic Safe but not set".to_string(),
            ));
        }
    } else if relationship.session_key_required {
        if let Some(session_key_id) = relationship.session_key_id {
            // Check database validity (expiry, revocation)
            let is_valid = db::is_session_key_valid(&pool, session_key_id).await?;
            if !is_valid {
                return Err(ApiError::Validation(
                    "Session key is expired or revoked".to_string(),
                ));
            }

            // Perform on-chain verification unless skipped
            if !req.skip_verification {
                // Get session key details
                let (session_key_address, policy_hash) =
                    db::get_session_key_details(&pool, session_key_id).await?;

                // Get follower wallet address
                let follower_wallet_address =
                    db::get_follower_wallet_address_for_relationship(&pool, relationship_id)
                        .await?;

                // Create on-chain verifier
                let verifier = OnChainVerifier::from_env()
                    .map_err(|e| ApiError::Config(format!("Failed to create verifier: {}", e)))?;

                // Verify session key authorization on-chain
                verifier
                    .verify_session_key_authorization(
                        &follower_wallet_address,
                        &session_key_address,
                        &policy_hash,
                    )
                    .await?;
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

/// Delete a relationship. Requires follower_wallet query param for ownership verification.
pub async fn delete_relationship(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
    Query(q): Query<DeleteRelationshipQuery>,
) -> Result<Json<serde_json::Value>> {
    let owner_address = db::get_follower_wallet_address_for_relationship(&pool, relationship_id).await?;
    let requested = q.follower_wallet.trim().to_lowercase();
    let owner_normalized = owner_address.trim().to_lowercase();
    if requested != owner_normalized {
        return Err(ApiError::Validation(
            "follower_wallet does not match relationship owner".to_string(),
        ));
    }
    db::delete_relationship(&pool, relationship_id).await?;
    Ok(Json(json!({
        "message": "Relationship deleted",
        "relationship_id": relationship_id
    })))
}

/// List relationships for a follower wallet.
pub async fn list_relationships(
    State(pool): State<PgPool>,
    Query(q): Query<ListRelationshipsQuery>,
) -> Result<Json<Vec<RelationshipListItem>>> {
    let list = db::list_relationships_by_follower_wallet(&pool, &q.follower_wallet).await?;
    Ok(Json(list))
}

/// Repair a session key's policy snapshot from its linked relationship.
/// Use this for legacy keys that have no policy_snapshot or get "Policy hash mismatch"
/// (e.g. after relationship risk limits were updated). Sets policy_snapshot and policy_hash
/// from the relationship's current limits so the signer can verify.
pub async fn repair_session_key_policy(
    State(pool): State<PgPool>,
    Path(session_key_id): Path<Uuid>,
) -> Result<Json<serde_json::Value>> {
    let rel_id = db::get_relationship_id_for_session_key(&pool, session_key_id)
        .await?
        .ok_or_else(|| {
            ApiError::Validation(
                "Session key is not linked to a relationship".to_string(),
            )
        })?;
    let (max_per_market, max_total, max_daily_loss) =
        db::get_relationship_risk_limits(&pool, rel_id).await?;
    let policy = SessionKeyPolicy {
        max_per_market_usdc: max_per_market,
        max_total_exposure_usdc: max_total,
        max_daily_loss_usdc: max_daily_loss,
        allowed_operations: vec!["trade".to_string()],
        expiry_days: 7,
    };
    let policy_snapshot = serde_json::to_value(&policy).map_err(|e| {
        ApiError::Internal(format!("Failed to serialize policy: {}", e))
    })?;
    let policy_hash = compute_policy_hash(&policy);
    db::update_session_key_policy_snapshot(&pool, session_key_id, policy_snapshot, policy_hash)
        .await?;
    Ok(Json(json!({
        "session_key_id": session_key_id,
        "message": "Policy snapshot and hash updated from relationship. Signing should now succeed."
    })))
}

/// Update a relationship (allocation, risk limits, or session key).
pub async fn update_relationship(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
    Json(req): Json<UpdateRelationshipRequest>,
) -> Result<Json<RelationshipDetail>> {
    // If setting a new session key, verify it belongs to the relationship's follower then link.
    if let Some(session_key_id) = req.session_key_id {
        let rel = db::get_relationship(&pool, relationship_id).await?;
        let key_wallet_id = db::get_session_key_follower_wallet_id(&pool, session_key_id).await?;
        if key_wallet_id != rel.follower_wallet_id {
            return Err(ApiError::Validation(
                "session_key_id must belong to the relationship's follower wallet".to_string(),
            ));
        }
        db::link_session_key_to_relationship(&pool, relationship_id, session_key_id).await?;
    }
    let updated = db::update_relationship(
        &pool,
        relationship_id,
        req.allocation_usdc,
        req.max_per_market_usdc,
        req.max_total_exposure_usdc,
        req.max_daily_loss_usdc,
        req.max_slippage_bps,
    )
    .await?;
    Ok(Json(updated))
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

/// Place a test order directly to Redis (bypasses leader flow).
///
/// This endpoint is for testing session key authorization and order placement
/// without needing a leader to trigger the trade.
///
/// The order will be published to the `execution.order_intent.v1` Redis stream,
/// which will be picked up by the running order_router service.
pub async fn place_test_order(
    State(pool): State<PgPool>,
    Json(req): Json<TestOrderRequest>,
) -> Result<Json<TestOrderResponse>> {
    // 1. Validate the relationship exists
    let relationship = db::get_relationship(&pool, req.relationship_id).await?;

    // 2. Check relationship is ACTIVE
    if relationship.status != "ACTIVE" {
        return Err(ApiError::Validation(format!(
            "Relationship must be ACTIVE to place orders (current: {})",
            relationship.status
        )));
    }

    // 3. Validate session key is set
    if relationship.session_key_id.is_none() {
        return Err(ApiError::Validation(
            "Relationship has no session key configured".to_string(),
        ));
    }

    // 4. Validate side
    let side = match req.side.to_uppercase().as_str() {
        "BUY" => "BUY",
        "SELL" => "SELL",
        _ => {
            return Err(ApiError::Validation(
                "side must be 'BUY' or 'SELL'".to_string(),
            ))
        }
    };

    // 5. Validate price (0 < price < 1)
    if req.limit_price <= Decimal::ZERO || req.limit_price >= Decimal::ONE {
        return Err(ApiError::Validation(
            "limit_price must be between 0 and 1 exclusive".to_string(),
        ));
    }

    // 6. Validate size
    if req.size <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "size must be greater than zero".to_string(),
        ));
    }

    // 7. Get Redis URL from environment
    let redis_url = std::env::var("REDIS_URL").map_err(|_| {
        ApiError::Config("REDIS_URL is required for test orders".to_string())
    })?;

    // 8. Connect to Redis
    let client = redis::Client::open(redis_url.as_str()).map_err(|e| {
        ApiError::Internal(format!("Failed to create Redis client: {}", e))
    })?;
    let mut conn = client.get_multiplexed_async_connection().await.map_err(|e| {
        ApiError::Internal(format!("Failed to connect to Redis: {}", e))
    })?;

    // 9. Ensure market and market_token exist (satisfies orders FKs), then create plan row
    db::ensure_market(&pool, &req.market_id).await?;
    db::ensure_market_token(&pool, &req.token_id, &req.market_id).await?;
    let client_order_id = Uuid::new_v4();
    let plan_id = Uuid::new_v4();
    db::create_test_rebalance_plan(&pool, plan_id, req.relationship_id).await?;

    let expires_at_ms = (Utc::now().timestamp_millis()) + 60_000; // 60 seconds from now
    let max_slippage_bps = req.max_slippage_bps.unwrap_or(75);

    let order_intent = serde_json::json!({
        "schema": "OrderIntentV1",
        "client_order_id": client_order_id,
        "plan_id": plan_id,
        "relationship_id": req.relationship_id,
        "market_id": req.market_id,
        "token_id": req.token_id,
        "side": side,
        "size": req.size.to_string(),
        "order_type": "FAK",
        "limit_price": req.limit_price.to_string(),
        "max_slippage_bps": max_slippage_bps,
        "expires_at_ms": expires_at_ms
    });

    let payload = serde_json::to_string(&order_intent).map_err(|e| {
        ApiError::Internal(format!("Failed to serialize order intent: {}", e))
    })?;

    // 10. Publish to Redis stream
    let stream_id: String = redis::cmd("XADD")
        .arg("execution.order_intent.v1")
        .arg("*")
        .arg("payload")
        .arg(&payload)
        .query_async(&mut conn)
        .await
        .map_err(|e| ApiError::Internal(format!("Failed to publish to Redis: {}", e)))?;

    tracing::info!(
        client_order_id = %client_order_id,
        relationship_id = %req.relationship_id,
        market_id = %req.market_id,
        token_id = %req.token_id,
        side = %side,
        size = %req.size,
        limit_price = %req.limit_price,
        stream_id = %stream_id,
        "Published test order to Redis"
    );

    Ok(Json(TestOrderResponse {
        client_order_id,
        plan_id,
        stream_id,
        message: format!(
            "Order published to Redis. The order_router will process it. Check order status via GET /copy/{}/status",
            req.relationship_id
        ),
    }))
}

/// Approve CTF exchanges to spend USDC.e on behalf of a session key.
///
/// This submits on-chain `approve(MAX_UINT256)` transactions from the session key
/// to both CTF Exchange and NegRisk CTF Exchange contracts. The session key must
/// have MATIC for gas. This is a one-time operation per session key.
pub async fn approve_session_key_exchanges(
    State(pool): State<PgPool>,
    Json(req): Json<ApproveSessionKeyRequest>,
) -> Result<Json<ApproveSessionKeyResponse>> {
    // 1. Get session key private key and address
    let (encrypted, public_key) =
        db::get_session_key_private_key_and_address(&pool, req.session_key_id).await?;

    let encrypted = encrypted.ok_or_else(|| {
        ApiError::Validation("Session key has no encrypted private key".to_string())
    })?;

    let private_key_bytes = crate::onchain_tx::decrypt_session_key(&encrypted)?;

    tracing::info!(
        session_key_id = %req.session_key_id,
        session_key_address = %public_key,
        "Approving CTF exchanges for session key"
    );

    // 2. Ensure session key has gas (auto-drip from gas tank if needed)
    crate::onchain_tx::ensure_gas(&public_key).await?;

    // 3. Submit approve transactions
    let tx_hashes = crate::onchain_tx::approve_exchanges(&private_key_bytes).await?;

    tracing::info!(
        session_key_id = %req.session_key_id,
        tx_count = tx_hashes.len(),
        "CTF exchange approvals submitted"
    );

    Ok(Json(ApproveSessionKeyResponse {
        session_key_address: public_key,
        tx_hashes,
        message: "USDC.e approval transactions submitted for CTF Exchange and NegRisk CTF Exchange".to_string(),
    }))
}

/// Withdraw USDC.e from a session key back to a destination address (e.g., Safe).
///
/// If no amount is specified, withdraws the entire USDC.e balance.
pub async fn withdraw_session_key_funds(
    State(pool): State<PgPool>,
    Json(req): Json<WithdrawSessionKeyRequest>,
) -> Result<Json<WithdrawSessionKeyResponse>> {
    // Validate destination address
    contracts::normalize_address(&req.destination)
        .map_err(|e| ApiError::Validation(format!("Invalid destination address: {}", e)))?;

    // 1. Get session key private key and address
    let (encrypted, public_key) =
        db::get_session_key_private_key_and_address(&pool, req.session_key_id).await?;

    let encrypted = encrypted.ok_or_else(|| {
        ApiError::Validation("Session key has no encrypted private key".to_string())
    })?;

    let private_key_bytes = crate::onchain_tx::decrypt_session_key(&encrypted)?;

    // 2. Determine amount
    let amount: u128 = if let Some(ref amt_str) = req.amount {
        amt_str
            .parse::<u128>()
            .map_err(|_| ApiError::Validation("Invalid amount".to_string()))?
    } else {
        // Withdraw entire balance
        crate::onchain_tx::get_usdc_balance(&public_key).await?
    };

    if amount == 0 {
        return Err(ApiError::Validation("Nothing to withdraw (balance is 0)".to_string()));
    }

    tracing::info!(
        session_key_id = %req.session_key_id,
        session_key_address = %public_key,
        destination = %req.destination,
        amount = amount,
        "Withdrawing USDC.e from session key"
    );

    // 3. Ensure session key has gas (auto-drip from gas tank if needed)
    crate::onchain_tx::ensure_gas(&public_key).await?;

    // 4. Submit transfer transaction
    let tx_hash = crate::onchain_tx::transfer_usdc(&private_key_bytes, &req.destination, amount).await?;

    Ok(Json(WithdrawSessionKeyResponse {
        tx_hash,
        amount: amount.to_string(),
        message: format!("USDC.e transfer submitted to {}", req.destination),
    }))
}

/// Get full portfolio data for a copy relationship's dashboard.
/// Fetches live positions from Polymarket Data API + orders from DB.
pub async fn get_portfolio(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
) -> Result<Json<PortfolioResponse>> {
    // 1. Get relationship to verify it exists and get allocation
    let relationship = db::get_relationship(&pool, relationship_id).await?;
    let allocation_f64 = relationship.allocation_usdc.to_f64().unwrap_or(0.0);

    // 2. Get session key address
    let session_key_address = db::get_session_key_address(&pool, relationship_id).await?;

    // 3. Fetch positions from Polymarket Data API (if we have a session key)
    let positions = if let Some(ref addr) = session_key_address {
        let client = PolymarketClient::new();
        match client.get_positions(addr).await {
            Ok(records) => records
                .into_iter()
                .filter(|r| r.size.unwrap_or(0.0) > 0.001)
                .map(|r| PortfolioPosition {
                    asset: r.asset.unwrap_or_default(),
                    condition_id: r.condition_id.unwrap_or_default(),
                    title: r.title.unwrap_or_else(|| "Unknown market".to_string()),
                    outcome: r.outcome.unwrap_or_else(|| "—".to_string()),
                    outcome_index: r.outcome_index.unwrap_or(0),
                    size: r.size.unwrap_or(0.0),
                    avg_price: r.avg_price.unwrap_or(0.0),
                    cur_price: r.cur_price.unwrap_or(0.0),
                    current_value: r.current_value.unwrap_or(0.0),
                    initial_value: r.initial_value.unwrap_or(0.0),
                    unrealized_pnl: r.current_value.unwrap_or(0.0) - r.initial_value.unwrap_or(0.0),
                    realized_pnl: r.realized_pnl.unwrap_or(0.0),
                    total_pnl: r.total_pnl.unwrap_or(0.0),
                })
                .collect(),
            Err(e) => {
                tracing::warn!(error = %e, "Failed to fetch positions from Polymarket");
                vec![]
            }
        }
    } else {
        vec![]
    };

    // 4. Get orders from DB
    let orders = db::get_portfolio_orders(&pool, relationship_id, 50).await?;
    let fee_summary = db::get_fee_summary(&pool, relationship_id).await?;

    // 5. Compute summary
    let total_value: f64 = positions.iter().map(|p| p.current_value).sum();
    let total_unrealized: f64 = positions.iter().map(|p| p.unrealized_pnl).sum();
    let total_realized: f64 = positions.iter().map(|p| p.realized_pnl).sum();
    let total_pnl: f64 = positions.iter().map(|p| p.total_pnl).sum();

    let summary = PortfolioSummary {
        total_value,
        total_unrealized_pnl: total_unrealized,
        total_realized_pnl: total_realized,
        total_pnl,
        position_count: positions.len(),
        allocation_usdc: allocation_f64,
        accrued_fees_usdc: fee_summary.accrued_usdc,
        collected_fees_usdc: fee_summary.collected_usdc,
        unsettled_fees_usdc: fee_summary.unsettled_usdc,
    };

    Ok(Json(PortfolioResponse {
        session_key_address,
        positions,
        orders,
        summary,
    }))
}

/// Get portfolio equity history for charting.
pub async fn get_portfolio_history(
    State(pool): State<PgPool>,
    Path(relationship_id): Path<Uuid>,
    Query(params): Query<crate::types::PortfolioHistoryQuery>,
) -> Result<Json<crate::types::PortfolioHistoryResponse>> {
    let period = params.period.unwrap_or_else(|| "1W".to_string());

    let since = match period.as_str() {
        "1H" => Utc::now() - Duration::hours(1),
        "1D" => Utc::now() - Duration::days(1),
        "1W" => Utc::now() - Duration::weeks(1),
        "1M" => Utc::now() - Duration::days(30),
        "6M" => Utc::now() - Duration::days(180),
        "1Y" => Utc::now() - Duration::days(365),
        "ALL" => Utc::now() - Duration::days(3650), // ~10 years
        _ => Utc::now() - Duration::weeks(1),
    };

    let (allocation, raw_points) = db::get_portfolio_history(&pool, relationship_id, since).await?;

    let points: Vec<crate::types::PortfolioHistoryPoint> = raw_points
        .into_iter()
        .map(|(ts, value, pnl)| crate::types::PortfolioHistoryPoint {
            timestamp: ts,
            value,
            pnl,
        })
        .collect();

    Ok(Json(crate::types::PortfolioHistoryResponse {
        points,
        allocation_usdc: allocation,
        period,
    }))
}

#[cfg(test)]
mod portfolio_tests {
    use crate::types::PortfolioPosition;

    fn make_position(size: f64, cur_price: f64, avg_price: f64, realized: f64) -> PortfolioPosition {
        let current_value = size * cur_price;
        let initial_value = size * avg_price;
        PortfolioPosition {
            asset: "token1".to_string(),
            condition_id: "0xcond".to_string(),
            title: "Test market".to_string(),
            outcome: "Yes".to_string(),
            outcome_index: 0,
            size,
            avg_price,
            cur_price,
            current_value,
            initial_value,
            unrealized_pnl: current_value - initial_value,
            realized_pnl: realized,
            total_pnl: (current_value - initial_value) + realized,
        }
    }

    #[test]
    fn test_summary_aggregation() {
        let positions = vec![
            make_position(100.0, 0.80, 0.70, 10.0), // cv=80, iv=70, unreal=10, total=20
            make_position(200.0, 0.50, 0.60, 5.0),  // cv=100, iv=120, unreal=-20, total=-15
        ];

        let total_value: f64 = positions.iter().map(|p| p.current_value).sum();
        let total_unrealized: f64 = positions.iter().map(|p| p.unrealized_pnl).sum();
        let total_realized: f64 = positions.iter().map(|p| p.realized_pnl).sum();
        let total_pnl: f64 = positions.iter().map(|p| p.total_pnl).sum();

        assert!((total_value - 180.0).abs() < 0.001);
        assert!((total_unrealized - (-10.0)).abs() < 0.001);
        assert!((total_realized - 15.0).abs() < 0.001);
        assert!((total_pnl - 5.0).abs() < 0.001);
        assert_eq!(positions.len(), 2);
    }

    #[test]
    fn test_empty_positions_summary() {
        let positions: Vec<PortfolioPosition> = vec![];
        let total_value: f64 = positions.iter().map(|p| p.current_value).sum();
        let total_pnl: f64 = positions.iter().map(|p| p.total_pnl).sum();
        assert_eq!(total_value, 0.0);
        assert_eq!(total_pnl, 0.0);
        assert_eq!(positions.len(), 0);
    }
}
