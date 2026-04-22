//! Database operations for the API service.

use chrono::Utc;
use rust_decimal::Decimal;
use sqlx::{PgPool, Row};
use std::str::FromStr;
use uuid::Uuid;

use crate::error::{ApiError, Result};
use crate::types::{
    LeaderDeltaResponse, LeaderResponse, OrderSummary, PlanSummary, RelationshipDetail,
    RelationshipListItem, RelationshipStatusResponse, FeeSummary,
};

/// Get all active leaders.
pub async fn get_leaders(pool: &PgPool) -> Result<Vec<LeaderResponse>> {
    get_leaders_inner(pool, true).await
}

/// Get all leaders (optionally only active). Used by admin mock dropdown so any leader can be selected.
pub async fn get_all_leaders(pool: &PgPool) -> Result<Vec<LeaderResponse>> {
    get_leaders_inner(pool, false).await
}

async fn get_leaders_inner(pool: &PgPool, active_only: bool) -> Result<Vec<LeaderResponse>> {
    let rows = sqlx::query(
        if active_only {
            r#"
            SELECT id, display_name, leader_proxy_addr, is_active
            FROM leaders WHERE is_active = true ORDER BY created_at DESC
            "#
        } else {
            r#"
            SELECT id, display_name, leader_proxy_addr, is_active
            FROM leaders ORDER BY created_at DESC
            "#
        },
    )
    .fetch_all(pool)
    .await?;

    let leaders = rows
        .into_iter()
        .map(|row| LeaderResponse {
            id: row.get("id"),
            display_name: row.get("display_name"),
            leader_proxy_addr: row.get("leader_proxy_addr"),
            is_active: row.get("is_active"),
        })
        .collect();

    Ok(leaders)
}

/// Get or create a leader by proxy address.
/// If no leader exists with this address, inserts one (source = 'onchain', is_active = true).
pub async fn get_or_create_leader_by_proxy_addr(
    pool: &PgPool,
    leader_proxy_addr: &str,
) -> Result<LeaderResponse> {
    let addr = leader_proxy_addr.trim();
    if addr.is_empty() {
        return Err(ApiError::Validation(
            "leader_proxy_addr is required".to_string(),
        ));
    }

    // Try existing
    let row = sqlx::query(
        r#"
        SELECT id, display_name, leader_proxy_addr, is_active
        FROM leaders
        WHERE leader_proxy_addr = $1
        "#,
    )
    .bind(addr)
    .fetch_optional(pool)
    .await?;

    if let Some(row) = row {
        return Ok(LeaderResponse {
            id: row.get("id"),
            display_name: row.get("display_name"),
            leader_proxy_addr: row.get("leader_proxy_addr"),
            is_active: row.get("is_active"),
        });
    }

    // Insert new leader
    let row = sqlx::query(
        r#"
        INSERT INTO leaders (leader_proxy_addr, source, is_active)
        VALUES ($1, 'onchain', true)
        RETURNING id, display_name, leader_proxy_addr, is_active
        "#,
    )
    .bind(addr)
    .fetch_one(pool)
    .await?;

    Ok(LeaderResponse {
        id: row.get("id"),
        display_name: row.get("display_name"),
        leader_proxy_addr: row.get("leader_proxy_addr"),
        is_active: row.get("is_active"),
    })
}

/// Get a single leader by ID.
pub async fn get_leader_by_id(pool: &PgPool, leader_id: Uuid) -> Result<LeaderResponse> {
    let row = sqlx::query(
        r#"
        SELECT
            id,
            display_name,
            leader_proxy_addr,
            is_active
        FROM leaders
        WHERE id = $1
        "#,
    )
    .bind(leader_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| ApiError::NotFound(format!("Leader {} not found", leader_id)))?;

    Ok(LeaderResponse {
        id: row.get("id"),
        display_name: row.get("display_name"),
        leader_proxy_addr: row.get("leader_proxy_addr"),
        is_active: row.get("is_active"),
    })
}

/// Get or create a user by email.
pub async fn get_user_or_create(pool: &PgPool, email: &str) -> Result<Uuid> {
    // Try to get existing user
    let row = sqlx::query(
        r#"
        SELECT id
        FROM users
        WHERE email = $1
        "#,
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;

    if let Some(row) = row {
        return Ok(row.get("id"));
    }

    // Create new user
    let row = sqlx::query(
        r#"
        INSERT INTO users (email)
        VALUES ($1)
        RETURNING id
        "#,
    )
    .bind(email)
    .fetch_one(pool)
    .await?;

    Ok(row.get("id"))
}

/// Check if a wallet exists by address (returns true if found, false otherwise).
pub async fn wallet_exists(pool: &PgPool, wallet_address: &str) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT id
        FROM wallets
        WHERE chain = 'polygon' AND wallet_address = $1
        "#,
    )
    .bind(wallet_address.to_lowercase())
    .fetch_optional(pool)
    .await?;

    Ok(row.is_some())
}

/// Get wallet ID by address (returns error if not found).
pub async fn get_wallet_by_address(
    pool: &PgPool,
    wallet_address: &str,
) -> Result<Uuid> {
    let row = sqlx::query(
        r#"
        SELECT id
        FROM wallets
        WHERE chain = 'polygon' AND wallet_address = $1
        "#,
    )
    .bind(wallet_address.to_lowercase())
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!(
            "Wallet not found for address: {}",
            wallet_address
        ))
    })?;

    Ok(row.get("id"))
}

/// Get or create a wallet by address.
pub async fn get_wallet_or_create(
    pool: &PgPool,
    user_id: Uuid,
    wallet_address: &str,
    wallet_kind: &str,
) -> Result<Uuid> {
    // Try to get existing wallet
    let row = sqlx::query(
        r#"
        SELECT id
        FROM wallets
        WHERE chain = 'polygon' AND wallet_address = $1
        "#,
    )
    .bind(wallet_address.to_lowercase())
    .fetch_optional(pool)
    .await?;

    if let Some(row) = row {
        return Ok(row.get("id"));
    }

    // Create new wallet
    let row = sqlx::query(
        r#"
        INSERT INTO wallets (user_id, chain, wallet_address, wallet_kind)
        VALUES ($1, 'polygon', $2, $3)
        RETURNING id
        "#,
    )
    .bind(user_id)
    .bind(wallet_address.to_lowercase())
    .bind(wallet_kind)
    .fetch_one(pool)
    .await?;

    Ok(row.get("id"))
}

