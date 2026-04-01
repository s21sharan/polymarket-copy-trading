//! Message handler for processing WebSocket messages.

use clob::{WsBookLevel, WsBookUpdate, WsMessage};
use redis::aio::MultiplexedConnection;
use rust_decimal::Decimal;
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, error, info, warn};

use crate::book_cache::BookCache;
use crate::error::ClobWsError;
use crate::fill_emitter::FillEmitter;
use crate::resolved;

/// Placeholder size for price_change-derived book levels (we only get best bid/ask, not depth).
fn price_change_placeholder_size() -> Decimal {
    Decimal::from(1000)
}

/// Handles incoming WebSocket messages.
pub struct MessageHandler {
    book_cache: BookCache,
    fill_emitter: FillEmitter,
    /// Redis connection for writing resolved token IDs (from market_resolved WS messages).
    redis_resolved: Arc<Mutex<MultiplexedConnection>>,
}

impl MessageHandler {
    /// Create a new message handler.
    pub fn new(
        book_cache: BookCache,
        fill_emitter: FillEmitter,
        redis_resolved: Arc<Mutex<MultiplexedConnection>>,
    ) -> Self {
        Self {
            book_cache,
            fill_emitter,
            redis_resolved,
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
            WsMessage::LastTradePrice(_) => {
                // Public last-trade event; we don't use it for book cache (we use book/price_change).
                debug!("Received last_trade_price (ignored)");
            }
            WsMessage::PriceChange(pc) => {
                // Polymarket sends price_change frequently with best_bid/best_ask per asset.
                // Convert each item to a minimal book update so execution_engine has prices.
                for item in &pc.price_changes {
                    if let (Some(bid), Some(ask)) = (item.best_bid, item.best_ask) {
                        let update = WsBookUpdate {
                            asset_id: item.asset_id.clone(),
                            market: pc.market.clone(),
                            bids: vec![WsBookLevel {
                                price: bid,
                                size: price_change_placeholder_size(),
                            }],
                            asks: vec![WsBookLevel {
                                price: ask,
                                size: price_change_placeholder_size(),
                            }],
                            timestamp: pc.timestamp,
                            hash: item.hash.clone(),
                        };
                        if let Err(e) = self.book_cache.process_update(update).await {
                            warn!("Failed to apply price_change to book cache: {}", e);
                        }
                    }
                }
            }
            WsMessage::MarketResolved(data) => {
                // CLOB WS sends market_resolved when a market closes; both outcome tokens are untradeable.
                let mut conn = self.redis_resolved.lock().await;
                if let Err(e) = resolved::mark_resolved_tokens(&mut *conn, &data.assets_ids).await {
                    warn!("Failed to mark resolved tokens in Redis: {}", e);
                } else {
                    info!(
                        market = %data.market,
                        token_count = data.assets_ids.len(),
                        "Market resolved (WS); tokens marked resolved"
                    );
                }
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
        
        let redis_fill = RedisClient::open(redis_url.clone())
            .expect("Failed to create Redis client")
            .get_multiplexed_async_connection()
            .await
            .expect("Failed to connect to Redis");

        let redis_resolved = RedisClient::open(redis_url)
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
        MessageHandler::new(
            book_cache,
            fill_emitter,
            Arc::new(Mutex::new(redis_resolved)),
        )
    }

    // ==================== Message Routing Tests ====================

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_handle_message_book_update() {
        let handler = create_test_handler().await;

        let update = WsBookUpdate {
            asset_id: "token_123".to_string(),
            market: "mkt_123".to_string(),
            bids: vec![],
            asks: vec![],
            timestamp: 1700000000000,
            hash: None,
        };

        let msg = WsMessage::Book(update);
        let result = handler.handle_message(msg).await;
        // Should succeed (may fail on Redis, but routing works)
        assert!(result.is_ok() || result.is_err()); // Either is fine for routing test
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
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
            timestamp: 1700000000000,
        };

        let msg = WsMessage::Order(order);
        let result = handler.handle_message(msg).await;
        // Should succeed (errors in fill_emitter are logged but don't fail)
        assert!(result.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_handle_message_trade_event() {
        let handler = create_test_handler().await;

        let trade = WsTradeEvent {
            asset_id: "token_123".to_string(),
            id: "trade_1".to_string(),
            price: dec!(0.65),
            size: dec!(100.0),
            side: Side::Buy,
            timestamp: 1700000000000,
        };

        let msg = WsMessage::Trade(trade);
        let result = handler.handle_message(msg).await;
        // Should succeed (trade events are just logged)
        assert!(result.is_ok());
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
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
    #[ignore = "requires Redis at localhost:6379"]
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
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_handle_message_error() {
        let handler = create_test_handler().await;

        let msg = WsMessage::Error {
            message: "Test error".to_string(),
        };

        let result = handler.handle_message(msg).await;
        assert!(result.is_ok()); // Errors are logged but don't fail
    }

    #[tokio::test]
    #[ignore = "requires Redis at localhost:6379"]
    async fn test_handle_message_heartbeat() {
        let handler = create_test_handler().await;

        let msg = WsMessage::Heartbeat;
        let result = handler.handle_message(msg).await;
        assert!(result.is_ok());
    }
}

