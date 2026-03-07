//! Catchup logic for missed log recovery.
//!
//! The CatchupService detects block gaps (missed events during downtime) and
//! triggers reconciliation for affected leaders.

use std::collections::HashSet;
use std::sync::Arc;

use chain::{LogFilter, RpcClient};
use contracts::{is_erc1155_transfer, parse_transfer_event, TransferSingleEvent};
use sqlx::PgPool;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

use crate::config::Config;
use crate::error::{ReconcilerError, Result};
use crate::types::{BlockGap, CatchupReport};

// ============================================================================
// Database Operations for Catchup
// ============================================================================

/// Database operations trait for catchup functionality.
#[async_trait::async_trait]
pub trait CatchupDatabase: Send + Sync {
    /// Get all active leader IDs.
    async fn get_active_leader_ids(&self) -> Result<Vec<Uuid>>;

    /// Get the last synced block for a leader.
    async fn get_last_synced_block(&self, leader_id: Uuid) -> Result<Option<u64>>;

    /// Get the leader's proxy wallet address.
    async fn get_leader_wallet_address(&self, leader_id: Uuid) -> Result<Option<String>>;

    /// Check if a delta already exists (for deduplication).
    async fn delta_exists(&self, tx_hash: &str, log_index: u64) -> Result<bool>;

    /// Persist recovered events to leader_deltas so the gap closes and we don't re-scan next run.
    async fn persist_recovered_events(
        &self,
        leader_id: Uuid,
        leader_wallet: &str,
        events: &[RecoveredEvent],
    ) -> Result<usize>;
}

/// Production database implementation.
pub struct PostgresCatchupDatabase {
    pool: PgPool,
}

impl PostgresCatchupDatabase {
    /// Create a new Postgres catchup database.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

#[async_trait::async_trait]
impl CatchupDatabase for PostgresCatchupDatabase {
    async fn get_active_leader_ids(&self) -> Result<Vec<Uuid>> {
        let rows = sqlx::query_scalar::<_, Uuid>(
            r#"
            SELECT DISTINCT l.id
            FROM leaders l
            JOIN copy_relationships cr ON cr.leader_id = l.id
            JOIN wallets w ON w.id = cr.follower_wallet_id
            WHERE cr.status = 'ACTIVE'
              AND w.is_mock = false
            "#,
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows)
    }

    async fn get_last_synced_block(&self, leader_id: Uuid) -> Result<Option<u64>> {
        let row: Option<(Option<i64>,)> = sqlx::query_as(
            r#"
            SELECT MAX(block_number) as last_block
            FROM leader_deltas
            WHERE leader_id = $1
            "#,
        )
        .bind(leader_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.and_then(|(b,)| b).map(|b| b as u64))
    }

    async fn get_leader_wallet_address(&self, leader_id: Uuid) -> Result<Option<String>> {
        let row: Option<(String,)> = sqlx::query_as(
            r#"
            SELECT leader_proxy_addr
            FROM leaders
            WHERE id = $1
            "#,
        )
        .bind(leader_id)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.map(|(addr,)| addr))
    }

    async fn delta_exists(&self, tx_hash: &str, log_index: u64) -> Result<bool> {
        let row: Option<(i64,)> = sqlx::query_as(
            r#"
            SELECT 1
            FROM leader_deltas
            WHERE tx_hash = $1 AND log_index = $2
            LIMIT 1
            "#,
        )
        .bind(tx_hash)
        .bind(log_index as i64)
        .fetch_optional(&self.pool)
        .await?;

        Ok(row.is_some())
    }

    async fn persist_recovered_events(
        &self,
        leader_id: Uuid,
        leader_wallet: &str,
        events: &[RecoveredEvent],
    ) -> Result<usize> {
        use chrono::Utc;
        let mut inserted = 0;
        for event in events {
            let payload = serde_json::json!({
                "schema": "LeaderDeltaV1",
                "leader_id": leader_id.to_string(),
                "leader_proxy_wallet": leader_wallet,
                "block_number": event.block_number,
                "tx_hash": event.tx_hash,
                "log_index": event.log_index,
                "deltas": [],
                "observed_at_ms": Utc::now().timestamp_millis()
            });
            let result = sqlx::query(
                r#"
                INSERT INTO leader_deltas (leader_id, block_number, tx_hash, log_index, payload)
                VALUES ($1, $2, $3, $4, $5)
                ON CONFLICT (tx_hash, log_index) DO NOTHING
                "#,
            )
            .bind(leader_id)
            .bind(event.block_number as i64)
            .bind(&event.tx_hash)
            .bind(event.log_index as i32)
            .bind(&payload)
            .execute(&self.pool)
            .await?;
            inserted += result.rows_affected() as usize;
        }
        Ok(inserted)
    }
}

