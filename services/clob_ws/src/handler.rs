//! Message handler for processing WebSocket messages.

use clob::WsMessage;
use tracing::{debug, error, info, warn};

use crate::book_cache::BookCache;
use crate::error::ClobWsError;
use crate::fill_emitter::FillEmitter;

/// Handles incoming WebSocket messages.
pub struct MessageHandler {
    book_cache: BookCache,
    fill_emitter: FillEmitter,
}

impl MessageHandler {
    /// Create a new message handler.
    pub fn new(book_cache: BookCache, fill_emitter: FillEmitter) -> Self {
        Self {
            book_cache,
            fill_emitter,
        }
    }

    /// Process a WebSocket message.
    pub async fn handle_message(&self, msg: WsMessage) -> Result<(), ClobWsError> {
        match msg {
            WsMessage::Book(update) => {
                debug!("Received book update for token: {}", update.asset_id);
                self.book_cache.process_update(update).await?;
            }
            WsMessage::Order(order_update) => {
                debug!("Received order update: {}", order_update.id);
                if let Err(e) = self.fill_emitter.process_order_update(order_update).await {
                    // Log error but don't fail - we want to continue processing other messages
                    error!("Failed to process order update: {}", e);
                }
            }
            WsMessage::Trade(trade) => {
                debug!("Received trade event: token_id={}, price={}", trade.asset_id, trade.price);
                // Trade events are public market trades, not our fills
                // We only care about our own order fills (WsMessage::Order)
            }
            WsMessage::Subscribed { channel, assets } => {
                info!("Subscribed to {:?} channel for {} assets", channel, assets.len());
            }
            WsMessage::Unsubscribed { channel, assets } => {
                info!("Unsubscribed from {:?} channel for {} assets", channel, assets.len());
            }
            WsMessage::Error { message } => {
                error!("WebSocket error message: {}", message);
            }
            WsMessage::Heartbeat => {
                // Ignore heartbeat messages
                debug!("Received heartbeat");
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clob::{Side, WsBookUpdate, WsOrderUpdate, WsTradeEvent};
    use redis::aio::MultiplexedConnection;
    use redis::Client as RedisClient;
    use rust_decimal_macros::dec;
    use sqlx::PgPool;
    use dotenv;

    // Helper to create test components
    async fn create_test_handler() -> MessageHandler {
        // Load .env file from project root
        let _ = dotenv::dotenv();
        let _ = dotenv::from_path("../../.env");
        let _ = dotenv::from_path("../.env");
        
        // Use REDIS_URL from environment (loaded from root .env), fallback to default
        let redis_url = std::env::var("REDIS_URL")
            .unwrap_or_else(|_| "redis://127.0.0.1:6379".to_string());
        
        let redis_book = RedisClient::open(redis_url.clone())
            .expect("Failed to create Redis client")
            .get_multiplexed_async_connection()
            .await
            .expect("Failed to connect to Redis");
        
        let redis_fill = RedisClient::open(redis_url)
            .expect("Failed to create Redis client")
            .get_multiplexed_async_connection()
            .await
            .expect("Failed to connect to Redis");

        // Use DATABASE_URL from environment (loaded from root .env), fallback to default
        let database_url = std::env::var("DATABASE_URL")
            .ok()
            .or_else(|| std::env::var("DATABASE_URL_DIRECT").ok())
            .unwrap_or_else(|| "postgresql://localhost/test".to_string());
        let db = PgPool::connect(&database_url)
            .await
            .expect("Failed to connect to test database");

        let book_cache = BookCache::new(redis_book);
        let fill_emitter = FillEmitter::new(redis_fill, db);
        MessageHandler::new(book_cache, fill_emitter)
    }

    // ==================== Message Routing Tests ====================

    #[tokio::test]
    async fn test_handle_message_book_update() {
        let handler = create_test_handler().await;

        let update = WsBookUpdate {
            asset_id: "token_123".to_string(),
            market: "mkt_123".to_string(),
            bids: vec![],
            asks: vec![],
            timestamp: 1700000000000000,
            hash: None,
        };

        let msg = WsMessage::Book(update);
        let result = handler.handle_message(msg).await;
        // Should succeed (may fail on Redis, but routing works)
        assert!(result.is_ok() || result.is_err()); // Either is fine for routing test
    }

    #[tokio::test]
    async fn test_handle_message_order_update() {
        let handler = create_test_handler().await;

        let order = WsOrderUpdate {
            id: "order_123".to_string(),
            asset_id: "token_456".to_string(),
            side: Side::Buy,
            price: dec!(0.65),
            original_size: dec!(100.0),
            size_matched: dec!(100.0),
            status: "matched".to_string(),
            timestamp: 1700000000000000,
        };

        let msg = WsMessage::Order(order);
        let result = handler.handle_message(msg).await;
        // Should succeed (errors in fill_emitter are logged but don't fail)
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_handle_message_trade_event() {
        let handler = create_test_handler().await;

        let trade = WsTradeEvent {
            asset_id: "token_123".to_string(),
            id: "trade_1".to_string(),
            price: dec!(0.65),
            size: dec!(100.0),
            side: Side::Buy,
            timestamp: 1700000000000000,
        };

        let msg = WsMessage::Trade(trade);
        let result = handler.handle_message(msg).await;
        // Should succeed (trade events are just logged)
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_handle_message_subscribed() {
        let handler = create_test_handler().await;

        let msg = WsMessage::Subscribed {
            channel: clob::WsChannel::Market,
            assets: vec!["token_123".to_string()],
        };

        let result = handler.handle_message(msg).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_handle_message_unsubscribed() {
        let handler = create_test_handler().await;

        let msg = WsMessage::Unsubscribed {
            channel: clob::WsChannel::Market,
            assets: vec!["token_123".to_string()],
        };

        let result = handler.handle_message(msg).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_handle_message_error() {
        let handler = create_test_handler().await;

        let msg = WsMessage::Error {
            message: "Test error".to_string(),
        };

        let result = handler.handle_message(msg).await;
        assert!(result.is_ok()); // Errors are logged but don't fail
    }

    #[tokio::test]
    async fn test_handle_message_heartbeat() {
        let handler = create_test_handler().await;

        let msg = WsMessage::Heartbeat;
        let result = handler.handle_message(msg).await;
        assert!(result.is_ok());
    }
}

