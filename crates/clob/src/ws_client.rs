//! WebSocket client trait for CLOB real-time updates.

use async_trait::async_trait;
use futures::Stream;
use std::pin::Pin;

use crate::error::ClobError;
use crate::types::{WsConnectionState, WsMessage};

/// Type alias for a boxed stream of WebSocket messages.
pub type WsMessageStream = Pin<Box<dyn Stream<Item = Result<WsMessage, ClobError>> + Send>>;

/// Configuration for WebSocket client.
#[derive(Debug, Clone)]
pub struct WsConfig {
    /// WebSocket URL to connect to.
    pub url: String,
    /// Ping interval in seconds.
    pub ping_interval_secs: u64,
    /// Connection timeout in seconds.
    pub connect_timeout_secs: u64,
    /// Reconnect delay in seconds.
    pub reconnect_delay_secs: u64,
    /// Maximum reconnect attempts (0 = infinite).
    pub max_reconnect_attempts: u32,
}

impl Default for WsConfig {
    fn default() -> Self {
        Self {
            url: "wss://ws-subscriptions-clob.polymarket.com/ws/market".to_string(),
            ping_interval_secs: 30,
            connect_timeout_secs: 10,
            reconnect_delay_secs: 5,
            max_reconnect_attempts: 0, // infinite
        }
    }
}

impl WsConfig {
    /// Create a new config with a custom URL.
    pub fn with_url(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            ..Default::default()
        }
    }

    /// Set the ping interval.
    pub fn ping_interval(mut self, secs: u64) -> Self {
        self.ping_interval_secs = secs;
        self
    }

    /// Set the connection timeout.
    pub fn connect_timeout(mut self, secs: u64) -> Self {
        self.connect_timeout_secs = secs;
        self
    }

    /// Set the reconnect delay.
    pub fn reconnect_delay(mut self, secs: u64) -> Self {
        self.reconnect_delay_secs = secs;
        self
    }

    /// Set the maximum reconnect attempts.
    pub fn max_reconnect_attempts(mut self, attempts: u32) -> Self {
        self.max_reconnect_attempts = attempts;
        self
    }
}

/// Async trait for CLOB WebSocket client operations.
///
/// This trait defines the interface for connecting to and receiving messages
/// from the Polymarket CLOB WebSocket API.
#[async_trait]
pub trait ClobWsClient: Send + Sync {
    /// Connect to the WebSocket server.
    ///
    /// # Returns
    /// Result indicating success or connection error
    async fn connect(&mut self) -> Result<(), ClobError>;

    /// Disconnect from the WebSocket server.
    async fn disconnect(&mut self) -> Result<(), ClobError>;

    /// Subscribe to market updates for the given token IDs.
    ///
    /// # Arguments
    /// * `token_ids` - List of token IDs to subscribe to
    ///
    /// # Returns
    /// Result indicating success or subscription error
    async fn subscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError>;

    /// Subscribe to user updates for the given token IDs.
    ///
    /// # Arguments
    /// * `token_ids` - List of token IDs to subscribe to
    ///
    /// # Returns
    /// Result indicating success or subscription error
    async fn subscribe_user(&mut self, token_ids: Vec<String>) -> Result<(), ClobError>;

    /// Unsubscribe from market updates for the given token IDs.
    ///
    /// # Arguments
    /// * `token_ids` - List of token IDs to unsubscribe from
    ///
    /// # Returns
    /// Result indicating success or error
    async fn unsubscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError>;

    /// Get the current connection state.
    fn connection_state(&self) -> WsConnectionState;

    /// Check if the client is currently connected.
    fn is_connected(&self) -> bool {
        self.connection_state() == WsConnectionState::Connected
    }

    /// Get a stream of incoming messages.
    ///
    /// Returns a stream that yields messages as they are received from the server.
    /// The stream will yield errors if there are connection issues.
    fn message_stream(&mut self) -> Result<WsMessageStream, ClobError>;
}

/// Statistics for WebSocket client.
#[derive(Debug, Clone, Default)]
pub struct WsStats {
    /// Number of messages received.
    pub messages_received: u64,
    /// Number of messages sent.
    pub messages_sent: u64,
    /// Number of connection attempts.
    pub connection_attempts: u64,
    /// Number of successful reconnections.
    pub reconnections: u64,
    /// Number of errors encountered.
    pub errors: u64,
    /// Last error message (if any).
    pub last_error: Option<String>,
}

impl WsStats {
    /// Create a new stats instance.
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a message received.
    pub fn record_received(&mut self) {
        self.messages_received += 1;
    }

    /// Record a message sent.
    pub fn record_sent(&mut self) {
        self.messages_sent += 1;
    }

    /// Record a connection attempt.
    pub fn record_connection_attempt(&mut self) {
        self.connection_attempts += 1;
    }

