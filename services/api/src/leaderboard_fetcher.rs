use chrono::{DateTime, Utc, Duration as ChronoDuration};
use reqwest::Client;
use rust_decimal::Decimal;
use rust_decimal::prelude::FromPrimitive;
use serde::Deserialize;
use sqlx::PgPool;
use std::time::Duration;
use tracing::{info, warn};

use crate::leaderboard_db;

// === Polymarket Leaderboard API ===

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeaderboardEntry {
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
                    info!("Leaderboard exhausted at offset {}", offset);
                    break;
                }
                all_entries.extend(entries);
            }
            Err(e) => {
                warn!("Leaderboard fetch failed at offset {}: {}", offset, e);
                // Continue with what we have
                break;
            }
        }
        offset += page_size;
        // Small delay to be respectful
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    info!("Fetched {} leaderboard entries for category {}", all_entries.len(), category);
    Ok(all_entries)
}

// === PolyVision API ===

#[derive(Debug, Deserialize)]
pub struct PolyVisionResponse {
    pub address: Option<String>,
    pub score: Option<PolyVisionScore>,
    pub analysis: Option<PolyVisionAnalysis>,
}

#[derive(Debug, Deserialize)]
pub struct PolyVisionScore {
    pub overall: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolyVisionAnalysis {
    pub total_pnl: Option<f64>,
    pub win_rate: Option<f64>,
    pub trade_count: Option<i32>,
    pub sharpe_ratio: Option<f64>,
    pub sortino_ratio: Option<f64>,
    pub max_drawdown: Option<f64>,
    pub avg_trade_size: Option<f64>,
    pub last_trade_timestamp: Option<i64>,
}

pub async fn enrich_via_polyvision(
    client: &Client,
    api_key: &str,
    wallet_address: &str,
) -> anyhow::Result<PolyVisionResponse> {
    let url = format!(
        "https://api.polyvisionx.com/v1/analyze/{}?mode=quick",
        wallet_address
    );
    let resp = client
        .get(&url)
        .header("X-API-Key", api_key)
        .timeout(Duration::from_secs(30))
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        anyhow::bail!("PolyVision API returned {}: {}", status, body);
    }

    let data: PolyVisionResponse = resp.json().await?;
    Ok(data)
}

// === Orchestrator ===

pub struct LeaderboardConfig {
    pub polyvision_api_key: String,
    pub target_count: u32,
    pub categories: Vec<String>,
    pub max_enrichment_concurrency: usize,
}

impl Default for LeaderboardConfig {
    fn default() -> Self {
        Self {
            polyvision_api_key: String::new(),
            target_count: 600,
            categories: vec!["OVERALL".to_string()],
            max_enrichment_concurrency: 5,
        }
    }
}

/// Main orchestrator: fetch leaderboard, enrich, store in DB
/// Returns number of traders successfully processed
pub async fn sync_leaderboard(
    pool: &PgPool,
    config: &LeaderboardConfig,
) -> anyhow::Result<usize> {
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;

    let mut total_processed = 0usize;
    let one_week_ago = Utc::now() - ChronoDuration::days(7);

    for category in &config.categories {
        info!("Fetching leaderboard for category: {}", category);

        let entries = fetch_leaderboard_all(&client, category, config.target_count).await?;
        info!("Got {} entries for {}", entries.len(), category);

        // Step 1: Upsert all leaderboard entries to DB
        for entry in &entries {
            let wallet = match &entry.proxy_wallet {
                Some(w) => w,
                None => continue,
            };

            let pnl = Decimal::from_f64(entry.pnl.unwrap_or(0.0)).unwrap_or(Decimal::ZERO);
            let vol = Decimal::from_f64(entry.vol.unwrap_or(0.0)).unwrap_or(Decimal::ZERO);
            let rank = entry.rank.map(|r| r as i32);

            if let Err(e) = leaderboard_db::upsert_trader_profile(
                pool,
                wallet,
                entry.user_name.as_deref(),
                entry.profile_image.as_deref(),
                entry.x_username.as_deref(),
                rank,
                category,
                pnl,
                vol,
            ).await {
                warn!("Failed to upsert trader {}: {}", wallet, e);
            }
        }

        // Step 2: Enrich via PolyVision (with concurrency limit)
        let semaphore = std::sync::Arc::new(tokio::sync::Semaphore::new(config.max_enrichment_concurrency));
        let mut handles = Vec::new();

        for entry in &entries {
            let wallet = match &entry.proxy_wallet {
                Some(w) => w.clone(),
                None => continue,
            };

            let client = client.clone();
            let api_key = config.polyvision_api_key.clone();
            let pool = pool.clone();
            let sem = semaphore.clone();
            let one_week_ago = one_week_ago;

            let handle = tokio::spawn(async move {
                let _permit = sem.acquire().await.unwrap();

                match enrich_via_polyvision(&client, &api_key, &wallet).await {
                    Ok(pv) => {
                        let analysis = pv.analysis.as_ref();

                        let last_trade_at = analysis
                            .and_then(|a| a.last_trade_timestamp)
                            .and_then(|ts| DateTime::from_timestamp(ts, 0));

                        // Check if active (traded in last week)
                        let is_active = last_trade_at
                            .map(|t| t > one_week_ago)
                            .unwrap_or(false);

                        let roi = analysis.and_then(|a| a.total_pnl).and_then(Decimal::from_f64);
                        let win_rate = analysis.and_then(|a| a.win_rate).and_then(Decimal::from_f64);
                        let sharpe = analysis.and_then(|a| a.sharpe_ratio).and_then(Decimal::from_f64);
                        let sortino = analysis.and_then(|a| a.sortino_ratio).and_then(Decimal::from_f64);
                        let max_dd = analysis.and_then(|a| a.max_drawdown).and_then(Decimal::from_f64);
                        let copy_score = pv.score.as_ref().and_then(|s| s.overall).and_then(Decimal::from_f64);
                        let trade_count = analysis.and_then(|a| a.trade_count);
                        let avg_size = analysis.and_then(|a| a.avg_trade_size).and_then(Decimal::from_f64);

                        if let Err(e) = leaderboard_db::update_trader_enrichment(
                            &pool,
                            &wallet,
                            roi,
                            win_rate,
                            sharpe,
                            sortino,
                            max_dd,
                            copy_score,
                            trade_count,
                            avg_size,
                            last_trade_at,
                        ).await {
                            warn!("Failed to update enrichment for {}: {}", wallet, e);
                            return false;
                        }

                        // Update is_active flag
                        if !is_active {
                            let _ = sqlx::query("UPDATE trader_profiles SET is_active = $2, updated_at = now() WHERE proxy_wallet = $1")
                                .bind(&wallet)
                                .bind(is_active)
                                .execute(&pool)
                                .await;
                        }

                        true
                    }
                    Err(e) => {
                        warn!("PolyVision enrichment failed for {}: {}", wallet, e);
                        false
                    }
                }
            });

            handles.push(handle);

            // Small delay between spawning to avoid hammering
            tokio::time::sleep(Duration::from_millis(200)).await;
        }

        // Wait for all enrichment tasks
        for handle in handles {
            match handle.await {
                Ok(true) => total_processed += 1,
                _ => {}
            }
        }
    }

    info!("Leaderboard sync complete: {} traders enriched", total_processed);
    Ok(total_processed)
}
