use chrono::{DateTime, Utc, Duration as ChronoDuration};
use reqwest::Client;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use serde::Deserialize;
use sqlx::PgPool;
use std::collections::HashMap;
use std::time::Duration;
use tracing::{info, warn, debug};

use crate::leaderboard_db;

// === Polymarket Leaderboard API ===

fn deserialize_string_or_number<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::de;
    struct StringOrNumber;
    impl<'de> de::Visitor<'de> for StringOrNumber {
        type Value = Option<i64>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a string or number")
        }
        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> { Ok(Some(v)) }
        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> { Ok(Some(v as i64)) }
        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> { Ok(Some(v as i64)) }
        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            v.parse::<i64>().map(Some).map_err(de::Error::custom)
        }
        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> { Ok(None) }
    }
    deserializer.deserialize_any(StringOrNumber)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderboardEntry {
    #[serde(default, deserialize_with = "deserialize_string_or_number")]
    pub rank: Option<i64>,
    pub proxy_wallet: Option<String>,
    pub user_name: Option<String>,
    pub vol: Option<f64>,
    pub pnl: Option<f64>,
    pub profile_image: Option<String>,
    pub x_username: Option<String>,
}

pub async fn fetch_leaderboard(
    client: &Client,
    category: &str,
    limit: u32,
    offset: u32,
) -> anyhow::Result<Vec<LeaderboardEntry>> {
    let url = format!(
        "https://data-api.polymarket.com/v1/leaderboard?timePeriod=ALL&orderBy=PNL&category={}&limit={}&offset={}",
        category, limit, offset
    );
    let resp = client
        .get(&url)
        .timeout(Duration::from_secs(30))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("Leaderboard API returned {}: {}", status, body);
    }

    let entries: Vec<LeaderboardEntry> = resp.json().await?;
    Ok(entries)
}

/// Fetch all leaderboard entries up to `total` traders for a given category
pub async fn fetch_leaderboard_all(
    client: &Client,
    category: &str,
    total: u32,
) -> anyhow::Result<Vec<LeaderboardEntry>> {
    let mut all_entries = Vec::new();
    let page_size = 50u32;
    let mut offset = 0u32;

    while offset < total {
        let limit = page_size.min(total - offset);
        match fetch_leaderboard(client, category, limit, offset).await {
            Ok(entries) => {
                if entries.is_empty() {
                    info!("Leaderboard exhausted at offset {} for {}", offset, category);
                    break;
                }
                all_entries.extend(entries);
            }
            Err(e) => {
                warn!("Leaderboard fetch failed at offset {} for {}: {}", offset, category, e);
                break;
            }
        }
        offset += page_size;
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    info!("Fetched {} leaderboard entries for category {}", all_entries.len(), category);
    Ok(all_entries)
}

// === PolyVision Score API ===

#[derive(Debug, Deserialize)]
pub struct PolyVisionScoreResponse {
    pub wallet_address: Option<String>,
    pub score: Option<f64>,
    pub recommendation: Option<String>,
    pub tier: Option<String>,
    pub total_pnl: Option<f64>,
    pub win_rate: Option<f64>,
    pub trade_count: Option<i32>,
    pub sharpe_ratio: Option<f64>,
    pub red_flags: Option<Vec<String>>,
    pub cached: Option<bool>,
}

/// Use /v1/score endpoint — lighter than /v1/analyze, has all the key metrics
pub async fn enrich_via_polyvision_score(
    client: &Client,
    api_key: &str,
    wallet_address: &str,
) -> anyhow::Result<PolyVisionScoreResponse> {
    let url = format!(
        "https://api.polyvisionx.com/v1/score/{}",
        wallet_address
    );
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .timeout(Duration::from_secs(30))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("PolyVision score API returned {}: {}", status, body);
    }

    let data: PolyVisionScoreResponse = resp.json().await?;
    Ok(data)
}

// === PolyVision Analyze API (for full enrichment) ===