/// Create a copy relationship.
pub async fn create_relationship(
    pool: &PgPool,
    follower_user_id: Uuid,
    follower_wallet_id: Uuid,
    leader_id: Uuid,
    allocation_usdc: Decimal,
    leader_reference_usdc: Option<Decimal>,
    max_per_market_usdc: Decimal,
    max_total_exposure_usdc: Decimal,
    max_daily_loss_usdc: Decimal,
    max_slippage_bps: i32,
    min_liquidity_usdc: Decimal,
    auth_strategy: &str,
    session_key_required: bool,
) -> Result<Uuid> {
    // Check if relationship already exists
    let existing = sqlx::query(
        r#"
        SELECT id
        FROM copy_relationships
        WHERE follower_wallet_id = $1 AND leader_id = $2
        "#,
    )
    .bind(follower_wallet_id)
    .bind(leader_id)
    .fetch_optional(pool)
    .await?;

    if existing.is_some() {
        return Err(ApiError::Conflict(
            "A relationship already exists for this follower and leader".to_string(),
        ));
    }

    // Verify leader exists
    let leader_exists = sqlx::query(
        r#"
        SELECT id
        FROM leaders
        WHERE id = $1 AND is_active = true
        "#,
    )
    .bind(leader_id)
    .fetch_optional(pool)
    .await?;

    if leader_exists.is_none() {
        return Err(ApiError::NotFound(format!("Leader {} not found or inactive", leader_id)));
    }

    // Insert relationship
    // Convert Decimal to string for SQL binding
    let row = sqlx::query(
        r#"
        INSERT INTO copy_relationships (
            follower_user_id,
            follower_wallet_id,
            leader_id,
            status,
            allocation_usdc,
            leader_reference_usdc,
            scale_mode,
            max_per_market_usdc,
            max_total_exposure_usdc,
            max_daily_loss_usdc,
            max_slippage_bps,
            min_liquidity_usdc,
            auth_strategy,
            session_key_required
        )
        VALUES ($1, $2, $3, 'PAUSED', $4::numeric, $5::numeric, 'proportional', $6::numeric, $7::numeric, $8::numeric, $9, $10::numeric, $11, $12)
        RETURNING id
        "#,
    )
    .bind(follower_user_id)
    .bind(follower_wallet_id)
    .bind(leader_id)
    .bind(allocation_usdc.to_string())
    .bind(leader_reference_usdc.map(|d| d.to_string()))
    .bind(max_per_market_usdc.to_string())
    .bind(max_total_exposure_usdc.to_string())
    .bind(max_daily_loss_usdc.to_string())
    .bind(max_slippage_bps)
    .bind(min_liquidity_usdc.to_string())
    .bind(auth_strategy)
    .bind(session_key_required)
    .fetch_one(pool)
    .await?;

    Ok(row.get("id"))
}

/// Get a relationship by ID.
pub async fn get_relationship(pool: &PgPool, relationship_id: Uuid) -> Result<RelationshipDetail> {
    let row = sqlx::query(
        r#"
        SELECT
            id,
            follower_user_id,
            follower_wallet_id,
            leader_id,
            status::text as status,
            allocation_usdc::text as allocation_usdc,
            leader_reference_usdc::text as leader_reference_usdc,
            scale_mode,
            max_per_market_usdc::text as max_per_market_usdc,
            max_total_exposure_usdc::text as max_total_exposure_usdc,
            max_daily_loss_usdc::text as max_daily_loss_usdc,
            max_slippage_bps,
            min_liquidity_usdc::text as min_liquidity_usdc,
            session_key_id,
            session_key_required,
            magic_session_id,
            auth_strategy,
            created_at,
            updated_at
        FROM copy_relationships
        WHERE id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Relationship {} not found", relationship_id))
    })?;

    Ok(RelationshipDetail {
        id: row.get("id"),
        follower_user_id: row.get("follower_user_id"),
        follower_wallet_id: row.get("follower_wallet_id"),
        leader_id: row.get("leader_id"),
        status: row.get("status"),
        allocation_usdc: Decimal::from_str(&row.get::<String, _>("allocation_usdc"))
            .map_err(|e| ApiError::Internal(format!("Invalid allocation_usdc: {}", e)))?,
        leader_reference_usdc: row
            .get::<Option<String>, _>("leader_reference_usdc")
            .and_then(|s| Decimal::from_str(&s).ok()),
        scale_mode: row.get("scale_mode"),
        max_per_market_usdc: Decimal::from_str(&row.get::<String, _>("max_per_market_usdc"))
            .map_err(|e| ApiError::Internal(format!("Invalid max_per_market_usdc: {}", e)))?,
        max_total_exposure_usdc: Decimal::from_str(
            &row.get::<String, _>("max_total_exposure_usdc"),
        )
        .map_err(|e| ApiError::Internal(format!("Invalid max_total_exposure_usdc: {}", e)))?,
        max_daily_loss_usdc: Decimal::from_str(&row.get::<String, _>("max_daily_loss_usdc"))
            .map_err(|e| ApiError::Internal(format!("Invalid max_daily_loss_usdc: {}", e)))?,
        max_slippage_bps: row.get("max_slippage_bps"),
        min_liquidity_usdc: Decimal::from_str(&row.get::<String, _>("min_liquidity_usdc"))
            .map_err(|e| ApiError::Internal(format!("Invalid min_liquidity_usdc: {}", e)))?,
        session_key_id: row.get("session_key_id"),
        session_key_required: row.get("session_key_required"),
        magic_session_id: row.get("magic_session_id"),
        auth_strategy: row.get("auth_strategy"),
        created_at: row.get("created_at"),
        updated_at: row.get("updated_at"),
    })
}

