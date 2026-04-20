use axum::extract::{Query, State};
use axum::Json;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use tracing::info;

use crate::error::ApiError;
use crate::leaderboard_db::{self, SortBy};
use crate::leaderboard_fetcher::{self, LeaderboardConfig, CATEGORIES};

#[derive(Debug, Deserialize)]
pub struct LeaderboardQuery {
    pub category: Option<String>,
    pub min_pnl: Option<f64>,
    pub sort_by: Option<String>,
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
    pub primary_category: String,
    pub total_pnl: f64,
    pub total_volume: f64,
    pub roi: Option<f64>,
    pub roi_percent: Option<f64>,
    pub win_rate: Option<f64>,
    pub sharpe_ratio: Option<f64>,
    pub sortino_ratio: Option<f64>,
    pub max_drawdown: Option<f64>,
    pub profit_factor: Option<f64>,
    pub copy_score: Option<f64>,
    pub trade_count: Option<i32>,
    pub avg_trade_size: Option<f64>,
    pub tier: Option<String>,
    pub red_flags: Vec<String>,
    pub recommendation: Option<String>,
    pub track_record_days: Option<i32>,
    pub copiers_count: i32,
    pub last_trade_at: Option<String>,
    pub is_active: bool,
}

#[derive(Debug, Serialize)]
pub struct LeaderboardResponse {
    pub traders: Vec<TraderProfileResponse>,
    pub total: i64,
    pub categories: Vec<String>,
}

fn decimal_to_f64(d: Option<Decimal>) -> Option<f64> {
    d.and_then(|v| v.to_string().parse::<f64>().ok())
}

/// GET /leaderboard?category=SPORTS&min_pnl=1000&sort_by=roi&limit=50&offset=0
pub async fn get_leaderboard(
    State(pool): State<PgPool>,
    Query(params): Query<LeaderboardQuery>,
) -> Result<Json<LeaderboardResponse>, ApiError> {
    let limit = params.limit.unwrap_or(50).min(100);
    let offset = params.offset.unwrap_or(0);
    let min_pnl = params.min_pnl.map(|v| Decimal::from_f64_retain(v).unwrap_or(Decimal::ZERO));
    let sort_by = params.sort_by.as_deref().map(SortBy::from_str).unwrap_or(SortBy::Pnl);

    // Use primary_category for filtering (not the old 'category' field)
    let category = params.category.as_deref();
    // "OVERALL" or "ALL" means no filter (show all categories)
    let filter_category = match category {
        Some("OVERALL") | Some("ALL") | None => None,
        Some(cat) => Some(cat),
    };

    let traders = leaderboard_db::get_trader_profiles(
        &pool,
        filter_category,
        min_pnl,
        true, // active_only
        sort_by,
        limit,
        offset,
    )
    .await
    .map_err(|e| ApiError::Internal(format!("DB error: {}", e)))?;

    let total = leaderboard_db::get_trader_profile_count(&pool, filter_category, true)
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
            primary_category: t.primary_category,
            total_pnl: t.total_pnl.to_string().parse().unwrap_or(0.0),
            total_volume: t.total_volume.to_string().parse().unwrap_or(0.0),
            roi: decimal_to_f64(t.roi),
            roi_percent: decimal_to_f64(t.roi_percent),
            win_rate: decimal_to_f64(t.win_rate),
            sharpe_ratio: decimal_to_f64(t.sharpe_ratio),
            sortino_ratio: decimal_to_f64(t.sortino_ratio),
            max_drawdown: decimal_to_f64(t.max_drawdown),
            profit_factor: decimal_to_f64(t.profit_factor),
            copy_score: decimal_to_f64(t.copy_score),
            trade_count: t.trade_count,
            avg_trade_size: decimal_to_f64(t.avg_trade_size),
            tier: t.tier,
            red_flags: t.red_flags.unwrap_or_default(),
            recommendation: t.recommendation,
            track_record_days: t.track_record_days,
            copiers_count: t.copiers_count,
            last_trade_at: t.last_trade_at.map(|dt| dt.to_rfc3339()),
            is_active: t.is_active,
        })
        .collect();

    let categories = CATEGORIES.iter().map(|s| s.to_string()).collect();

    Ok(Json(LeaderboardResponse { traders, total, categories }))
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
        max_enrichment_concurrency: 1,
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
        "message": "Leaderboard sync started in background. Fetching from all categories: OVERALL, POLITICS, SPORTS, CRYPTO, ECONOMICS, CULTURE, TECH"
    })))
}