// ============================================================================
// CatchupService
// ============================================================================

/// Service for detecting and recovering from missed blockchain events.
pub struct CatchupService<D, R>
where
    D: CatchupDatabase,
    R: RpcClient,
{
    db: D,
    rpc: Arc<R>,
    ctf_contract: chain::Address,
    block_range: u64,
    max_blocks: u64,
}

impl<D> CatchupService<D, chain::MockRpcClient>
where
    D: CatchupDatabase,
{
    /// Create a catchup service that uses the Polymarket Data API instead of RPC.
    /// The RPC-based catchup is effectively a no-op since the chain_watcher now
    /// handles catch-up via the Data API.
    pub fn new_data_api(db: D, _data_api_url: &str, config: &Config) -> Self {
        let noop_rpc = Arc::new(chain::MockRpcClient::new(0));
        let ctf_contract = contracts::normalize_address(&config.ctf_exchange_address)
            .unwrap_or_default();
        Self {
            db,
            rpc: noop_rpc,
            ctf_contract,
            block_range: config.catchup_block_range,
            max_blocks: config.max_catchup_blocks,
        }
    }
}

impl<D, R> CatchupService<D, R>
where
    D: CatchupDatabase,
    R: RpcClient,
{
    /// Create a new catchup service with an RPC client.
    pub fn new(db: D, rpc: Arc<R>, ctf_contract: chain::Address, config: &Config) -> Self {
        Self {
            db,
            rpc,
            ctf_contract,
            block_range: config.catchup_block_range,
            max_blocks: config.max_catchup_blocks,
        }
    }

    /// Run catchup for all active leaders.
    ///
    /// Returns a report of the catchup run.
    pub async fn run_catchup(&self) -> Result<CatchupReport> {
        let start = std::time::Instant::now();

        let leader_ids = self.db.get_active_leader_ids().await?;

        info!(
            leaders_count = leader_ids.len(),
            "Starting catchup check for active leaders"
        );

        let mut leaders_checked = 0;
        let mut gaps_found = 0;
        let mut events_recovered = 0;
        let mut blocks_scanned = 0u64;
        let mut leaders_needing_resync = Vec::new();

        // Get current block number
        let current_block = self.rpc.get_block_number().await.map_err(|e| {
            ReconcilerError::RpcError(format!("Failed to get block number: {}", e))
        })?;

        for leader_id in leader_ids {
            leaders_checked += 1;

            match self.check_leader_gap(leader_id, current_block).await {
                Ok(Some(gap)) => {
                    gaps_found += 1;

                    info!(
                        leader_id = %leader_id,
                        gap = gap.gap,
                        last_processed = gap.last_processed,
                        current_block = gap.current_block,
                        "Block gap detected for leader"
                    );

                    // Get leader wallet address
                    let wallet_addr = match self.db.get_leader_wallet_address(leader_id).await? {
                        Some(addr) => addr,
                        None => {
                            warn!(
                                leader_id = %leader_id,
                                "Leader wallet address not found, skipping"
                            );
                            continue;
                        }
                    };

                    // Scan for missed events
                    match self
                        .scan_block_range(&wallet_addr, gap.last_processed, gap.current_block)
                        .await
                    {
                        Ok(events) => {
                            let scanned = gap.current_block.saturating_sub(gap.last_processed);
                            blocks_scanned += scanned;

                            if !events.is_empty() {
                                // Deduplicate against existing deltas
                                let new_events =
                                    self.filter_new_events(&events).await.unwrap_or(events.clone());

                                if !new_events.is_empty() {
                                    events_recovered += new_events.len();
                                    leaders_needing_resync.push(leader_id);

                                    // Persist so next run sees no gap and we don't re-scan (fixes overwork bug).
                                    match self
                                        .db
                                        .persist_recovered_events(
                                            leader_id,
                                            &wallet_addr,
                                            &new_events,
                                        )
                                        .await
                                    {
                                        Ok(n) => {
                                            debug!(
                                                leader_id = %leader_id,
                                                persisted = n,
                                                "Persisted recovered events to leader_deltas"
                                            );
                                        }
                                        Err(e) => {
                                            error!(
                                                leader_id = %leader_id,
                                                error = %e,
                                                "Failed to persist recovered events; gap will be re-scanned next run"
                                            );
                                        }
                                    }

                                    info!(
                                        leader_id = %leader_id,
                                        events = new_events.len(),
                                        "Found new events during catchup"
                                    );
                                }
                            }
                        }
                        Err(e) => {
                            error!(
                                leader_id = %leader_id,
                                error = %e,
                                "Failed to scan block range"
                            );
                        }
                    }
                }
                Ok(None) => {
                    debug!(
                        leader_id = %leader_id,
                        "No block gap for leader"
                    );
                }
                Err(e) => {
                    error!(
                        leader_id = %leader_id,
                        error = %e,
                        "Failed to check leader gap"
                    );
                }
            }
        }

        let duration_ms = start.elapsed().as_millis() as u64;

        let report = CatchupReport {
            leaders_checked,
            gaps_found,
            events_recovered,
            blocks_scanned,
            duration_ms,
        };

        info!(
            leaders_checked = report.leaders_checked,
            gaps_found = report.gaps_found,
            events_recovered = report.events_recovered,
            blocks_scanned = report.blocks_scanned,
            duration_ms = report.duration_ms,
            "Catchup check completed"
        );

        Ok(report)
    }

    /// Check for a block gap for a specific leader.
    pub async fn check_leader_gap(
        &self,
        leader_id: Uuid,
        current_block: u64,
    ) -> Result<Option<BlockGap>> {
        let last_processed = self.db.get_last_synced_block(leader_id).await?;

        match last_processed {
            Some(last) if current_block > last => {
                let gap = BlockGap::new(leader_id, last, current_block);
                if gap.has_gap() {
                    Ok(Some(gap))
                } else {
                    Ok(None)
                }
            }
            Some(_) => Ok(None), // No gap
            None => {
                // No previous sync - this is a new leader, skip catchup
                // They should get a startup resync instead
                debug!(
                    leader_id = %leader_id,
                    "No previous sync for leader, skipping catchup"
                );
                Ok(None)
            }
        }
    }

    /// Get the block gap for a specific leader.
    ///
    /// Returns None if there's no gap.
    pub async fn get_block_gap(&self, leader_id: Uuid) -> Result<Option<BlockGap>> {
        let current_block = self.rpc.get_block_number().await.map_err(|e| {
            ReconcilerError::RpcError(format!("Failed to get block number: {}", e))
        })?;

        self.check_leader_gap(leader_id, current_block).await
    }

    /// Scan a block range for ERC-1155 transfer events involving a wallet.
    ///
    /// Returns parsed transfer events.
    pub async fn scan_block_range(
        &self,
        wallet_addr: &str,
        from_block: u64,
        to_block: u64,
    ) -> Result<Vec<RecoveredEvent>> {
        let wallet = contracts::normalize_address(wallet_addr).map_err(|e| {
            ReconcilerError::InvalidPositionData(format!("Invalid wallet address: {}", e))
        })?;

        // Limit the range to max_blocks
        let effective_from = if to_block - from_block > self.max_blocks {
            to_block - self.max_blocks
        } else {
            from_block
        };

        let mut all_events = Vec::new();
        let mut current_from = effective_from;

        // Scan in chunks of block_range
        while current_from < to_block {
            let current_to = (current_from + self.block_range).min(to_block);

            debug!(
                from = current_from,
                to = current_to,
                wallet = %wallet_addr,
                "Scanning block range for events"
            );

            // Create filter for events from the CTF contract
            // We filter for ERC-1155 transfer events in memory using is_erc1155_transfer()
            let filter = LogFilter::new()
                .from_block(current_from)
                .to_block(current_to)
                .address(self.ctf_contract);

            let logs = self.rpc.get_logs(&filter).await.map_err(|e| {
                ReconcilerError::RpcError(format!("Failed to get logs: {}", e))
            })?;

            // Filter logs involving the wallet and parse them
            for log in logs {
                if !is_erc1155_transfer(&log.inner) {
                    continue;
                }

                // Parse the transfer event
                let transfers = match parse_transfer_event(&log.inner) {
                    Ok(t) => t,
                    Err(e) => {
                        warn!(error = %e, "Failed to parse transfer event");
                        continue;
                    }
                };

                // Check if any transfer involves the wallet
                for transfer in transfers {
                    if transfer.from == wallet || transfer.to == wallet {
                        let tx_hash = log
                            .transaction_hash
                            .map(|h| format!("{:?}", h))
                            .unwrap_or_default();
                        let log_index = log.log_index.unwrap_or(0);
                        let block_number = log.block_number.unwrap_or(0);

                        all_events.push(RecoveredEvent {
                            transfer,
                            tx_hash,
                            log_index,
                            block_number,
                        });
                    }
                }
            }

            current_from = current_to;
        }

        Ok(all_events)
    }

    /// Filter events to only include those not already in the database.
    async fn filter_new_events(
        &self,
        events: &[RecoveredEvent],
    ) -> Result<Vec<RecoveredEvent>> {
        let mut new_events = Vec::new();

        for event in events {
            let exists = self
                .db
                .delta_exists(&event.tx_hash, event.log_index)
                .await?;
            if !exists {
                new_events.push(event.clone());
            }
        }

        Ok(new_events)
    }
}