    /// Record a reconnection.
    pub fn record_reconnection(&mut self) {
        self.reconnections += 1;
    }

    /// Record an error.
    pub fn record_error(&mut self, error: impl Into<String>) {
        self.errors += 1;
        self.last_error = Some(error.into());
    }

    /// Reset statistics.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ==================== WsConfig Tests ====================

    #[test]
    fn test_ws_config_default() {
        let config = WsConfig::default();
        assert!(config.url.contains("polymarket.com"));
        assert_eq!(config.ping_interval_secs, 30);
        assert_eq!(config.connect_timeout_secs, 10);
        assert_eq!(config.reconnect_delay_secs, 5);
        assert_eq!(config.max_reconnect_attempts, 0);
    }

    #[test]
    fn test_ws_config_with_url() {
        let config = WsConfig::with_url("wss://test.example.com");
        assert_eq!(config.url, "wss://test.example.com");
        // Other values should be default
        assert_eq!(config.ping_interval_secs, 30);
    }

    #[test]
    fn test_ws_config_builder_pattern() {
        let config = WsConfig::with_url("wss://test.example.com")
            .ping_interval(60)
            .connect_timeout(30)
            .reconnect_delay(10)
            .max_reconnect_attempts(5);

        assert_eq!(config.url, "wss://test.example.com");
        assert_eq!(config.ping_interval_secs, 60);
        assert_eq!(config.connect_timeout_secs, 30);
        assert_eq!(config.reconnect_delay_secs, 10);
        assert_eq!(config.max_reconnect_attempts, 5);
    }

    #[test]
    fn test_ws_config_clone() {
        let config = WsConfig::default();
        let cloned = config.clone();
        assert_eq!(config.url, cloned.url);
        assert_eq!(config.ping_interval_secs, cloned.ping_interval_secs);
    }

    // ==================== WsStats Tests ====================

    #[test]
    fn test_ws_stats_default() {
        let stats = WsStats::default();
        assert_eq!(stats.messages_received, 0);
        assert_eq!(stats.messages_sent, 0);
        assert_eq!(stats.connection_attempts, 0);
        assert_eq!(stats.reconnections, 0);
        assert_eq!(stats.errors, 0);
        assert!(stats.last_error.is_none());
    }

    #[test]
    fn test_ws_stats_new() {
        let stats = WsStats::new();
        assert_eq!(stats.messages_received, 0);
    }

    #[test]
    fn test_ws_stats_record_received() {
        let mut stats = WsStats::new();
        stats.record_received();
        stats.record_received();
        assert_eq!(stats.messages_received, 2);
    }

    #[test]
    fn test_ws_stats_record_sent() {
        let mut stats = WsStats::new();
        stats.record_sent();
        assert_eq!(stats.messages_sent, 1);
    }

    #[test]
    fn test_ws_stats_record_connection_attempt() {
        let mut stats = WsStats::new();
        stats.record_connection_attempt();
        stats.record_connection_attempt();
        assert_eq!(stats.connection_attempts, 2);
    }

    #[test]
    fn test_ws_stats_record_reconnection() {
        let mut stats = WsStats::new();
        stats.record_reconnection();
        assert_eq!(stats.reconnections, 1);
    }

    #[test]
    fn test_ws_stats_record_error() {
        let mut stats = WsStats::new();
        stats.record_error("connection failed");
        assert_eq!(stats.errors, 1);
        assert_eq!(stats.last_error, Some("connection failed".to_string()));

        stats.record_error("timeout");
        assert_eq!(stats.errors, 2);
        assert_eq!(stats.last_error, Some("timeout".to_string()));
    }

    #[test]
    fn test_ws_stats_reset() {
        let mut stats = WsStats::new();
        stats.record_received();
        stats.record_sent();
        stats.record_error("test error");

        assert!(stats.messages_received > 0);
        assert!(stats.errors > 0);

        stats.reset();

        assert_eq!(stats.messages_received, 0);
        assert_eq!(stats.messages_sent, 0);
        assert_eq!(stats.errors, 0);
        assert!(stats.last_error.is_none());
    }

    #[test]
    fn test_ws_stats_clone() {
        let mut stats = WsStats::new();
        stats.record_received();
        stats.record_error("test");

        let cloned = stats.clone();
        assert_eq!(stats.messages_received, cloned.messages_received);
        assert_eq!(stats.last_error, cloned.last_error);
    }

    // ==================== Trait Tests ====================

    // Verify the trait is object-safe
    fn _assert_trait_object_safe(_client: &dyn ClobWsClient) {}

    #[test]
    fn test_ws_trait_is_send_sync() {
        fn _assert_send_sync<T: Send + Sync + ?Sized>() {}
        _assert_send_sync::<dyn ClobWsClient>();
    }
}
