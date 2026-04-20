use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct TraderProfile {
    pub id: Uuid,
    pub proxy_wallet: String,
    pub username: Option<String>,
    pub profile_image: Option<String>,
    pub x_username: Option<String>,
    pub leaderboard_rank: Option<i32>,
    pub category: String,
    pub primary_category: String,
    pub total_pnl: Decimal,
    pub total_volume: Decimal,
    pub roi: Option<Decimal>,
    pub roi_percent: Option<Decimal>,
    pub win_rate: Option<Decimal>,
    pub sharpe_ratio: Option<Decimal>,
    pub sortino_ratio: Option<Decimal>,
    pub max_drawdown: Option<Decimal>,
    pub profit_factor: Option<Decimal>,
    pub copy_score: Option<Decimal>,
    pub trade_count: Option<i32>,
    pub avg_trade_size: Option<Decimal>,
    pub tier: Option<String>,
    pub red_flags: Option<Vec<String>>,
    pub recommendation: Option<String>,
    pub track_record_days: Option<i32>,
    pub copiers_count: i32,
    pub last_trade_at: Option<DateTime<Utc>>,
    pub is_active: bool,
    pub enriched_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub async fn upsert_trader_profile(
    pool: &PgPool,
    proxy_wallet: &str,
    username: Option<&str>,
    profile_image: Option<&str>,
    x_username: Option<&str>,
    leaderboard_rank: Option<i32>,
    category: &str,
    primary_category: &str,
    total_pnl: Decimal,
    total_volume: Decimal,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO trader_profiles (proxy_wallet, username, profile_image, x_username, leaderboard_rank, category, primary_category, total_pnl, total_volume, last_trade_at, is_active)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, now(), true)
        ON CONFLICT (proxy_wallet) DO UPDATE SET
            username = COALESCE(EXCLUDED.username, trader_profiles.username),
            profile_image = COALESCE(EXCLUDED.profile_image, trader_profiles.profile_image),
            x_username = COALESCE(EXCLUDED.x_username, trader_profiles.x_username),
            leaderboard_rank = CASE
                WHEN EXCLUDED.leaderboard_rank IS NOT NULL
                     AND (trader_profiles.leaderboard_rank IS NULL OR EXCLUDED.leaderboard_rank < trader_profiles.leaderboard_rank)
                THEN EXCLUDED.leaderboard_rank
                ELSE trader_profiles.leaderboard_rank
            END,
            category = EXCLUDED.category,
            primary_category = CASE
                WHEN EXCLUDED.primary_category != 'OVERALL' THEN EXCLUDED.primary_category
                ELSE trader_profiles.primary_category
            END,
            total_pnl = GREATEST(EXCLUDED.total_pnl, trader_profiles.total_pnl),
            total_volume = GREATEST(EXCLUDED.total_volume, trader_profiles.total_volume),
            updated_at = now()
        RETURNING id
        "#,
    )
    .bind(proxy_wallet)
    .bind(username)
    .bind(profile_image)
    .bind(x_username)
    .bind(leaderboard_rank)
    .bind(category)
    .bind(primary_category)
    .bind(total_pnl)
    .bind(total_volume)
    .fetch_one(pool)
    .await?;
    Ok(row)
}

pub async fn update_trader_enrichment(
    pool: &PgPool,
    proxy_wallet: &str,
    roi: Option<Decimal>,
    roi_percent: Option<Decimal>,
    win_rate: Option<Decimal>,
    sharpe_ratio: Option<Decimal>,
    sortino_ratio: Option<Decimal>,
    max_drawdown: Option<Decimal>,
    profit_factor: Option<Decimal>,
    copy_score: Option<Decimal>,
    trade_count: Option<i32>,
    avg_trade_size: Option<Decimal>,
    tier: Option<&str>,
    red_flags: Option<&[String]>,
    recommendation: Option<&str>,
    track_record_days: Option<i32>,
    last_trade_at: Option<DateTime<Utc>>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE trader_profiles SET
            roi = COALESCE($2, roi),
            roi_percent = COALESCE($3, roi_percent),
            win_rate = COALESCE($4, win_rate),
            sharpe_ratio = COALESCE($5, sharpe_ratio),
            sortino_ratio = COALESCE($6, sortino_ratio),
            max_drawdown = COALESCE($7, max_drawdown),
            profit_factor = COALESCE($8, profit_factor),
            copy_score = COALESCE($9, copy_score),
            trade_count = COALESCE($10, trade_count),
            avg_trade_size = COALESCE($11, avg_trade_size),
            tier = COALESCE($12, tier),
            red_flags = COALESCE($13, red_flags),
            recommendation = COALESCE($14, recommendation),
            track_record_days = COALESCE($15, track_record_days),
            last_trade_at = COALESCE($16, last_trade_at),
            enriched_at = now(),
            updated_at = now()
        WHERE proxy_wallet = $1
        "#,
    )
    .bind(proxy_wallet)
    .bind(roi)
    .bind(roi_percent)
    .bind(win_rate)
    .bind(sharpe_ratio)
    .bind(sortino_ratio)
    .bind(max_drawdown)
    .bind(profit_factor)
    .bind(copy_score)
    .bind(trade_count)
    .bind(avg_trade_size)
    .bind(tier)
    .bind(red_flags)
    .bind(recommendation)
    .bind(track_record_days)
    .bind(last_trade_at)
    .execute(pool)
    .await?;
    Ok(())
}