/// List relationships for a follower wallet (by Safe address).
pub async fn list_relationships_by_follower_wallet(
    pool: &PgPool,
    follower_wallet: &str,
) -> Result<Vec<RelationshipListItem>> {
    let Some(wallet_id): Option<Uuid> = sqlx::query_scalar(
        r#"
        SELECT id FROM wallets
        WHERE chain = 'polygon' AND LOWER(wallet_address) = LOWER($1)
        "#,
    )
    .bind(follower_wallet)
    .fetch_optional(pool)
    .await? else {
        return Ok(vec![]);
    };

    let rows = sqlx::query(
        r#"
        SELECT
            cr.id,
            cr.leader_id,
            l.display_name as leader_display_name,
            l.leader_proxy_addr,
            cr.status::text as status,
            cr.allocation_usdc::text as allocation_usdc,
            cr.max_per_market_usdc::text as max_per_market_usdc,
            cr.max_total_exposure_usdc::text as max_total_exposure_usdc,
            cr.max_daily_loss_usdc::text as max_daily_loss_usdc,
            cr.max_slippage_bps,
            cr.session_key_id,
            sk.public_key as session_key_address,
            cr.created_at,
            cr.updated_at
        FROM copy_relationships cr
        JOIN leaders l ON l.id = cr.leader_id
        LEFT JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE cr.follower_wallet_id = $1
        ORDER BY cr.updated_at DESC
        "#,
    )
    .bind(wallet_id)
    .fetch_all(pool)
    .await?;

    let items = rows
        .into_iter()
        .map(|row| {
            let allocation_usdc: String = row.try_get("allocation_usdc").map_err(|e| {
                ApiError::Internal(format!("list_relationships: allocation_usdc: {}", e))
            })?;
            let max_per_market_usdc: String = row.try_get("max_per_market_usdc").map_err(|e| {
                ApiError::Internal(format!("list_relationships: max_per_market_usdc: {}", e))
            })?;
            let max_total_exposure_usdc: String =
                row.try_get("max_total_exposure_usdc").map_err(|e| {
                    ApiError::Internal(format!(
                        "list_relationships: max_total_exposure_usdc: {}",
                        e
                    ))
                })?;
            let max_daily_loss_usdc: String = row.try_get("max_daily_loss_usdc").map_err(|e| {
                ApiError::Internal(format!("list_relationships: max_daily_loss_usdc: {}", e))
            })?;
            Ok(RelationshipListItem {
                id: row.try_get("id").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: id: {}", e))
                })?,
                leader_id: row.try_get("leader_id").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: leader_id: {}", e))
                })?,
                leader_display_name: row.try_get("leader_display_name").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: leader_display_name: {}", e))
                })?,
                leader_proxy_addr: row.try_get("leader_proxy_addr").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: leader_proxy_addr: {}", e))
                })?,
                status: row.try_get("status").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: status: {}", e))
                })?,
                allocation_usdc: Decimal::from_str(&allocation_usdc)
                    .map_err(|e| ApiError::Internal(format!("Invalid allocation_usdc: {}", e)))?,
                max_per_market_usdc: Decimal::from_str(&max_per_market_usdc)
                    .map_err(|e| ApiError::Internal(format!("Invalid max_per_market_usdc: {}", e)))?,
                max_total_exposure_usdc: Decimal::from_str(&max_total_exposure_usdc).map_err(
                    |e| ApiError::Internal(format!("Invalid max_total_exposure_usdc: {}", e)),
                )?,
                max_daily_loss_usdc: Decimal::from_str(&max_daily_loss_usdc)
                    .map_err(|e| ApiError::Internal(format!("Invalid max_daily_loss_usdc: {}", e)))?,
                max_slippage_bps: row.try_get("max_slippage_bps").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: max_slippage_bps: {}", e))
                })?,
                session_key_id: row.try_get("session_key_id").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: session_key_id: {}", e))
                })?,
                session_key_address: row.try_get("session_key_address").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: session_key_address: {}", e))
                })?,
                created_at: row.try_get("created_at").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: created_at: {}", e))
                })?,
                updated_at: row.try_get("updated_at").map_err(|e| {
                    ApiError::Internal(format!("list_relationships: updated_at: {}", e))
                })?,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(items)
}

/// Debug: Fix a relationship by linking it to a specific magic_session.
pub async fn debug_fix_relationship_magic_session(
    pool: &PgPool,
    relationship_id: Uuid,
    magic_session_id: Uuid,
) -> Result<()> {
    let result = sqlx::query(
        r#"
        UPDATE copy_relationships
        SET magic_session_id = $1,
            auth_strategy = 'magic_safe'
        WHERE id = $2
        "#,
    )
    .bind(magic_session_id)
    .bind(relationship_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Relationship {} not found",
            relationship_id
        )));
    }

    Ok(())
}

/// Debug: List all relationships with magic_session info (for development).
pub async fn list_all_relationships_debug(pool: &PgPool) -> Result<Vec<serde_json::Value>> {
    // First get all relationships with their magic_sessions
    let rel_rows = sqlx::query(
        r#"
        SELECT
            cr.id as relationship_id,
            cr.status::text as status,
            cr.magic_session_id,
            ms.magic_eoa_address,
            ms.safe_proxy_address,
            LEFT(ms.clob_api_key, 8) as api_key_prefix,
            cr.created_at
        FROM copy_relationships cr
        LEFT JOIN magic_sessions ms ON ms.id = cr.magic_session_id
        ORDER BY cr.created_at DESC
        LIMIT 20
        "#,
    )
    .fetch_all(pool)
    .await?;

    let relationships: Vec<serde_json::Value> = rel_rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "type": "relationship",
                "relationship_id": row.get::<Uuid, _>("relationship_id").to_string(),
                "status": row.get::<String, _>("status"),
                "magic_session_id": row.get::<Option<Uuid>, _>("magic_session_id").map(|u| u.to_string()),
                "magic_eoa_address": row.get::<Option<String>, _>("magic_eoa_address"),
                "safe_proxy_address": row.get::<Option<String>, _>("safe_proxy_address"),
                "api_key_prefix": row.get::<Option<String>, _>("api_key_prefix"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at").to_rfc3339(),
            })
        })
        .collect();

    // Also get all magic_sessions (even unlinked ones)
    let session_rows = sqlx::query(
        r#"
        SELECT
            ms.id,
            ms.magic_eoa_address,
            ms.safe_proxy_address,
            LEFT(ms.clob_api_key, 8) as api_key_prefix,
            ms.created_at
        FROM magic_sessions ms
        WHERE ms.revoked_at IS NULL
        ORDER BY ms.created_at DESC
        LIMIT 10
        "#,
    )
    .fetch_all(pool)
    .await?;

    let sessions: Vec<serde_json::Value> = session_rows
        .into_iter()
        .map(|row| {
            serde_json::json!({
                "type": "magic_session",
                "session_id": row.get::<Uuid, _>("id").to_string(),
                "magic_eoa_address": row.get::<String, _>("magic_eoa_address"),
                "safe_proxy_address": row.get::<String, _>("safe_proxy_address"),
                "api_key_prefix": row.get::<Option<String>, _>("api_key_prefix"),
                "created_at": row.get::<chrono::DateTime<chrono::Utc>, _>("created_at").to_rfc3339(),
            })
        })
        .collect();

    // Combine both
    let mut result = relationships;
    result.extend(sessions);
    Ok(result)
}

