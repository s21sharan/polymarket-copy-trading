//! Database retention pruning.
//!
//! Deletes old rows from leader_deltas and rebalance_plans so tables stay bounded.
//! Enables get_active_tokens (and other scans) to run without arbitrary query limits.
//! Retention is time-based (e.g. keep last N days).

use sqlx::PgPool;
use tracing::{info, warn};

use crate::config::PruneConfig;
use crate::error::Result;

/// Result of a single prune run.
#[derive(Debug, Default)]
pub struct PruneReport {
    /// Rows deleted from leader_deltas.
    pub leader_deltas_deleted: u64,
    /// Rows deleted from rebalance_plans.
    pub rebalance_plans_deleted: u64,
    /// Duration in milliseconds.
    pub duration_ms: u64,
}

/// Run retention pruning: delete old leader_deltas and rebalance_plans.
pub async fn run_prune(pool: &PgPool, config: &PruneConfig) -> Result<PruneReport> {
    let start = std::time::Instant::now();
    let mut report = PruneReport::default();

    if config.leader_deltas_retention_days > 0 {
        let result = sqlx::query(
            r#"
            DELETE FROM leader_deltas
            WHERE observed_at < now() - make_interval(days => $1::double precision)
            "#,
        )
        .bind(config.leader_deltas_retention_days as f64)
        .execute(pool)
        .await;

        match result {
            Ok(r) => {
                report.leader_deltas_deleted = r.rows_affected();
                info!(
                    deleted = report.leader_deltas_deleted,
                    retention_days = config.leader_deltas_retention_days,
                    "Pruned leader_deltas"
                );
            }
            Err(e) => {
                warn!(error = %e, "Prune leader_deltas failed");
            }
        }
    }

    if config.rebalance_plans_retention_days > 0 {
        let result = sqlx::query(
            r#"
            DELETE FROM rebalance_plans
            WHERE created_at < now() - make_interval(days => $1::double precision)
            "#,
        )
        .bind(config.rebalance_plans_retention_days as f64)
        .execute(pool)
        .await;

        match result {
            Ok(r) => {
                report.rebalance_plans_deleted = r.rows_affected();
                info!(
                    deleted = report.rebalance_plans_deleted,
                    retention_days = config.rebalance_plans_retention_days,
                    "Pruned rebalance_plans"
                );
            }
            Err(e) => {
                warn!(error = %e, "Prune rebalance_plans failed");
            }
        }
    }

    report.duration_ms = start.elapsed().as_millis() as u64;
    Ok(report)
}