/// Update copiers_count from the copy_relationships table
pub async fn refresh_copiers_counts(pool: &PgPool) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        r#"
        UPDATE trader_profiles tp SET
            copiers_count = COALESCE(sub.cnt, 0),
            updated_at = now()
        FROM (
            SELECT l.leader_proxy_addr AS proxy_wallet, COUNT(*) AS cnt
            FROM copy_relationships cr
            JOIN leaders l ON l.id = cr.leader_id
            WHERE cr.status IN ('ACTIVE', 'PAUSED')
            GROUP BY l.leader_proxy_addr
        ) sub
        WHERE tp.proxy_wallet = sub.proxy_wallet
          AND tp.copiers_count != sub.cnt
        "#,
    )
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}

#[derive(Debug, Clone, Copy)]
pub enum SortBy {
    Pnl,
    Roi,
    WinRate,
    Sharpe,
    CopyScore,
    Copiers,
    TradeCount,
}

impl SortBy {
    pub fn from_str(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "roi" => Self::Roi,
            "win_rate" => Self::WinRate,
            "sharpe" | "sharpe_ratio" => Self::Sharpe,
            "copy_score" | "score" => Self::CopyScore,
            "copiers" | "copiers_count" => Self::Copiers,
            "trade_count" | "trades" => Self::TradeCount,
            _ => Self::Pnl,
        }
    }

    pub fn order_clause(&self) -> &'static str {
        match self {
            Self::Pnl => "total_pnl DESC NULLS LAST",
            Self::Roi => "roi_percent DESC NULLS LAST",
            Self::WinRate => "win_rate DESC NULLS LAST",
            Self::Sharpe => "sharpe_ratio DESC NULLS LAST",
            Self::CopyScore => "copy_score DESC NULLS LAST",
            Self::Copiers => "copiers_count DESC",
            Self::TradeCount => "trade_count DESC NULLS LAST",
        }
    }
}

pub async fn get_trader_profiles(
    pool: &PgPool,
    primary_category: Option<&str>,
    min_pnl: Option<Decimal>,
    active_only: bool,
    sort_by: SortBy,
    limit: i64,
    offset: i64,
) -> Result<Vec<TraderProfile>, sqlx::Error> {
    // We need dynamic ORDER BY, so build the query string
    let query = format!(
        r#"
        SELECT * FROM trader_profiles
        WHERE ($1::text IS NULL OR primary_category = $1)
          AND ($2::numeric IS NULL OR total_pnl >= $2)
          AND ($3::boolean = false OR is_active = true)
          AND last_trade_at IS NOT NULL
        ORDER BY {}
        LIMIT $4 OFFSET $5
        "#,
        sort_by.order_clause()
    );

    let rows = sqlx::query_as::<_, TraderProfile>(&query)
        .bind(primary_category)
        .bind(min_pnl)
        .bind(active_only)
        .bind(limit)
        .bind(offset)
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub async fn get_trader_profile_count(
    pool: &PgPool,
    primary_category: Option<&str>,
    active_only: bool,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM trader_profiles
        WHERE ($1::text IS NULL OR primary_category = $1)
          AND ($2::boolean = false OR is_active = true)
          AND last_trade_at IS NOT NULL
        "#,
    )
    .bind(primary_category)
    .bind(active_only)
    .fetch_one(pool)
    .await?;
    Ok(count)
}

pub async fn mark_inactive_traders(
    pool: &PgPool,
    before: DateTime<Utc>,
) -> Result<u64, sqlx::Error> {
    let result = sqlx::query(
        "UPDATE trader_profiles SET is_active = false, updated_at = now() WHERE last_trade_at < $1 AND is_active = true",
    )
    .bind(before)
    .execute(pool)
    .await?;
    Ok(result.rows_affected())
}