/// Update relationship editable fields (allocation and risk limits).
pub async fn update_relationship(
    pool: &PgPool,
    relationship_id: Uuid,
    allocation_usdc: Option<Decimal>,
    max_per_market_usdc: Option<Decimal>,
    max_total_exposure_usdc: Option<Decimal>,
    max_daily_loss_usdc: Option<Decimal>,
    max_slippage_bps: Option<i32>,
) -> Result<RelationshipDetail> {
    // Build dynamic update: only set provided fields
    let rel = get_relationship(pool, relationship_id).await?;
    let allocation = allocation_usdc.unwrap_or(rel.allocation_usdc);
    let max_per_market = max_per_market_usdc.unwrap_or(rel.max_per_market_usdc);
    let max_total = max_total_exposure_usdc.unwrap_or(rel.max_total_exposure_usdc);
    let max_daily = max_daily_loss_usdc.unwrap_or(rel.max_daily_loss_usdc);
    let slippage = max_slippage_bps.unwrap_or(rel.max_slippage_bps);

    if allocation <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "allocation_usdc must be greater than zero".to_string(),
        ));
    }
    if max_per_market <= Decimal::ZERO || max_total <= Decimal::ZERO || max_daily <= Decimal::ZERO {
        return Err(ApiError::Validation(
            "risk limits must be greater than zero".to_string(),
        ));
    }

    sqlx::query(
        r#"
        UPDATE copy_relationships
        SET allocation_usdc = $1::numeric,
            max_per_market_usdc = $2::numeric,
            max_total_exposure_usdc = $3::numeric,
            max_daily_loss_usdc = $4::numeric,
            max_slippage_bps = $5,
            updated_at = now()
        WHERE id = $6
        "#,
    )
    .bind(allocation.to_string())
    .bind(max_per_market.to_string())
    .bind(max_total.to_string())
    .bind(max_daily.to_string())
    .bind(slippage)
    .bind(relationship_id)
    .execute(pool)
    .await?;

    get_relationship(pool, relationship_id).await
}

/// Update relationship status.
pub async fn update_relationship_status(
    pool: &PgPool,
    relationship_id: Uuid,
    status: &str,
) -> Result<()> {
    let result = sqlx::query(
        r#"
        UPDATE copy_relationships
        SET status = $1::relationship_status
        WHERE id = $2
        "#,
    )
    .bind(status)
    .bind(relationship_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Relationship {} not found",
            relationship_id
        )));
    }

    Ok(())
}

/// Delete a copy relationship (caller must verify ownership first).
pub async fn delete_relationship(pool: &PgPool, relationship_id: Uuid) -> Result<()> {
    let result = sqlx::query(
        r#"
        DELETE FROM copy_relationships
        WHERE id = $1
        "#,
    )
    .bind(relationship_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Relationship {} not found",
            relationship_id
        )));
    }

    Ok(())
}

/// Link a session key to a relationship.
pub async fn link_session_key_to_relationship(
    pool: &PgPool,
    relationship_id: Uuid,
    session_key_id: Uuid,
) -> Result<()> {
    let result = sqlx::query(
        r#"
        UPDATE copy_relationships
        SET session_key_id = $1,
            auth_strategy = 'session_key',
            session_key_required = true
        WHERE id = $2
        "#,
    )
    .bind(session_key_id)
    .bind(relationship_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Relationship {} not found",
            relationship_id
        )));
    }

    Ok(())
}

/// Link a Magic Safe session to a relationship.
pub async fn link_magic_session_to_relationship(
    pool: &PgPool,
    relationship_id: Uuid,
    magic_session_id: Uuid,
) -> Result<()> {
    let result = sqlx::query(
        r#"
        UPDATE copy_relationships
        SET magic_session_id = $1,
            auth_strategy = 'magic_safe'
        WHERE id = $2
        "#,
    )
    .bind(magic_session_id)
    .bind(relationship_id)
    .execute(pool)
    .await?;

    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Relationship {} not found",
            relationship_id
        )));
    }

    Ok(())
}

