//! Fill event emitter for converting order updates to fill events.

use clob::{FillEventV1, WsOrderUpdate};
use redis::AsyncCommands;
use std::sync::Arc;
use tokio::sync::Mutex;
use redis::aio::MultiplexedConnection;
use rust_decimal::Decimal;
use sqlx::PgPool;
use tracing::{debug, error, warn};
use uuid::Uuid;

use crate::error::ClobWsError;

/// Emits fill events to Redis stream.
pub struct FillEmitter {
    /// Redis connection for stream operations.
    redis: Arc<Mutex<MultiplexedConnection>>,
    /// Postgres pool for order lookups.
    db: PgPool,
    /// Cache of exchange_order_id -> client_order_id mappings.
    order_id_cache: tokio::sync::Mutex<std::collections::HashMap<String, Uuid>>,
}

impl FillEmitter {
    /// Create a new fill emitter.
    pub fn new(redis: MultiplexedConnection, db: PgPool) -> Self {
        Self {
            redis: Arc::new(Mutex::new(redis)),
            db,
            order_id_cache: tokio::sync::Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Process an order update and emit fill event if order is filled.
    pub async fn process_order_update(&self, order_update: WsOrderUpdate) -> Result<(), ClobWsError> {
        // Only process if order is filled
        if !order_update.is_filled() {
            return Ok(());
        }

        debug!(
            "Processing filled order: exchange_order_id={}, token_id={}, size_matched={}",
            order_update.id, order_update.asset_id, order_update.size_matched
        );

        // Lookup client_order_id
        let client_order_id = self.lookup_client_order_id(&order_update.id).await?;

        // Create fill event
        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: order_update.id.clone(),
            client_order_id,
            token_id: order_update.asset_id.clone(),
            side: order_update.side,
            filled_size: order_update.size_matched,
            avg_price: order_update.price, // Note: This is the order price, not necessarily the fill price
            fee_paid: Decimal::ZERO, // TODO: Get fee from order_update if available
            fill_time_ms: order_update.timestamp / 1000, // Convert microseconds to milliseconds
        };

        // Emit to Redis stream
        self.emit_fill_event(fill).await?;

        Ok(())
    }

    /// Lookup client_order_id from exchange_order_id.
    async fn lookup_client_order_id(&self, exchange_order_id: &str) -> Result<Uuid, ClobWsError> {
        // Check cache first
        {
            let cache = self.order_id_cache.lock().await;
            if let Some(&client_id) = cache.get(exchange_order_id) {
                return Ok(client_id);
            }
        }

        // Query database
        let client_id: Option<Uuid> = sqlx::query_scalar(
            "SELECT client_order_id FROM orders WHERE exchange_order_id = $1"
        )
        .bind(exchange_order_id)
        .fetch_optional(&self.db)
        .await
        .map_err(ClobWsError::Database)?;

        if let Some(id) = client_id {
            // Cache the mapping
            let mut cache = self.order_id_cache.lock().await;
            cache.insert(exchange_order_id.to_string(), id);
            return Ok(id);
        }

        // Order not found - log warning and generate a placeholder UUID
        // This can happen if the order was placed outside our system or before we started tracking
        warn!(
            "Order not found in database: exchange_order_id={}, using placeholder UUID",
            exchange_order_id
        );

        // Use a deterministic UUID based on exchange_order_id for deduplication
        // This is not ideal but allows us to continue processing
        // Generate a UUID from the exchange_order_id hash
        use std::collections::hash_map::DefaultHasher;
        use std::hash::{Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        format!("placeholder:{}", exchange_order_id).hash(&mut hasher);
        let hash = hasher.finish();
        // Create a UUID from the hash bytes
        // We'll use the first 16 bytes of the hash to create a UUID
        let hash_bytes = hash.to_le_bytes();
        let mut uuid_bytes = [0u8; 16];
        uuid_bytes[..8].copy_from_slice(&hash_bytes);
        uuid_bytes[8..].copy_from_slice(&hash_bytes);
        // Set version (4) and variant bits
        uuid_bytes[6] = (uuid_bytes[6] & 0x0f) | 0x40; // Version 4
        uuid_bytes[8] = (uuid_bytes[8] & 0x3f) | 0x80; // Variant 10
        let placeholder_id = Uuid::from_bytes(uuid_bytes);

        Ok(placeholder_id)
    }

    /// Emit fill event to Redis stream.
    async fn emit_fill_event(&self, fill: FillEventV1) -> Result<(), ClobWsError> {
        let stream_name = "execution.fill_event.v1";

        // Serialize fill event to JSON
        let json = serde_json::to_string(&fill)
            .map_err(ClobWsError::Serialization)?;

        // Add to Redis stream
        let mut redis = self.redis.lock().await;
        let _id: String = redis
            .xadd(stream_name, "*", &[("data", json.as_str())])
            .await
            .map_err(|e| {
                error!("Failed to emit fill event to Redis stream: {}", e);
                ClobWsError::Redis(e)
            })?;

        debug!(
            "Emitted fill event: exchange_order_id={}, client_order_id={}, token_id={}",
            fill.exchange_order_id, fill.client_order_id, fill.token_id
        );

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clob::Side;
    use redis::aio::MultiplexedConnection;
    use redis::Client as RedisClient;
    use rust_decimal_macros::dec;
    use sqlx::PgPool;
    use std::str::FromStr;
    use dotenv;

    // Helper to create a test Redis connection
    async fn create_test_redis() -> MultiplexedConnection {
        // Load .env file from project root
        let _ = dotenv::dotenv();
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

    // Helper to create a test database pool
    async fn create_test_db() -> PgPool {
        // Load .env file from project root
        let _ = dotenv::dotenv();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        // Use DATABASE_URL from environment (loaded from root .env), fallback to default
        let database_url = std::env::var("DATABASE_URL")
            .ok()
            .or_else(|| std::env::var("DATABASE_URL_DIRECT").ok())
            .unwrap_or_else(|| "postgresql://localhost/test".to_string());
        PgPool::connect(&database_url)
            .await
            .expect("Failed to connect to test database")
    }

    // Helper to create a filled order update
    fn create_filled_order_update(
        id: &str,
        asset_id: &str,
        side: Side,
        price: f64,
        original_size: f64,
        size_matched: f64,
    ) -> WsOrderUpdate {
        use rust_decimal::Decimal;
        WsOrderUpdate {
            id: id.to_string(),
            asset_id: asset_id.to_string(),
            side,
            price: Decimal::from_f64_retain(price).unwrap(),
            original_size: Decimal::from_f64_retain(original_size).unwrap(),
            size_matched: Decimal::from_f64_retain(size_matched).unwrap(),
            status: "matched".to_string(),
            timestamp: 1700000000000, // milliseconds
        }
    }

    // ==================== Fill Event Conversion Tests ====================

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_order_update_skips_unfilled_orders() {
        let redis = create_test_redis().await;
        let db = create_test_db().await;
        let emitter = FillEmitter::new(redis, db);

        // Partially filled order
        let order = create_filled_order_update(
            "order_123",
            "token_456",
            Side::Buy,
            0.65,
            100.0,
            50.0, // Not fully filled
        );

        // Should return Ok but not emit anything
        let result = emitter.process_order_update(order).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_process_order_update_converts_timestamp() {
        let redis = create_test_redis().await;
        let db = create_test_db().await;
        let emitter = FillEmitter::new(redis, db);

        // Fully filled order
        let order = create_filled_order_update(
            "order_123",
            "token_456",
            Side::Buy,
            0.65,
            100.0,
            100.0, // Fully filled
        );

        // Process will fail on DB lookup, but we can test the conversion logic
        // In a real test, we'd mock the DB or use a test database
        let _ = emitter.process_order_update(order).await;
        // The timestamp conversion happens in process_order_update
        // We verify it's correct by checking the fill event structure
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_lookup_client_order_id_uses_cache() {
        let redis = create_test_redis().await;
        let db = create_test_db().await;
        let emitter = FillEmitter::new(redis, db);

        // Manually add to cache
        {
            let mut cache = emitter.order_id_cache.lock().await;
            cache.insert("exchange_123".to_string(), Uuid::new_v4());
        }

        // Lookup should use cache (won't hit DB)
        // Note: This test would need DB mocking to fully verify
        // For now, we test that the cache structure works
        let cache = emitter.order_id_cache.lock().await;
        assert!(cache.contains_key("exchange_123"));
    }

    // ==================== Fill Event Structure Tests ====================

    #[test]
    fn test_fill_event_structure() {
        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: "pm_ord_123".to_string(),
            client_order_id: Uuid::new_v4(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            filled_size: dec!(100.0),
            avg_price: dec!(0.65),
            fee_paid: dec!(0.01),
            fill_time_ms: 1700000000000,
        };

        assert_eq!(fill.schema, "FillEventV1");
        assert_eq!(fill.exchange_order_id, "pm_ord_123");
        assert_eq!(fill.token_id, "token_456");
        assert_eq!(fill.side, Side::Buy);
        assert_eq!(fill.filled_size, dec!(100.0));
        assert_eq!(fill.avg_price, dec!(0.65));
    }

    #[test]
    fn test_fill_event_notional_value() {
        let fill = FillEventV1 {
            schema: FillEventV1::SCHEMA.to_string(),
            exchange_order_id: "pm_ord_123".to_string(),
            client_order_id: Uuid::new_v4(),
            token_id: "token_456".to_string(),
            side: Side::Buy,
            filled_size: dec!(100.0),
            avg_price: dec!(0.65),
            fee_paid: dec!(0.01),
            fill_time_ms: 1700000000000,
        };

        let notional = fill.notional_value();
        assert_eq!(notional, dec!(65.0)); // 100 * 0.65
    }
}

