//! Book cache manager for maintaining order book state and updating Redis.

use clob::{BookLevel, BookSnapshot, WsBookUpdate};
use redis::AsyncCommands;
use redis::aio::MultiplexedConnection;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, error};

use crate::error::ClobWsError;

/// Manages in-memory book state and Redis cache updates.
pub struct BookCache {
    /// In-memory book snapshots per token.
    books: Arc<Mutex<HashMap<String, BookSnapshot>>>,
    /// Redis connection for cache updates.
    redis: Arc<Mutex<MultiplexedConnection>>,
}

impl BookCache {
    /// Create a new book cache manager.
    pub fn new(redis: MultiplexedConnection) -> Self {
        Self {
            books: Arc::new(Mutex::new(HashMap::new())),
            redis: Arc::new(Mutex::new(redis)),
        }
    }

    /// Process a book update from WebSocket.
    pub async fn process_update(&self, update: WsBookUpdate) -> Result<(), ClobWsError> {
        let mut books = self.books.lock().await;
        
        // Get or create book snapshot for this token
        let book = books.entry(update.asset_id.clone())
            .or_insert_with(|| BookSnapshot::new(update.asset_id.clone()));

        // Apply bid level changes
        for bid_level in &update.bids {
            if bid_level.is_removal() {
                // Remove level with this price
                book.bids.retain(|l| l.price != bid_level.price);
            } else {
                // Update or add level
                if let Some(existing) = book.bids.iter_mut().find(|l| l.price == bid_level.price) {
                    existing.size = bid_level.size;
                } else {
                    book.bids.push(BookLevel::new(bid_level.price, bid_level.size));
                }
            }
        }

        // Apply ask level changes
        for ask_level in &update.asks {
            if ask_level.is_removal() {
                // Remove level with this price
                book.asks.retain(|l| l.price != ask_level.price);
            } else {
                // Update or add level
                if let Some(existing) = book.asks.iter_mut().find(|l| l.price == ask_level.price) {
                    existing.size = ask_level.size;
                } else {
                    book.asks.push(BookLevel::new(ask_level.price, ask_level.size));
                }
            }
        }

        // Re-sort bids (descending) and asks (ascending)
        book.bids.sort_by(|a, b| b.price.cmp(&a.price));
        book.asks.sort_by(|a, b| a.price.cmp(&b.price));

        // Update timestamp
        book.timestamp_ms = update.timestamp_ms();

        // Update Redis cache
        self.update_redis_cache(&update.asset_id, book).await?;

        debug!(
            "Updated book for token {}: best_bid={:?}, best_ask={:?}",
            update.asset_id,
            book.best_bid(),
            book.best_ask()
        );

        Ok(())
    }

    /// Update Redis cache with current book state.
    /// Uses trimmed token_id so the key matches execution_engine lookups (plan token_ids may have whitespace).
    async fn update_redis_cache(
        &self,
        token_id: &str,
        book: &BookSnapshot,
    ) -> Result<(), ClobWsError> {
        let token_id = token_id.trim();
        let cache_key = format!("book:{}", token_id);

        // Extract best bid/ask
        let best_bid_price = book.best_bid()
            .map(|l| l.price.to_string())
            .unwrap_or_else(|| "".to_string());
        
        let best_bid_size = book.best_bid()
            .map(|l| l.size.to_string())
            .unwrap_or_else(|| "".to_string());
        
        let best_ask_price = book.best_ask()
            .map(|l| l.price.to_string())
            .unwrap_or_else(|| "".to_string());
        
        let best_ask_size = book.best_ask()
            .map(|l| l.size.to_string())
            .unwrap_or_else(|| "".to_string());

        let timestamp_ms = book.timestamp_ms.to_string();

        // Update Redis hash using individual hset calls
        {
            let mut redis = self.redis.lock().await;
            let _: i32 = redis.hset(&cache_key, "best_bid_price", best_bid_price.as_str()).await
                .map_err(|e| {
                    error!("Failed to update Redis cache for {}: {}", cache_key, e);
                    ClobWsError::Redis(e)
                })?;
            let _: i32 = redis.hset(&cache_key, "best_bid_size", best_bid_size.as_str()).await
                .map_err(|e| {
                    error!("Failed to update Redis cache for {}: {}", cache_key, e);
                    ClobWsError::Redis(e)
                })?;
            let _: i32 = redis.hset(&cache_key, "best_ask_price", best_ask_price.as_str()).await
                .map_err(|e| {
                    error!("Failed to update Redis cache for {}: {}", cache_key, e);
                    ClobWsError::Redis(e)
                })?;
            let _: i32 = redis.hset(&cache_key, "best_ask_size", best_ask_size.as_str()).await
                .map_err(|e| {
                    error!("Failed to update Redis cache for {}: {}", cache_key, e);
                    ClobWsError::Redis(e)
                })?;
            let _: i32 = redis.hset(&cache_key, "timestamp_ms", timestamp_ms.as_str()).await
                .map_err(|e| {
                    error!("Failed to update Redis cache for {}: {}", cache_key, e);
                    ClobWsError::Redis(e)
                })?;
        }

        debug!("Updated Redis cache: {}", cache_key);

        Ok(())
    }

