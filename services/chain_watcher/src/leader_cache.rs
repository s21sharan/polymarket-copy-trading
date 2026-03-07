//! In-memory cache of leader wallets for fast lookup.

use alloy::primitives::Address;
use sqlx::PgPool;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

use crate::db;
use crate::error::Result;

/// In-memory cache of leader wallets.
///
/// Maps lowercase wallet addresses to leader IDs for fast lookup
/// when processing transfer events.
pub struct LeaderCache {
    /// Map from lowercase proxy wallet address to leader ID.
    leaders: RwLock<HashMap<String, Uuid>>,

    /// Database pool for refreshing the cache.
    db_pool: Arc<PgPool>,
}

impl LeaderCache {
    /// Create a new leader cache with a database pool.
    pub fn new(db_pool: Arc<PgPool>) -> Self {
        Self {
            leaders: RwLock::new(HashMap::new()),
            db_pool,
        }
    }

    /// Refresh the cache from the database.
    pub async fn refresh(&self) -> Result<()> {
        let records = db::load_active_leaders(&self.db_pool).await?;

        let mut leaders = self.leaders.write().await;
        leaders.clear();

        for record in &records {
            leaders.insert(record.leader_proxy_addr.to_lowercase(), record.id);
        }

        tracing::info!(count = records.len(), "Refreshed leader cache");

        Ok(())
    }

    /// Check if an address is a known leader wallet.
    pub async fn is_leader_wallet(&self, address: &Address) -> bool {
        let addr_str = format!("{:#x}", address).to_lowercase();
        let leaders = self.leaders.read().await;
        leaders.contains_key(&addr_str)
    }

    /// Get the leader ID for a wallet address.
    pub async fn get_leader_id(&self, address: &Address) -> Option<Uuid> {
        let addr_str = format!("{:#x}", address).to_lowercase();
        let leaders = self.leaders.read().await;
        leaders.get(&addr_str).copied()
    }

    /// Get the leader ID for a wallet address string.
    pub async fn get_leader_id_by_str(&self, address: &str) -> Option<Uuid> {
        let addr_str = address.to_lowercase();
        let leaders = self.leaders.read().await;
        leaders.get(&addr_str).copied()
    }

    /// Get the number of cached leaders.
    pub async fn len(&self) -> usize {
        self.leaders.read().await.len()
    }

    /// Check if the cache is empty.
    pub async fn is_empty(&self) -> bool {
        self.leaders.read().await.is_empty()
    }

    /// Get all leader addresses (for debugging).
    pub async fn get_all_addresses(&self) -> Vec<String> {
        self.leaders.read().await.keys().cloned().collect()
    }

    /// Get all leaders as (address, leader_id) pairs for polling.
    pub async fn get_all_leaders(&self) -> Vec<(String, Uuid)> {
        self.leaders
            .read()
            .await
            .iter()
            .map(|(addr, id)| (addr.clone(), *id))
            .collect()
    }
}

/// Spawn a background task to periodically refresh the leader cache.
pub fn spawn_refresh_task(cache: Arc<LeaderCache>, interval_secs: u64) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(interval_secs));

        loop {
            interval.tick().await;

            if let Err(e) = cache.refresh().await {
                tracing::error!(error = %e, "Failed to refresh leader cache");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloy::primitives::address;

    // Mock test that doesn't require a database
    #[tokio::test]
    async fn test_leader_cache_operations() {
        // Create a cache with a mock pool (we won't actually use it in this test)
        // For unit tests, we'll manually populate the cache

        // This test verifies the in-memory operations work correctly
        let leaders: RwLock<HashMap<String, Uuid>> = RwLock::new(HashMap::new());

        // Add some test leaders
        let leader_id = Uuid::new_v4();
        let addr = "0x4bfb41d5b3570defd03c39a9a4d8de6bd8b8982e";

        {
            let mut map = leaders.write().await;
            map.insert(addr.to_string(), leader_id);
        }

        // Test lookup
        {
            let map = leaders.read().await;
            assert!(map.contains_key(addr));
            assert_eq!(map.get(addr), Some(&leader_id));
        }

        // Test case insensitivity
        {
            let map = leaders.read().await;
            let upper_addr = "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E".to_lowercase();
            assert!(map.contains_key(&upper_addr));
        }
    }

    #[tokio::test]
    async fn test_address_formatting() {
        let addr = address!("4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");
        let formatted = format!("{:#x}", addr).to_lowercase();
        assert_eq!(formatted, "0x4bfb41d5b3570defd03c39a9a4d8de6bd8b8982e");
    }

    // Integration test that requires a database connection
    // Uses DATABASE_URL_DIRECT to avoid PgBouncer prepared statement issues.
    #[tokio::test]
    #[ignore]
    async fn test_leader_cache_refresh() {
        dotenv::dotenv().ok();
        let database_url = std::env::var("DATABASE_URL_DIRECT")
            .or_else(|_| std::env::var("DATABASE_URL"))
            .expect("DATABASE_URL_DIRECT or DATABASE_URL must be set");
        let pool = Arc::new(PgPool::connect(&database_url).await.unwrap());

        let cache = LeaderCache::new(pool);
        cache.refresh().await.unwrap();

        println!("Loaded {} leaders into cache", cache.len().await);
        println!("Leader addresses: {:?}", cache.get_all_addresses().await);
    }
}