#[derive(Debug, Deserialize)]
pub struct PolyVisionAnalyzeResponse {
    pub wallet_address: Option<String>,
    pub mode: Option<String>,
    pub cached: Option<bool>,
    pub analysis: Option<serde_json::Value>,
}

/// Use /v1/analyze endpoint for richer data (ROI, sortino, max_drawdown, avg_trade_size, last_trade)
pub async fn enrich_via_polyvision_analyze(
    client: &Client,
    api_key: &str,
    wallet_address: &str,
) -> anyhow::Result<PolyVisionAnalyzeResponse> {
    let url = format!(
        "https://api.polyvisionx.com/v1/analyze/{}?mode=quick",
        wallet_address
    );
    let resp = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .timeout(Duration::from_secs(30))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("PolyVision analyze API returned {}: {}", status, body);
    }

    let data: PolyVisionAnalyzeResponse = resp.json().await?;
    Ok(data)
}

// === Orchestrator ===

/// All Polymarket leaderboard categories we fetch from
pub const CATEGORIES: &[&str] = &[
    "OVERALL", "POLITICS", "SPORTS", "CRYPTO", "ECONOMICS", "CULTURE", "TECH",
];

/// Per-category fetch limit (specific categories get fewer since we want diversity)
const CATEGORY_FETCH_LIMIT: u32 = 150;
const OVERALL_FETCH_LIMIT: u32 = 600;

pub struct LeaderboardConfig {
    pub polyvision_api_key: String,
    pub target_count: u32,
    pub max_enrichment_concurrency: usize,
}

impl Default for LeaderboardConfig {
    fn default() -> Self {
        Self {
            polyvision_api_key: String::new(),
            target_count: 600,
            max_enrichment_concurrency: 5,
        }
    }
}

/// Tracks a trader we've seen, with their best category assignment
struct TrackedTrader {
    entry: LeaderboardEntry,
    primary_category: String,
    best_rank_in_category: Option<i64>,
}