/// Create a session key.
pub async fn create_session_key(
    pool: &PgPool,
    follower_wallet_id: Uuid,
    public_key: String,
    key_handle: String,
    policy_hash: String,
    valid_until: chrono::DateTime<Utc>,
    private_key_encrypted: Option<String>,
    policy_snapshot: Option<serde_json::Value>,
) -> Result<Uuid> {
    let row = sqlx::query(
        r#"
        INSERT INTO session_keys (
            follower_wallet_id,
            public_key,
            key_handle,
            valid_from,
            valid_until,
            policy_hash,
            private_key_encrypted,
            policy_snapshot
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        RETURNING id
        "#,
    )
    .bind(follower_wallet_id)
    .bind(public_key)
    .bind(key_handle)
    .bind(Utc::now())
    .bind(valid_until)
    .bind(policy_hash)
    .bind(private_key_encrypted)
    .bind(policy_snapshot)
    .fetch_one(pool)
    .await?;

    Ok(row.get("id"))
}

/// Store CLOB API credentials on a session key.
pub async fn update_session_key_clob_credentials(
    pool: &PgPool,
    session_key_id: Uuid,
    clob_api_key: &str,
    clob_api_secret: &str,
    clob_api_passphrase: &str,
) -> Result<()> {
    sqlx::query(
        r#"
        UPDATE session_keys
        SET clob_api_key = $1,
            clob_api_secret = $2,
            clob_api_passphrase = $3
        WHERE id = $4
        "#,
    )
    .bind(clob_api_key)
    .bind(clob_api_secret)
    .bind(clob_api_passphrase)
    .bind(session_key_id)
    .execute(pool)
    .await?;

    Ok(())
}

/// Get a session key's encrypted private key and public key (Ethereum address).
pub async fn get_session_key_private_key_and_address(
    pool: &PgPool,
    session_key_id: Uuid,
) -> Result<(Option<String>, String)> {
    let row = sqlx::query(
        r#"
        SELECT private_key_encrypted, public_key
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(session_key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| crate::error::ApiError::NotFound(
        format!("Session key {} not found", session_key_id),
    ))?;

    let encrypted: Option<String> = row.get("private_key_encrypted");
    let public_key: String = row.get("public_key");
    Ok((encrypted, public_key))
}

/// Get relationship ID linked to a session key (if any).
pub async fn get_relationship_id_for_session_key(
    pool: &PgPool,
    session_key_id: Uuid,
) -> Result<Option<Uuid>> {
    let row = sqlx::query(
        r#"
        SELECT id
        FROM copy_relationships
        WHERE session_key_id = $1
        LIMIT 1
        "#,
    )
    .bind(session_key_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|r| r.get("id")))
}

/// Update policy_snapshot and policy_hash for a session key (repair legacy keys).
pub async fn update_session_key_policy_snapshot(
    pool: &PgPool,
    session_key_id: Uuid,
    policy_snapshot: serde_json::Value,
    policy_hash: String,
) -> Result<()> {
    let result = sqlx::query(
        r#"
        UPDATE session_keys
        SET policy_snapshot = $1, policy_hash = $2
        WHERE id = $3
        "#,
    )
    .bind(policy_snapshot)
    .bind(&policy_hash)
    .bind(session_key_id)
    .execute(pool)
    .await?;
    if result.rows_affected() == 0 {
        return Err(ApiError::NotFound(format!(
            "Session key {} not found",
            session_key_id
        )));
    }
    Ok(())
}

/// Create a Magic Safe session.
pub async fn create_magic_session(
    pool: &PgPool,
    follower_wallet_id: Uuid,
    magic_eoa_address: String,
    safe_proxy_address: String,
    clob_api_key: String,
    clob_api_secret: String,
    clob_api_passphrase: String,
) -> Result<Uuid> {
    let row = sqlx::query(
        r#"
        INSERT INTO magic_sessions (
            follower_wallet_id,
            magic_eoa_address,
            safe_proxy_address,
            clob_api_key,
            clob_api_secret,
            clob_api_passphrase
        )
        VALUES ($1, $2, $3, $4, $5, $6)
        RETURNING id
        "#,
    )
    .bind(follower_wallet_id)
    .bind(magic_eoa_address.to_lowercase())
    .bind(safe_proxy_address.to_lowercase())
    .bind(clob_api_key)
    .bind(clob_api_secret)
    .bind(clob_api_passphrase)
    .fetch_one(pool)
    .await?;

    Ok(row.get("id"))
}

/// Check if a Magic Safe session is active (not revoked).
pub async fn is_magic_session_active(pool: &PgPool, magic_session_id: Uuid) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT revoked_at
        FROM magic_sessions
        WHERE id = $1
        "#,
    )
    .bind(magic_session_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Magic session {} not found", magic_session_id))
    })?;

    let revoked_at: Option<chrono::DateTime<Utc>> = row.get("revoked_at");
    Ok(revoked_at.is_none())
}

/// Get the latest active magic_session for a wallet (by wallet_id).
pub async fn get_latest_magic_session_for_wallet(pool: &PgPool, wallet_id: Uuid) -> Result<Option<Uuid>> {
    let row = sqlx::query(
        r#"
        SELECT id
        FROM magic_sessions
        WHERE follower_wallet_id = $1
          AND revoked_at IS NULL
        ORDER BY created_at DESC
        LIMIT 1
        "#,
    )
    .bind(wallet_id)
    .fetch_optional(pool)
    .await?;

    Ok(row.map(|r| r.get("id")))
}