/// A recovered transfer event with metadata.
#[derive(Debug, Clone)]
pub struct RecoveredEvent {
    /// The parsed transfer event.
    pub transfer: TransferSingleEvent,
    /// Transaction hash.
    pub tx_hash: String,
    /// Log index within the transaction.
    pub log_index: u64,
    /// Block number.
    pub block_number: u64,
}

// ============================================================================
// Mock Implementations for Testing
// ============================================================================

/// Mock catchup database for testing.
#[derive(Default)]
pub struct MockCatchupDatabase {
    leader_ids: Vec<Uuid>,
    last_synced_blocks: std::collections::HashMap<Uuid, u64>,
    leader_wallets: std::collections::HashMap<Uuid, String>,
    existing_deltas: HashSet<(String, u64)>,
}

impl MockCatchupDatabase {
    /// Create a new mock database.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a leader with their wallet address.
    pub fn with_leader(mut self, id: Uuid, wallet: &str) -> Self {
        self.leader_ids.push(id);
        self.leader_wallets.insert(id, wallet.to_string());
        self
    }

    /// Set the last synced block for a leader.
    pub fn with_last_synced_block(mut self, leader_id: Uuid, block: u64) -> Self {
        self.last_synced_blocks.insert(leader_id, block);
        self
    }

    /// Add an existing delta (for deduplication testing).
    pub fn with_existing_delta(mut self, tx_hash: &str, log_index: u64) -> Self {
        self.existing_deltas
            .insert((tx_hash.to_string(), log_index));
        self
    }
}

