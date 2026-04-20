use axum::extract::{Query, State};
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tracing::info;

use crate::error::ApiError;
use crate::leaderboard_db;
use crate::leaderboard_fetcher::{self, LeaderboardConfig};

#[derive(Debug, Deserialize)]
pub struct LeaderboardQuery {
    pub category: Option<String>,
    pub min_pnl: Option<f64>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

#[derive(Debug, Serialize)]
pub struct TraderProfileResponse {
    pub id: String,
    pub proxy_wallet: String,
    pub username: Option<String>,
    pub profile_image: Option<String>,
    pub x_username: Option<String>,
    pub leaderboard_rank: Option<i32>,
    pub category: String,
    pub total_pnl: f64,
    pub total_volume: f64,
    pub roi: Option<f64>,
    pub win_rate: Option<f64>,
    pub sharpe_ratio: Option<f64>,
    pub sortino_ratio: Option<f64>,
    pub max_drawdown: Option<f64>,
    pub copy_score: Option<f64>,
    pub trade_count: Option<i32>,
    pub avg_trade_size: Option<f64>,
    pub last_trade_at: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Serialize)]
pub struct LeaderboardResponse {
    pub traders: Vec<TraderProfileResponse>,
    pub total: i64,
}

fn decimal_to_f64(d: Option<Decimal>) -> Option<f64> {
    d.and_then(|v| v.to_string().parse::<f64>().ok())
}

/// GET /leaderboard?category=SPORTS&min_pnl=1000&limit=50&offset=0
pub async fn get_leaderboard(
    State(pool): State<PgPool>,
    Query(params): Query<LeaderboardQuery>,
) -> Result<Json<LeaderboardResponse>, ApiError> {
    let limit = params.limit.unwrap_or(50).min(100);
    let offset = params.offset.unwrap_or(0);
    let min_pnl = params.min_pnl.map(|v| Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO));
    let category = params.category.as_deref();

    let traders = leaderboard_db::get_trader_profiles(
        &pool,
        category,
        min_pnl,
        true, // active_only
        limit,
        offset,
    )
    .await
    .map_err(|e| ApiError::Internal(format!("DB error: {}", e)))?;

    let total = leaderboard_db::get_trader_profile_count(&pool, category, true)
        .await
        .map_err(|e| ApiError::Internal(format!("DB error: {}", e)))?;

    let traders: Vec<TraderProfileResponse> = traders
        .into_iter()
        .map(|t| TraderProfileResponse {
            id: t.id.to_string(),
            proxy_wallet: t.proxy_wallet,
            username: t.username,
            profile_image: t.profile_image,
            x_username: t.x_username,
            leaderboard_rank: t.leaderboard_rank,
            category: t.category,
            total_pnl: t.total_pnl.to_string().parse().unwrap_or(0.0),
            total_volume: t.total_volume.to_string().parse().unwrap_or(0.0),
            roi: decimal_to_f64(t.roi),
            win_rate: decimal_to_f64(t.win_rate),
            sharpe_ratio: decimal_to_f64(t.sharpe_ratio),
            sortino_ratio: decimal_to_f64(t.sortino_ratio),
            max_drawdown: decimal_to_f64(t.max_drawdown),
            copy_score: decimal_to_f64(t.copy_score),
            trade_count: t.trade_count,
            avg_trade_size: decimal_to_f64(t.avg_trade_size),
            last_trade_at: t.last_trade_at.map(|dt| dt.to_rfc3339()),
            is_active: t.is_active,
        })
        .collect();

    Ok(Json(LeaderboardResponse { traders, total }))
}

/// POST /leaderboard/sync - Trigger a leaderboard sync (fetch + enrich)
pub async fn sync_leaderboard(
    State(pool): State<PgPool>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let api_key = std::env::var("POLYVISION_API_KEY")
        .map_err(|_| ApiError::Internal("POLYVISION_API_KEY not set".to_string()))?;

    let config = LeaderboardConfig {
        polyvision_api_key: api_key,
        target_count: 600,
        categories: vec![
            "OVERALL".to_string(),
        ],
        max_enrichment_concurrency: 5,
    };

    // Spawn the sync as a background task so the HTTP request returns immediately
    let pool_clone = pool.clone();
    tokio::spawn(async move {
        match leaderboard_fetcher::sync_leaderboard(&pool_clone, &config).await {
            Ok(count) => info!("Leaderboard sync completed: {} traders processed", count),
            Err(e) => tracing::error!("Leaderboard sync failed: {}", e),
        }
    });

    Ok(Json(serde_json::json!({
        "status": "sync_started",
        "message": "Leaderboard sync started in background"
    })))
}