/// Ensure a market row exists (for test orders; satisfies orders.market_id FK).
pub async fn ensure_market(pool: &PgPool, market_id: &str) -> Result<()> {
    sqlx::query(
        r#"
        INSERT INTO markets (id, question, is_active, created_at, updated_at)
        VALUES ($1, 'Test order market', true, NOW(), NOW())
        ON CONFLICT (id) DO NOTHING
        "#,
    )
    .bind(market_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Ensure a market_token row exists (for test orders; satisfies orders.token_id FK).
pub async fn ensure_market_token(
    pool: &PgPool,
    token_id: &str,
    market_id: &str,
) -> Result<()> {
    sqlx::query(
        r#"
        INSERT INTO market_tokens (token_id, market_id, outcome, decimals)
        VALUES ($1, $2, 'OTHER', 6)
        ON CONFLICT (token_id) DO NOTHING
        "#,
    )
    .bind(token_id)
    .bind(market_id)
    .execute(pool)
    .await?;
    Ok(())
}

/// Insert a synthetic rebalance plan for test orders (satisfies orders.plan_id FK).
pub async fn create_test_rebalance_plan(
    pool: &PgPool,
    plan_id: Uuid,
    relationship_id: Uuid,
) -> Result<()> {
    let payload = serde_json::json!({ "test_order": true });
    sqlx::query(
        r#"
        INSERT INTO rebalance_plans (id, relationship_id, reason, payload, created_at)
        VALUES ($1, $2, 'manual_rebalance'::plan_reason, $3, NOW())
        "#,
    )
    .bind(plan_id)
    .bind(relationship_id)
    .bind(&payload)
    .execute(pool)
    .await?;
    Ok(())
}

/// Get relationship status with recent plans and orders.
pub async fn get_relationship_status(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<RelationshipStatusResponse> {
    // Get relationship
    let relationship = get_relationship(pool, relationship_id).await?;

    // Get recent plans (last 10)
    let plan_rows = sqlx::query(
        r#"
        SELECT
            id,
            reason::text as reason,
            created_at
        FROM rebalance_plans
        WHERE relationship_id = $1
        ORDER BY created_at DESC
        LIMIT 10
        "#,
    )
    .bind(relationship_id)
    .fetch_all(pool)
    .await?;

    let recent_plans: Vec<PlanSummary> = plan_rows
        .into_iter()
        .map(|row| PlanSummary {
            id: row.get("id"),
            reason: row.get("reason"),
            created_at: row.get("created_at"),
        })
        .collect();

    // Get recent orders (last 20)
    let order_rows = sqlx::query(
        r#"
        SELECT
            id,
            client_order_id,
            token_id,
            market_id,
            side::text as side,
            size::text as size,
            limit_price::text as limit_price,
            status::text as status,
            created_at,
            updated_at
        FROM orders
        WHERE relationship_id = $1
        ORDER BY created_at DESC
        LIMIT 20
        "#,
    )
    .bind(relationship_id)
    .fetch_all(pool)
    .await?;

    let recent_orders: Vec<OrderSummary> = order_rows
        .into_iter()
        .map(|row| {
            let size_str: String = row.get("size");
            let limit_price_str: String = row.get("limit_price");
            OrderSummary {
                id: row.get("id"),
                client_order_id: row.get("client_order_id"),
                token_id: row.get("token_id"),
                market_id: row.get("market_id"),
                side: row.get("side"),
                size: Decimal::from_str(&size_str)
                    .unwrap_or(Decimal::ZERO),
                limit_price: Decimal::from_str(&limit_price_str)
                    .unwrap_or(Decimal::ZERO),
                status: row.get("status"),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            }
        })
        .collect();

    let fee_summary = get_fee_summary(pool, relationship_id).await?;

    Ok(RelationshipStatusResponse {
        relationship,
        recent_plans,
        recent_orders,
        fee_summary,
    })
}

pub async fn get_fee_summary(pool: &PgPool, relationship_id: Uuid) -> Result<FeeSummary> {
    let row = sqlx::query(
        r#"
        SELECT accrued_usdc::text AS accrued_usdc, collected_usdc::text AS collected_usdc
        FROM fee_balances
        WHERE relationship_id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    if let Some(row) = row {
        let accrued = Decimal::from_str(&row.get::<String, _>("accrued_usdc")).unwrap_or(Decimal::ZERO);
        let collected = Decimal::from_str(&row.get::<String, _>("collected_usdc")).unwrap_or(Decimal::ZERO);
        let unsettled = accrued - collected;
        use rust_decimal::prelude::ToPrimitive;
        Ok(FeeSummary {
            accrued_usdc: accrued.to_f64().unwrap_or(0.0),
            collected_usdc: collected.to_f64().unwrap_or(0.0),
            unsettled_usdc: unsettled.to_f64().unwrap_or(0.0),
        })
    } else {
        Ok(FeeSummary {
            accrued_usdc: 0.0,
            collected_usdc: 0.0,
            unsettled_usdc: 0.0,
        })
    }
}

/// Get risk limits from a relationship for session key policy.
pub async fn get_relationship_risk_limits(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<(Decimal, Decimal, Decimal)> {
    let row = sqlx::query(
        r#"
        SELECT
            max_per_market_usdc::text as max_per_market_usdc,
            max_total_exposure_usdc::text as max_total_exposure_usdc,
            max_daily_loss_usdc::text as max_daily_loss_usdc
        FROM copy_relationships
        WHERE id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Relationship {} not found", relationship_id))
    })?;

    let max_per_market = Decimal::from_str(&row.get::<String, _>("max_per_market_usdc"))
        .map_err(|e| ApiError::Internal(format!("Invalid max_per_market_usdc: {}", e)))?;
    let max_total = Decimal::from_str(&row.get::<String, _>("max_total_exposure_usdc"))
        .map_err(|e| ApiError::Internal(format!("Invalid max_total_exposure_usdc: {}", e)))?;
    let max_daily_loss = Decimal::from_str(&row.get::<String, _>("max_daily_loss_usdc"))
        .map_err(|e| ApiError::Internal(format!("Invalid max_daily_loss_usdc: {}", e)))?;

    Ok((max_per_market, max_total, max_daily_loss))
}

/// Get session key details by ID (public_key, policy_hash).
pub async fn get_session_key_details(
    pool: &PgPool,
    session_key_id: Uuid,
) -> Result<(String, String)> {
    let row = sqlx::query(
        r#"
        SELECT
            public_key,
            policy_hash
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(session_key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Session key {} not found", session_key_id))
    })?;

    let public_key: String = row.get("public_key");
    let policy_hash: String = row.get("policy_hash");

    Ok((public_key, policy_hash))
}

/// Get follower wallet ID for a session key (for ownership checks).
pub async fn get_session_key_follower_wallet_id(
    pool: &PgPool,
    session_key_id: Uuid,
) -> Result<Uuid> {
    let row = sqlx::query(
        r#"
        SELECT follower_wallet_id
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(session_key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Session key {} not found", session_key_id))
    })?;

    Ok(row.get("follower_wallet_id"))
}

/// Get follower wallet address for a session key (for ownership checks).
pub async fn get_wallet_address_for_session_key(
    pool: &PgPool,
    session_key_id: Uuid,
) -> Result<String> {
    let row = sqlx::query(
        r#"
        SELECT w.wallet_address
        FROM session_keys sk
        JOIN wallets w ON w.id = sk.follower_wallet_id
        WHERE sk.id = $1
        "#,
    )
    .bind(session_key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Session key {} not found", session_key_id))
    })?;

    Ok(row.get("wallet_address"))
}

/// Get follower wallet address for a relationship.
pub async fn get_follower_wallet_address_for_relationship(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<String> {
    // For Magic Safe, return Safe proxy address; otherwise return wallet address
    let row = sqlx::query(
        r#"
        SELECT cr.auth_strategy, ms.safe_proxy_address, w.wallet_address
        FROM copy_relationships cr
        LEFT JOIN magic_sessions ms ON ms.id = cr.magic_session_id
        LEFT JOIN wallets w ON w.id = cr.follower_wallet_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Relationship {} not found", relationship_id))
    })?;

    let auth_strategy: Option<String> = row.get("auth_strategy");
    
    // For Magic Safe, use Safe proxy address
    if auth_strategy.as_deref() == Some("magic_safe") {
        let safe_address: Option<String> = row.get("safe_proxy_address");
        if let Some(addr) = safe_address {
            return Ok(addr);
        }
    }

    // Otherwise, use wallet address
    let wallet_addr: String = row.get("wallet_address");
    Ok(wallet_addr)
}

/// Check if a session key is valid (not expired, not revoked).
pub async fn is_session_key_valid(pool: &PgPool, session_key_id: Uuid) -> Result<bool> {
    let row = sqlx::query(
        r#"
        SELECT
            valid_until,
            revoked_at
        FROM session_keys
        WHERE id = $1
        "#,
    )
    .bind(session_key_id)
    .fetch_optional(pool)
    .await?;

    let row = row.ok_or_else(|| {
        ApiError::NotFound(format!("Session key {} not found", session_key_id))
    })?;

    let now = Utc::now();
    let valid_until: chrono::DateTime<Utc> = row.get("valid_until");
    let revoked_at: Option<chrono::DateTime<Utc>> = row.get("revoked_at");

    // Check if revoked
    if let Some(revoked) = revoked_at {
        if now >= revoked {
            return Ok(false);
        }
    }

    // Check if expired
    if now >= valid_until {
        return Ok(false);
    }

    Ok(true)
}

/// Get leader deltas (position changes) for a specific leader.
pub async fn get_leader_deltas(
    pool: &PgPool,
    leader_id: Uuid,
    limit: i64,
) -> Result<Vec<LeaderDeltaResponse>> {
    // First verify leader exists
    let _ = get_leader_by_id(pool, leader_id).await?;

    let rows = sqlx::query(
        r#"
        SELECT
            id,
            leader_id,
            block_number,
            tx_hash,
            log_index,
            payload,
            observed_at
        FROM leader_deltas
        WHERE leader_id = $1
        ORDER BY observed_at DESC
        LIMIT $2
        "#,
    )
    .bind(leader_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    let deltas = rows
        .into_iter()
        .map(|row| LeaderDeltaResponse {
            id: row.get("id"),
            leader_id: row.get("leader_id"),
            block_number: row.get("block_number"),
            tx_hash: row.get("tx_hash"),
            log_index: row.get("log_index"),
            payload: row.get("payload"),
            observed_at: row.get("observed_at"),
        })
        .collect();

    Ok(deltas)
}

/// Get leader delta timestamps only (lightweight, for quality analysis).
pub async fn get_leader_delta_timestamps(
    pool: &PgPool,
    leader_id: Uuid,
) -> Result<Vec<chrono::DateTime<Utc>>> {
    // Verify leader exists first
    let _ = get_leader_by_id(pool, leader_id).await?;

    let rows = sqlx::query(
        r#"
        SELECT observed_at
        FROM leader_deltas
        WHERE leader_id = $1
        ORDER BY observed_at DESC
        LIMIT 500
        "#,
    )
    .bind(leader_id)
    .fetch_all(pool)
    .await?;

    let timestamps = rows
        .into_iter()
        .map(|row| row.get("observed_at"))
        .collect();

    Ok(timestamps)
}

/// Get the session key Ethereum address for a relationship.
/// Returns None if the relationship has no session key.
pub async fn get_session_key_address(
    pool: &PgPool,
    relationship_id: Uuid,
) -> Result<Option<String>> {
    let addr: Option<String> = sqlx::query_scalar(
        r#"
        SELECT sk.public_key
        FROM copy_relationships cr
        JOIN session_keys sk ON sk.id = cr.session_key_id
        WHERE cr.id = $1
        "#,
    )
    .bind(relationship_id)
    .fetch_optional(pool)
    .await?;

    Ok(addr)
}

/// Get recent orders for a relationship, enriched with market question + outcome.
pub async fn get_portfolio_orders(
    pool: &PgPool,
    relationship_id: Uuid,
    limit: i64,
) -> Result<Vec<crate::types::PortfolioOrder>> {
    let rows = sqlx::query(
        r#"
        SELECT
            o.id,
            o.token_id,
            m.question as market_question,
            mt.outcome::text as outcome,
            o.side::text as side,
            o.size,
            o.limit_price,
            o.status::text as status,
            COALESCE(f.total_filled, 0) as filled_size,
            f.avg_price as avg_fill_price,
            o.created_at,
            o.updated_at
        FROM orders o
        LEFT JOIN market_tokens mt ON mt.token_id = o.token_id
        LEFT JOIN markets m ON m.id = mt.market_id
        LEFT JOIN LATERAL (
            SELECT SUM(filled_size) as total_filled,
                   CASE WHEN SUM(filled_size) > 0
                        THEN SUM(filled_size * avg_price) / SUM(filled_size)
                        ELSE NULL END as avg_price
            FROM fills WHERE client_order_id = o.client_order_id
        ) f ON true
        WHERE o.relationship_id = $1
        ORDER BY o.created_at DESC
        LIMIT $2
        "#,
    )
    .bind(relationship_id)
    .bind(limit)
    .fetch_all(pool)
    .await?;

    use rust_decimal::prelude::ToPrimitive;
    let orders = rows
        .into_iter()
        .map(|row| {
            let size: Decimal = row.get("size");
            let limit_price: Decimal = row.get("limit_price");
            let filled_size: Decimal = row.get("filled_size");
            let avg_fill_price: Option<Decimal> = row.get("avg_fill_price");
            crate::types::PortfolioOrder {
                id: row.get("id"),
                token_id: row.get("token_id"),
                market_question: row.get("market_question"),
                outcome: row.get("outcome"),
                side: row.get("side"),
                size: size.to_f64().unwrap_or(0.0),
                limit_price: limit_price.to_f64().unwrap_or(0.0),
                status: row.get("status"),
                filled_size: filled_size.to_f64().unwrap_or(0.0),
                avg_fill_price: avg_fill_price.and_then(|d| d.to_f64()),
                created_at: row.get("created_at"),
                updated_at: row.get("updated_at"),
            }
        })
        .collect();

    Ok(orders)
}

/// Build equity curve from a list of fills (pure computation, no DB).
///
/// Each fill is (side, filled_size, avg_price, fee_paid, fill_time).
/// Returns Vec<(timestamp, cumulative_value, cumulative_pnl)>.
pub fn build_equity_curve(
    allocation: f64,
    since: chrono::DateTime<chrono::Utc>,
    fills: &[(String, f64, f64, f64, chrono::DateTime<chrono::Utc>)],
) -> Vec<(chrono::DateTime<chrono::Utc>, f64, f64)> {
    let mut cumulative_pnl = 0.0_f64;
    let mut points = Vec::with_capacity(fills.len() + 1);

    // Starting point
    points.push((since, allocation, 0.0));

    for (side, filled_size, avg_price, fee, fill_time) in fills {
        let notional = filled_size * avg_price;

        // BUY: cash outflow = notional + fee (position acquired)
        // SELL: cash inflow = notional - fee (position liquidated)
        match side.as_str() {
            "SELL" => cumulative_pnl += notional - fee,
            "BUY" => cumulative_pnl -= notional + fee,
            _ => {}
        }

        points.push((*fill_time, allocation + cumulative_pnl, cumulative_pnl));
    }

    points
}

/// Get portfolio equity history by reconstructing from fills.
///
/// Joins fills → orders (via client_order_id) filtered by relationship_id,
/// then computes a cumulative P&L curve starting from allocation_usdc.
///
/// Returns (allocation_usdc, Vec<(timestamp, cumulative_value, cumulative_pnl)>).
pub async fn get_portfolio_history(
    pool: &PgPool,
    relationship_id: uuid::Uuid,
    since: chrono::DateTime<chrono::Utc>,
) -> Result<(f64, Vec<(chrono::DateTime<chrono::Utc>, f64, f64)>)> {
    // Get allocation
    let rel = get_relationship(pool, relationship_id).await?;
    let allocation = rust_decimal::prelude::ToPrimitive::to_f64(&rel.allocation_usdc).unwrap_or(0.0);

    // Query fills joined through orders for this relationship
    // Cast side enum to text for easy matching
    let rows = sqlx::query(
        r#"
        SELECT
            o.side::text as side,
            CAST(f.filled_size AS float8) as filled_size,
            CAST(f.avg_price AS float8) as avg_price,
            CAST(f.fee_paid AS float8) as fee_paid,
            f.fill_time
        FROM fills f
        JOIN orders o ON f.client_order_id = o.client_order_id
        WHERE o.relationship_id = $1
          AND f.fill_time >= $2
        ORDER BY f.fill_time ASC
        "#,
    )
    .bind(relationship_id)
    .bind(since)
    .fetch_all(pool)
    .await?;

    // Parse rows into fill tuples
    let fills: Vec<(String, f64, f64, f64, chrono::DateTime<chrono::Utc>)> = rows
        .iter()
        .map(|row| {
            (
                row.get::<String, _>("side"),
                row.get::<f64, _>("filled_size"),
                row.get::<f64, _>("avg_price"),
                row.get::<f64, _>("fee_paid"),
                row.get::<chrono::DateTime<chrono::Utc>, _>("fill_time"),
            )
        })
        .collect();

    let points = build_equity_curve(allocation, since, &fills);
    Ok((allocation, points))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: These tests require a database connection.
    // They are marked as #[ignore] by default.
    // Run with: cargo test --package api -- --ignored

    fn get_database_url() -> String {
        dotenv::dotenv().ok();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");

        std::env::var("DATABASE_URL_DIRECT")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL_DIRECT or DATABASE_URL must be set")
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_leader_deltas_nonexistent_leader() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_database_url()).await.unwrap();

        // Use a random UUID that doesn't exist
        let leader_id = Uuid::new_v4();
        let result = get_leader_deltas(&pool, leader_id, 100).await;

        // Should return NotFound error for non-existent leader
        assert!(result.is_err());
        match result {
            Err(ApiError::NotFound(_)) => {}
            _ => panic!("Expected NotFound error"),
        }
    }

    #[tokio::test]
    #[ignore]
    async fn test_get_leaders() {
        dotenv::dotenv().ok();
        let pool = PgPool::connect(&get_database_url()).await.unwrap();

        // Should return a list (possibly empty) without error
        let leaders = get_leaders(&pool).await.unwrap();
        // We can't assert the exact count, just that it succeeds
        assert!(leaders.iter().all(|l| l.is_active));
    }

    #[test]
    fn test_equity_curve_empty_fills() {
        let now = chrono::Utc::now();
        let allocation = 1000.0;
        let fills = vec![];

        let points = build_equity_curve(allocation, now, &fills);
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].1, 1000.0); // value = allocation
        assert_eq!(points[0].2, 0.0);    // pnl = 0
    }

    #[test]
    fn test_equity_curve_buy_then_sell() {
        let now = chrono::Utc::now();
        let allocation = 1000.0;
        let t1 = now + chrono::Duration::minutes(1);
        let t2 = now + chrono::Duration::minutes(5);

        let fills = vec![
            // BUY 100 shares at $0.50, fee $1
            ("BUY".to_string(), 100.0, 0.50, 1.0, t1),
            // SELL 100 shares at $0.70, fee $1
            ("SELL".to_string(), 100.0, 0.70, 1.0, t2),
        ];

        let points = build_equity_curve(allocation, now, &fills);
        assert_eq!(points.len(), 3);

        // After BUY: pnl = -(100*0.50 + 1) = -51
        assert!((points[1].2 - (-51.0)).abs() < 0.001);
        assert!((points[1].1 - (1000.0 - 51.0)).abs() < 0.001);

        // After SELL: pnl = -51 + (100*0.70 - 1) = -51 + 69 = 18
        assert!((points[2].2 - 18.0).abs() < 0.001);
        assert!((points[2].1 - 1018.0).abs() < 0.001);
    }

    #[test]
    fn test_equity_curve_multiple_buys() {
        let now = chrono::Utc::now();
        let allocation = 500.0;
        let t1 = now + chrono::Duration::seconds(10);
        let t2 = now + chrono::Duration::seconds(20);

        let fills = vec![
            ("BUY".to_string(), 50.0, 0.40, 0.5, t1),
            ("BUY".to_string(), 30.0, 0.45, 0.3, t2),
        ];

        let points = build_equity_curve(allocation, now, &fills);
        assert_eq!(points.len(), 3);

        // After first BUY: pnl = -(50*0.40 + 0.5) = -20.5
        assert!((points[1].2 - (-20.5)).abs() < 0.001);

        // After second BUY: pnl = -20.5 - (30*0.45 + 0.3) = -20.5 - 13.8 = -34.3
        assert!((points[2].2 - (-34.3)).abs() < 0.001);
    }

    #[test]
    fn test_equity_curve_preserves_timestamps() {
        let now = chrono::Utc::now();
        let t1 = now + chrono::Duration::hours(1);
        let t2 = now + chrono::Duration::hours(2);

        let fills = vec![
            ("BUY".to_string(), 10.0, 0.50, 0.0, t1),
            ("SELL".to_string(), 10.0, 0.60, 0.0, t2),
        ];

        let points = build_equity_curve(100.0, now, &fills);
        assert_eq!(points[0].0, now);
        assert_eq!(points[1].0, t1);
        assert_eq!(points[2].0, t2);
    }
}