#[async_trait::async_trait]
impl CatchupDatabase for MockCatchupDatabase {
    async fn get_active_leader_ids(&self) -> Result<Vec<Uuid>> {
        Ok(self.leader_ids.clone())
    }

    async fn get_last_synced_block(&self, leader_id: Uuid) -> Result<Option<u64>> {
        Ok(self.last_synced_blocks.get(&leader_id).copied())
    }

    async fn get_leader_wallet_address(&self, leader_id: Uuid) -> Result<Option<String>> {
        Ok(self.leader_wallets.get(&leader_id).cloned())
    }

    async fn delta_exists(&self, tx_hash: &str, log_index: u64) -> Result<bool> {
        Ok(self
            .existing_deltas
            .contains(&(tx_hash.to_string(), log_index)))
    }

    async fn persist_recovered_events(
        &self,
        _leader_id: Uuid,
        _leader_wallet: &str,
        events: &[RecoveredEvent],
    ) -> Result<usize> {
        Ok(events.len())
    }
}

/// Mock RPC client for catchup testing.
pub struct MockCatchupRpcClient {
    current_block: u64,
    logs: Vec<chain::Log>,
}

impl MockCatchupRpcClient {
    /// Create a new mock RPC client.
    pub fn new(current_block: u64) -> Self {
        Self {
            current_block,
            logs: Vec::new(),
        }
    }

    /// Add logs to be returned.
    pub fn with_logs(mut self, logs: Vec<chain::Log>) -> Self {
        self.logs = logs;
        self
    }
}

#[async_trait::async_trait]
impl RpcClient for MockCatchupRpcClient {
    async fn get_block_number(&self) -> std::result::Result<u64, chain::ChainError> {
        Ok(self.current_block)
    }

    async fn get_logs(
        &self,
        _filter: &LogFilter,
    ) -> std::result::Result<Vec<chain::Log>, chain::ChainError> {
        Ok(self.logs.clone())
    }