/// Main orchestrator: fetch leaderboard across ALL categories, deduplicate,
/// tag with primary_category, enrich via PolyVision, store in DB.
/// Returns number of traders successfully processed.
pub async fn sync_leaderboard(
    pool: &PgPool,
    config: &LeaderboardConfig,
) -> anyhow::Result<usize> {
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    let one_week_ago = Utc::now() - ChronoDuration::days(7);

    // Phase 1: Fetch from all categories, deduplicate, assign primary_category
    let mut wallet_map: HashMap<String, TrackedTrader> = HashMap::new();

    for &category in CATEGORIES {
        let limit = if category == "OVERALL" { OVERALL_FETCH_LIMIT } else { CATEGORY_FETCH_LIMIT };
        info!("Fetching leaderboard: category={} limit={}", category, limit);

        let entries = fetch_leaderboard_all(&client, category, limit).await?;
        info!("Got {} entries for {}", entries.len(), category);

        for entry in entries {
            let wallet = match &entry.proxy_wallet {
                Some(w) => w.clone(),
                None => continue,
            };

            // Only keep profitable traders
            if entry.pnl.unwrap_or(0.0) <= 0.0 {
                continue;
            }

            let rank = entry.rank;

            if let Some(existing) = wallet_map.get_mut(&wallet) {
                // If this category is more specific than OVERALL, prefer it
                if category != "OVERALL" {
                    let should_update = match (existing.best_rank_in_category, rank) {
                        (_, _) if existing.primary_category == "OVERALL" => true,
                        (Some(existing_rank), Some(new_rank)) => new_rank < existing_rank,
                        (None, Some(_)) => true,
                        _ => false,
                    };
                    if should_update {
                        existing.primary_category = category.to_string();
                        existing.best_rank_in_category = rank;
                    }
                }
                // Update to better data if available
                if entry.pnl.unwrap_or(0.0) > existing.entry.pnl.unwrap_or(0.0) {
                    existing.entry = entry;
                }
            } else {
                wallet_map.insert(wallet, TrackedTrader {
                    entry,
                    primary_category: category.to_string(),
                    best_rank_in_category: rank,
                });
            }
        }

        // Small delay between categories
        tokio::time::sleep(Duration::from_millis(500)).await;
    }

    info!("Deduplicated to {} unique profitable traders", wallet_map.len());

    // Phase 2: Upsert all to DB
    for (wallet, tracked) in &wallet_map {
        let pnl = Decimal::from_f64(tracked.entry.pnl.unwrap_or(0.0)).unwrap_or(Decimal::ZERO);
        let vol = Decimal::from_f64(tracked.entry.vol.unwrap_or(0.0)).unwrap_or(Decimal::ZERO);
        let rank = tracked.entry.rank.map(|r| r as i32);

        if let Err(e) = leaderboard_db::upsert_trader_profile(
            pool,
            wallet,
            tracked.entry.user_name.as_deref(),
            tracked.entry.profile_image.as_deref(),
            tracked.entry.x_username.as_deref(),
            rank,
            "OVERALL", // fetch source category
            &tracked.primary_category,
            pnl,
            vol,
        ).await {
            warn!("Failed to upsert trader {}: {}", wallet, e);
        }
    }

    info!("Upserted {} traders to DB, starting PolyVision enrichment...", wallet_map.len());

    // Phase 3: Enrich via PolyVision (with concurrency limit)
    let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(config.max_enrichment_concurrency));
    let mut handles = Vec::new();
    let mut enrichment_count = 0usize;

    for (wallet, _tracked) in &wallet_map {
        let wallet = wallet.clone();
        let client = client.clone();
        let api_key = config.polyvision_api_key.clone();
        let pool = pool.clone();
        let sem = semaphore.clone();
        let one_week_ago = one_week_ago;

        let handle = tokio::spawn(async move {
            let _permit = sem.acquire().await.unwrap();

            // Use /v1/score for key metrics (with retry on 429)
            let score_result = {
                let mut result = enrich_via_polyvision_score(&client, &api_key, &wallet).await;
                if result.is_err() {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    result = enrich_via_polyvision_score(&client, &api_key, &wallet).await;
                }
                result
            };

            // Only call /v1/analyze for top traders (score >= 5) to save API quota
            let analyze_result = if score_result.as_ref().map(|s| s.score.unwrap_or(0.0) >= 5.0).unwrap_or(false) {
                tokio::time::sleep(Duration::from_millis(500)).await;
                let mut result = enrich_via_polyvision_analyze(&client, &api_key, &wallet).await;
                if result.is_err() {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    result = enrich_via_polyvision_analyze(&client, &api_key, &wallet).await;
                }
                result
            } else {
                Err(anyhow::anyhow!("skipped analyze for low-score trader"))
            };

            // Extract score data
            let (copy_score, tier, red_flags, recommendation, sharpe, win_rate, trade_count, pv_pnl) =
                match &score_result {
                    Ok(s) => (
                        s.score.and_then(Decimal::from_f64),
                        s.tier.as_deref().map(String::from),
                        s.red_flags.clone(),
                        s.recommendation.clone(),
                        s.sharpe_ratio.and_then(Decimal::from_f64),
                        s.win_rate.and_then(Decimal::from_f64),
                        s.trade_count,
                        s.total_pnl.and_then(Decimal::from_f64),
                    ),
                    Err(e) => {
                        debug!("PolyVision score failed for {}: {}", wallet, e);
                        (None, None, None, None, None, None, None, None)
                    }
                };

            // Extract analyze data (the response has nested objects like risk_metrics)
            let (roi_pct, sortino, max_dd, profit_factor, avg_size, last_trade_ts, track_days) =
                if let Ok(ref a) = analyze_result {
                    if let Some(ref analysis) = a.analysis {
                        // ROI = net_pnl / total_invested * 100
                        let roi = {
                            let net = analysis.get("net_pnl").or_else(|| analysis.get("total_pnl"))
                                .and_then(|v| v.as_f64());
                            let invested = analysis.get("total_invested")
                                .and_then(|v| v.as_f64());
                            match (net, invested) {
                                (Some(n), Some(inv)) if inv > 0.0 => Decimal::from_f64(n / inv * 100.0),
                                _ => None,
                            }
                        };
                        // risk_metrics is a nested object
                        let risk = analysis.get("risk_metrics");
                        let sortino = risk.and_then(|r| r.get("sortino_ratio"))
                            .and_then(|v| v.as_f64()).and_then(Decimal::from_f64);
                        let max_dd = risk.and_then(|r| r.get("max_drawdown_pct"))
                            .and_then(|v| v.as_f64())
                            .map(|v| v * 100.0) // convert to percentage
                            .and_then(Decimal::from_f64);
                        let pf = analysis.get("profit_factor")
                            .and_then(|v| v.as_f64()).and_then(Decimal::from_f64);
                        let avg = analysis.get("avg_size")
                            .and_then(|v| v.as_f64()).and_then(Decimal::from_f64);
                        let last_ts = analysis.get("last_trade_time")
                            .and_then(|v| v.as_i64())
                            .and_then(|ts| DateTime::from_timestamp(ts, 0));
                        let days = analysis.get("track_record_days")
                            .and_then(|v| v.as_i64()).map(|d| d as i32);
                        (roi, sortino, max_dd, pf, avg, last_ts, days)
                    } else {
                        (None, None, None, None, None, None, None)
                    }
                } else {
                    (None, None, None, None, None, None, None)
                };

            // If we got nothing at all, skip
            if score_result.is_err() && analyze_result.is_err() {
                warn!("Both PolyVision calls failed for {}", wallet);
                return false;
            }

            let red_flags_vec = red_flags.unwrap_or_default();
            let tier_str = tier.as_deref();
            let rec_str = recommendation.as_deref();

            if let Err(e) = leaderboard_db::update_trader_enrichment(
                &pool,
                &wallet,
                pv_pnl,        // roi (legacy field)
                roi_pct,       // roi_percent
                win_rate,
                sharpe,
                sortino,
                max_dd,
                profit_factor,
                copy_score,
                trade_count,
                avg_size,
                tier_str,
                Some(red_flags_vec.as_slice()),
                rec_str,
                track_days,
                last_trade_ts,
            ).await {
                warn!("Failed to update enrichment for {}: {}", wallet, e);
                return false;
            }

            // Update is_active flag based on last trade
            let is_active = last_trade_ts
                .map(|t| t > one_week_ago)
                .unwrap_or(true); // If we don't know last trade, keep active (leaderboard means they're relevant)

            if !is_active {
                let _ = sqlx::query("UPDATE trader_profiles SET is_active = false, updated_at = now() WHERE proxy_wallet = $1")
                    .bind(&wallet)
                    .execute(&pool)
                    .await;
            } else {
                // Ensure active traders are marked active
                let _ = sqlx::query("UPDATE trader_profiles SET is_active = true, updated_at = now() WHERE proxy_wallet = $1 AND is_active = false")
                    .bind(&wallet)
                    .execute(&pool)
                    .await;
            }

            true
        });

        handles.push(handle);

        // Delay between spawning to respect PolyVision rate limits (trial tier ~10 req/min)
        tokio::time::sleep(Duration::from_millis(3000)).await;
    }

    // Wait for all enrichment tasks
    for handle in handles {
        match handle.await {
            Ok(true) => enrichment_count += 1,
            _ => {}
        }
    }

    // Phase 4: Refresh copiers_count from copy_relationships
    match leaderboard_db::refresh_copiers_counts(pool).await {
        Ok(n) => info!("Updated copiers_count for {} traders", n),
        Err(e) => warn!("Failed to refresh copiers_counts: {}", e),
    }

    // Phase 5: Mark inactive traders (no trade in 7 days)
    match leaderboard_db::mark_inactive_traders(pool, one_week_ago).await {
        Ok(n) => info!("Marked {} traders as inactive", n),
        Err(e) => warn!("Failed to mark inactive traders: {}", e),
    }

    info!("Leaderboard sync complete: {} traders enriched out of {} total", enrichment_count, wallet_map.len());
    Ok(enrichment_count)
}
