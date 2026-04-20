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
    pub total_pnl: Decimal,
    pub total_volume: Decimal,
    pub roi: Option<Decimal>,
    pub win_rate: Option<Decimal>,
    pub sharpe_ratio: Option<Decimal>,
    pub sortino_ratio: Option<Decimal>,
    pub max_drawdown: Option<Decimal>,
    pub copy_score: Option<Decimal>,
    pub trade_count: Option<i32>,
    pub avg_trade_size: Option<Decimal>,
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
    total_pnl: Decimal,
    total_volume: Decimal,
) -> Result<Uuid, sqlx::Error> {
    let row = sqlx::query_scalar::<_, Uuid>(
        r#"
        INSERT INTO trader_profiles (proxy_wallet, username, profile_image, x_username, leaderboard_rank, category, total_pnl, total_volume)
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
        ON CONFLICT (proxy_wallet) DO UPDATE SET
            username = COALESCE(EXCLUDED.username, trader_profiles.username),
            profile_image = COALESCE(EXCLUDED.profile_image, trader_profiles.profile_image),
            x_username = COALESCE(EXCLUDED.x_username, trader_profiles.x_username),
            leaderboard_rank = EXCLUDED.leaderboard_rank,
            category = EXCLUDED.category,
            total_pnl = EXCLUDED.total_pnl,
            total_volume = EXCLUDED.total_volume,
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
    win_rate: Option<Decimal>,
    sharpe_ratio: Option<Decimal>,
    sortino_ratio: Option<Decimal>,
    max_drawdown: Option<Decimal>,
    copy_score: Option<Decimal>,
    trade_count: Option<i32>,
    avg_trade_size: Option<Decimal>,
    last_trade_at: Option<DateTime<Utc>>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"
        UPDATE trader_profiles SET
            roi = COALESCE($2, roi),
            win_rate = COALESCE($3, win_rate),
            sharpe_ratio = COALESCE($4, sharpe_ratio),
            sortino_ratio = COALESCE($5, sortino_ratio),
            max_drawdown = COALESCE($6, max_drawdown),
            copy_score = COALESCE($7, copy_score),
            trade_count = COALESCE($8, trade_count),
            avg_trade_size = COALESCE($9, avg_trade_size),
            last_trade_at = COALESCE($10, last_trade_at),
            enriched_at = now(),
            updated_at = now()
        WHERE proxy_wallet = $1
        "#,
    )
    .bind(proxy_wallet)
    .bind(roi)
    .bind(win_rate)
    .bind(sharpe_ratio)
    .bind(sortino_ratio)
    .bind(max_drawdown)
    .bind(copy_score)
    .bind(trade_count)
    .bind(avg_trade_size)
    .bind(last_trade_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get_trader_profiles(
    pool: &PgPool,
    category: Option<&str>,
    min_pnl: Option<Decimal>,
    active_only: bool,
    limit: i64,
    offset: i64,
) -> Result<Vec<TraderProfile>, sqlx::Error> {
    let rows = sqlx::query_as::<_, TraderProfile>(
        r#"
        SELECT * FROM trader_profiles
        WHERE ($1::text IS NULL OR category = $1)
          AND ($2::numeric IS NULL OR total_pnl >= $2)
          AND ($3::boolean = false OR is_active = true)
          AND last_trade_at IS NOT NULL
        ORDER BY total_pnl DESC
        LIMIT $4 OFFSET $5
        "#,
    )
    .bind(category)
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
    category: Option<&str>,
    active_only: bool,
) -> Result<i64, sqlx::Error> {
    let count = sqlx::query_scalar::<_, i64>(
        r#"
        SELECT COUNT(*) FROM trader_profiles
        WHERE ($1::text IS NULL OR category = $1)
          AND ($2::boolean = false OR is_active = true)
          AND last_trade_at IS NOT NULL
        "#,
    )
    .bind(category)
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