    async fn subscribe_logs(
        &self,
        _filter: &LogFilter,
    ) -> std::result::Result<chain::LogStream, chain::ChainError> {
        Err(chain::ChainError::Subscription(
            "mock does not support subscriptions".to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== MockCatchupDatabase Tests ====================

    #[tokio::test]
    async fn test_mock_db_empty() {
        let db = MockCatchupDatabase::new();
        let leaders = db.get_active_leader_ids().await.unwrap();
        assert!(leaders.is_empty());
    }

    #[tokio::test]
    async fn test_mock_db_with_leader() {
        let leader_id = Uuid::new_v4();
        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0xleader")
            .with_last_synced_block(leader_id, 1000);

        let leaders = db.get_active_leader_ids().await.unwrap();
        assert_eq!(leaders.len(), 1);
        assert_eq!(leaders[0], leader_id);

        let block = db.get_last_synced_block(leader_id).await.unwrap();
        assert_eq!(block, Some(1000));

        let wallet = db.get_leader_wallet_address(leader_id).await.unwrap();
        assert_eq!(wallet, Some("0xleader".to_string()));
    }

    #[tokio::test]
    async fn test_mock_db_delta_exists() {
        let db = MockCatchupDatabase::new()
            .with_existing_delta("0xabc123", 5);

        assert!(db.delta_exists("0xabc123", 5).await.unwrap());
        assert!(!db.delta_exists("0xabc123", 6).await.unwrap());
        assert!(!db.delta_exists("0xdef456", 5).await.unwrap());
    }

    #[tokio::test]
    async fn test_mock_db_no_last_synced_block() {
        let leader_id = Uuid::new_v4();
        let db = MockCatchupDatabase::new().with_leader(leader_id, "0xleader");

        let block = db.get_last_synced_block(leader_id).await.unwrap();
        assert!(block.is_none());
    }

    // ==================== MockCatchupRpcClient Tests ====================

    #[tokio::test]
    async fn test_mock_rpc_get_block_number() {
        let rpc = MockCatchupRpcClient::new(12345678);
        let block = rpc.get_block_number().await.unwrap();
        assert_eq!(block, 12345678);
    }

    #[tokio::test]
    async fn test_mock_rpc_get_logs_empty() {
        let rpc = MockCatchupRpcClient::new(1000);
        let filter = LogFilter::new();
        let logs = rpc.get_logs(&filter).await.unwrap();
        assert!(logs.is_empty());
    }

    // ==================== BlockGap Tests ====================

    #[test]
    fn test_block_gap_new() {
        let leader_id = Uuid::new_v4();
        let gap = BlockGap::new(leader_id, 1000, 1500);

        assert_eq!(gap.leader_id, leader_id);
        assert_eq!(gap.last_processed, 1000);
        assert_eq!(gap.current_block, 1500);
        assert_eq!(gap.gap, 500);
        assert!(gap.has_gap());
    }

    #[test]
    fn test_block_gap_no_gap() {
        let gap = BlockGap::new(Uuid::new_v4(), 1500, 1500);
        assert_eq!(gap.gap, 0);
        assert!(!gap.has_gap());
    }

    // ==================== CatchupService Tests ====================

    fn make_test_config() -> Config {
        Config {
            database_url: "".to_string(),
            redis_url: "".to_string(),
            polygon_rpc_url: "".to_string(),
            data_api_url: Some("https://data-api.polymarket.com".to_string()),
            drift_check_interval_secs: 300,
            catchup_check_interval_secs: 60,
            startup_resync_enabled: true,
            drift_threshold_percent: dec!(1),
            min_drift_size: dec!(0.1),
            max_positions_per_run: 100,
            catchup_block_range: 1000,
            max_catchup_blocks: 10000,
            ctf_exchange_address: "0x4D97DCd97eC945f40cF65F87097ACe5EA0476045".to_string(),
            prune_interval_secs: 86400,
            leader_deltas_retention_days: 7,
            rebalance_plans_retention_days: 2,
        }
    }

    #[tokio::test]
    async fn test_catchup_service_no_leaders() {
        let config = make_test_config();
        let db = MockCatchupDatabase::new();
        let rpc = Arc::new(MockCatchupRpcClient::new(1000));
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let report = service.run_catchup().await.unwrap();

        assert_eq!(report.leaders_checked, 0);
        assert_eq!(report.gaps_found, 0);
        assert_eq!(report.events_recovered, 0);
    }

    #[tokio::test]
    async fn test_catchup_service_no_gap() {
        let config = make_test_config();
        let leader_id = Uuid::new_v4();

        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0x1234567890123456789012345678901234567890")
            .with_last_synced_block(leader_id, 1000);

        let rpc = Arc::new(MockCatchupRpcClient::new(1000)); // Same as last synced
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let report = service.run_catchup().await.unwrap();

        assert_eq!(report.leaders_checked, 1);
        assert_eq!(report.gaps_found, 0);
    }

    #[tokio::test]
    async fn test_catchup_service_detects_gap() {
        let config = make_test_config();
        let leader_id = Uuid::new_v4();

        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0x1234567890123456789012345678901234567890")
            .with_last_synced_block(leader_id, 1000);

        let rpc = Arc::new(MockCatchupRpcClient::new(1500)); // 500 block gap
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let report = service.run_catchup().await.unwrap();

        assert_eq!(report.leaders_checked, 1);
        assert_eq!(report.gaps_found, 1);
        assert_eq!(report.blocks_scanned, 500);
    }

    #[tokio::test]
    async fn test_catchup_service_get_block_gap() {
        let config = make_test_config();
        let leader_id = Uuid::new_v4();

        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0x1234567890123456789012345678901234567890")
            .with_last_synced_block(leader_id, 1000);

        let rpc = Arc::new(MockCatchupRpcClient::new(1500));
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let gap = service.get_block_gap(leader_id).await.unwrap();

        assert!(gap.is_some());
        let gap = gap.unwrap();
        assert_eq!(gap.last_processed, 1000);
        assert_eq!(gap.current_block, 1500);
        assert_eq!(gap.gap, 500);
    }

    #[tokio::test]
    async fn test_catchup_service_no_previous_sync() {
        let config = make_test_config();
        let leader_id = Uuid::new_v4();

        // Leader exists but has no previous sync
        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0x1234567890123456789012345678901234567890");
        // No last_synced_block set

        let rpc = Arc::new(MockCatchupRpcClient::new(1500));
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let gap = service.get_block_gap(leader_id).await.unwrap();

        // No gap should be detected for new leaders (they need startup resync instead)
        assert!(gap.is_none());
    }

    #[tokio::test]
    async fn test_catchup_service_multiple_leaders() {
        let config = make_test_config();
        let leader1 = Uuid::new_v4();
        let leader2 = Uuid::new_v4();
        let leader3 = Uuid::new_v4();

        let db = MockCatchupDatabase::new()
            .with_leader(leader1, "0x1111111111111111111111111111111111111111")
            .with_last_synced_block(leader1, 1000)
            .with_leader(leader2, "0x2222222222222222222222222222222222222222")
            .with_last_synced_block(leader2, 1500) // No gap for this one
            .with_leader(leader3, "0x3333333333333333333333333333333333333333")
            .with_last_synced_block(leader3, 900);

        let rpc = Arc::new(MockCatchupRpcClient::new(1500));
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let report = service.run_catchup().await.unwrap();

        assert_eq!(report.leaders_checked, 3);
        assert_eq!(report.gaps_found, 2); // leader1 and leader3 have gaps
    }

    #[tokio::test]
    async fn test_catchup_service_max_blocks_limit() {
        let mut config = make_test_config();
        config.max_catchup_blocks = 100; // Limit to 100 blocks

        let leader_id = Uuid::new_v4();

        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0x1234567890123456789012345678901234567890")
            .with_last_synced_block(leader_id, 1000);

        let rpc = Arc::new(MockCatchupRpcClient::new(2000)); // 1000 block gap
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);
        let report = service.run_catchup().await.unwrap();

        // Report records the gap size (1000), but scan_block_range internally limits to max_catchup_blocks
        // The blocks_scanned field tracks the total gap detected, not the capped scan range
        assert_eq!(report.blocks_scanned, 1000);
        assert_eq!(report.gaps_found, 1);
    }

    #[tokio::test]
    async fn test_check_leader_gap_with_current_block() {
        let config = make_test_config();
        let leader_id = Uuid::new_v4();

        let db = MockCatchupDatabase::new()
            .with_leader(leader_id, "0x1234567890123456789012345678901234567890")
            .with_last_synced_block(leader_id, 1000);

        let rpc = Arc::new(MockCatchupRpcClient::new(1500));
        let ctf = contracts::normalize_address(&config.ctf_exchange_address).unwrap();

        let service = CatchupService::new(db, rpc, ctf, &config);

        // Test with explicit current_block
        let gap = service.check_leader_gap(leader_id, 1200).await.unwrap();
        assert!(gap.is_some());
        let gap = gap.unwrap();
        assert_eq!(gap.gap, 200);

        // No gap when current equals last
        let gap = service.check_leader_gap(leader_id, 1000).await.unwrap();
        assert!(gap.is_none());
    }
}