    /// Get current book snapshot for a token (for testing/debugging).
    #[allow(dead_code)]
    pub async fn get_book(&self, token_id: &str) -> Option<BookSnapshot> {
        let books = self.books.lock().await;
        books.get(token_id).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clob::WsBookLevel;
    use redis::aio::MultiplexedConnection;
    use redis::Client as RedisClient;
    use rust_decimal_macros::dec;
    use dotenv;

    // Helper to create a test Redis connection
    async fn create_test_redis() -> MultiplexedConnection {
        // Load .env file from project root
        // dotenv searches from current dir up to root, so this should work
        let _ = dotenv::dotenv();
        // Also try explicit paths in case we're in a subdirectory
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        // Use REDIS_URL from environment (loaded from root .env), fallback to default
        let redis_url = std::env::var("REDIS_URL")
            .unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());
        
        let client = RedisClient::open(redis_url)
            .expect("Failed to create Redis client");
        client
            .get_multiplexed_async_connection()
            .await
            .expect("Failed to connect to Redis")
    }

    // Helper to create a test book update
    fn create_test_book_update(
        asset_id: &str,
        bids: Vec<(&str, &str)>,
        asks: Vec<(&str, &str)>,
    ) -> WsBookUpdate {
        use rust_decimal::Decimal;
        use std::str::FromStr;

        WsBookUpdate {
            asset_id: asset_id.to_string(),
            market: "test_market".to_string(),
            bids: bids
                .into_iter()
                .map(|(price, size)| WsBookLevel {
                    price: Decimal::from_str(price).unwrap(),
                    size: Decimal::from_str(size).unwrap(),
                })
                .collect(),
            asks: asks
                .into_iter()
                .map(|(price, size)| WsBookLevel {
                    price: Decimal::from_str(price).unwrap(),
                    size: Decimal::from_str(size).unwrap(),
                })
                .collect(),
            timestamp: 1700000000000, // milliseconds (Polymarket format)
            hash: None,
        }
    }

    // ==================== Book State Management Tests ====================

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_update_creates_new_book() {
        let redis = create_test_redis().await;
        let cache = BookCache::new(redis);

        let update = create_test_book_update("token_123", vec![("0.60", "100.0")], vec![("0.65", "150.0")]);

        // Process update (may fail on Redis, but book state should be updated)
        let _ = cache.process_update(update).await;

        // Check book state
        let book = cache.get_book("token_123").await;
        assert!(book.is_some());
        let book = book.unwrap();
        assert_eq!(book.token_id, "token_123");
        assert_eq!(book.bids.len(), 1);
        assert_eq!(book.asks.len(), 1);
        assert_eq!(book.best_bid().unwrap().price, dec!(0.60));
        assert_eq!(book.best_ask().unwrap().price, dec!(0.65));
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_update_applies_incremental_changes() {
        let redis = create_test_redis().await;
        let cache = BookCache::new(redis);

        // Initial update
        let update1 = create_test_book_update("token_123", vec![("0.60", "100.0")], vec![("0.65", "150.0")]);
        let _ = cache.process_update(update1).await;

        // Incremental update - update existing level
        let update2 = create_test_book_update("token_123", vec![("0.60", "200.0")], vec![]);
        let _ = cache.process_update(update2).await;

        let book = cache.get_book("token_123").await.unwrap();
        assert_eq!(book.best_bid().unwrap().size, dec!(200.0));
        assert_eq!(book.best_ask().unwrap().size, dec!(150.0)); // Unchanged
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_update_removes_levels() {
        let redis = create_test_redis().await;
        let cache = BookCache::new(redis);

        // Initial update with multiple levels
        let update1 = create_test_book_update(
            "token_123",
            vec![("0.60", "100.0"), ("0.59", "200.0")],
            vec![("0.65", "150.0"), ("0.66", "250.0")],
        );
        let _ = cache.process_update(update1).await;

        // Remove a level by setting size to 0
        let update2 = create_test_book_update("token_123", vec![("0.60", "0.0")], vec![]);
        let _ = cache.process_update(update2).await;

        let book = cache.get_book("token_123").await.unwrap();
        assert_eq!(book.bids.len(), 1); // Only 0.59 remains
        assert_eq!(book.best_bid().unwrap().price, dec!(0.59));
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_update_sorts_levels() {
        let redis = create_test_redis().await;
        let cache = BookCache::new(redis);

        // Add levels in wrong order
        let update = create_test_book_update(
            "token_123",
            vec![("0.59", "200.0"), ("0.60", "100.0")], // Should be sorted descending
            vec![("0.66", "250.0"), ("0.65", "150.0")], // Should be sorted ascending
        );
        let _ = cache.process_update(update).await;

        let book = cache.get_book("token_123").await.unwrap();
        // Bids should be sorted descending (best first)
        assert_eq!(book.bids[0].price, dec!(0.60));
        assert_eq!(book.bids[1].price, dec!(0.59));
        // Asks should be sorted ascending (best first)
        assert_eq!(book.asks[0].price, dec!(0.65));
        assert_eq!(book.asks[1].price, dec!(0.66));
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_get_book_returns_none_for_unknown_token() {
        let redis = create_test_redis().await;
        let cache = BookCache::new(redis);

        let book = cache.get_book("unknown_token").await;
        assert!(book.is_none());
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_update_updates_timestamp() {
        let redis = create_test_redis().await;
        let cache = BookCache::new(redis);

        let update = create_test_book_update("token_123", vec![("0.60", "100.0")], vec![("0.65", "150.0")]);
        let _ = cache.process_update(update).await;

        let book = cache.get_book("token_123").await.unwrap();
        assert_eq!(book.timestamp_ms, 1700000000000); // Converted from microseconds
    }
}

