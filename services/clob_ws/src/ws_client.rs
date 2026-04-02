//! WebSocket client implementation for Polymarket CLOB.
//!
//! Design: the WebSocket stream is split into a `SplitSink` (writes) and a
//! `SplitStream` (reads) on connect.
//!
//! * The sink is stored behind an `Arc<Mutex>` so it can be shared between
//!   `subscribe_market` / `subscribe_user` calls AND the `message_stream`
//!   unfold (which needs it to send Pong frames in response to server Pings).
//!   The mutex is held for only a single `sink.send(...)` call—never across a
//!   long-running await—so there is no deadlock.
//!
//! * The read half (`SplitStream`) is moved out of the struct in
//!   `message_stream()` and owned directly by the returned unfold stream.
//!   No mutex is held while waiting for the next WebSocket frame, which
//!   eliminates the original deadlock where `subscribe_market` could block
//!   indefinitely waiting for the stream mutex to be released.
//!
//! * `ping()` sends a WebSocket Ping frame via the sink.  If the underlying
//!   TCP connection is dead the send fails immediately, allowing the caller to
//!   detect a zombie connection and reconnect.

use async_trait::async_trait;
use clob::{ClobError, ClobWsClient, WsConfig, WsConnectionState, WsMessage, WsMessageStream, WsOutgoingMessage};
use futures::stream::{SplitSink, SplitStream};
use futures::{SinkExt, StreamExt};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};
use tracing::{debug, error, info, warn};

type WsStream = WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>;

/// Real WebSocket client implementation for Polymarket CLOB.
pub struct RealClobWsClient {
    config: WsConfig,
    /// Logical connection state – updated on connect / disconnect / error.
    state: WsConnectionState,
    /// Write half – shared with the message-stream unfold for Pong responses.
    ws_sink: Arc<Mutex<Option<SplitSink<WsStream, Message>>>>,
    /// Read half – taken once by `message_stream()`; None afterwards.
    ws_read: Option<SplitStream<WsStream>>,
    subscribed_market_tokens: Vec<String>,
    subscribed_user_tokens: Vec<String>,
}

impl RealClobWsClient {
    /// Create a new WebSocket client with the given configuration.
    pub fn new(config: WsConfig) -> Self {
        Self {
            config,
            state: WsConnectionState::Disconnected,
            ws_sink: Arc::new(Mutex::new(None)),
            ws_read: None,
            subscribed_market_tokens: Vec::new(),
            subscribed_user_tokens: Vec::new(),
        }
    }

    /// Send a structured outgoing message via the sink.
    async fn send_message(&self, msg: WsOutgoingMessage) -> Result<(), ClobError> {
        let json = serde_json::to_string(&msg)
            .map_err(|e| ClobError::WebSocket(format!("Failed to serialize message: {}", e)))?;
        let mut guard = self.ws_sink.lock().await;
        if let Some(sink) = guard.as_mut() {
            sink.send(Message::Text(json))
                .await
                .map_err(|e| ClobError::WebSocket(format!("Failed to send message: {}", e)))?;
            debug!("Sent WebSocket message: {:?}", msg);
            Ok(())
        } else {
            Err(ClobError::Connection("Not connected".to_string()))
        }
    }

    /// Send a WebSocket Ping frame.
    ///
    /// Returns an error if the connection is dead or not established, allowing
    /// the caller to detect zombie connections and trigger a reconnect.
    pub async fn ping(&mut self) -> Result<(), ClobError> {
        let mut guard = self.ws_sink.lock().await;
        if let Some(sink) = guard.as_mut() {
            sink.send(Message::Ping(vec![]))
                .await
                .map_err(|e| ClobError::WebSocket(format!("Ping failed: {}", e)))
        } else {
            Err(ClobError::Connection("Not connected".to_string()))
        }
    }
}

#[async_trait]
impl ClobWsClient for RealClobWsClient {
    async fn connect(&mut self) -> Result<(), ClobError> {
        self.state = WsConnectionState::Connecting;

        info!("Connecting to WebSocket: {}", self.config.url);

        match connect_async(&self.config.url).await {
            Ok((ws_stream, _)) => {
                let (sink, read) = ws_stream.split();
                *self.ws_sink.lock().await = Some(sink);
                self.ws_read = Some(read);
                self.state = WsConnectionState::Connected;

                info!("WebSocket connected successfully");

                // Resubscribe to previously-tracked tokens (relevant when
                // `connect` is called on a reused client after a reconnect).
                let market_tokens = self.subscribed_market_tokens.clone();
                if !market_tokens.is_empty() {
                    if let Err(e) = self.subscribe_market(market_tokens).await {
                        warn!("Failed to resubscribe to market tokens: {:?}", e);
                    }
                }

                let user_tokens = self.subscribed_user_tokens.clone();
                if !user_tokens.is_empty() {
                    if let Err(e) = self.subscribe_user(user_tokens).await {
                        warn!("Failed to resubscribe to user tokens: {:?}", e);
                    }
                }

                Ok(())
            }
            Err(e) => {
                self.state = WsConnectionState::Disconnected;
                error!("Failed to connect to WebSocket: {}", e);
                Err(ClobError::Connection(format!("Connection failed: {}", e)))
            }
        }
    }

    async fn disconnect(&mut self) -> Result<(), ClobError> {
        self.state = WsConnectionState::Disconnected;
        self.subscribed_market_tokens.clear();
        self.subscribed_user_tokens.clear();
        self.ws_read = None;

        let mut guard = self.ws_sink.lock().await;
        if let Some(mut sink) = guard.take() {
            let _ = sink.close().await;
            info!("WebSocket disconnected");
        }

        Ok(())
    }

    async fn subscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }

        let is_initial = self.subscribed_market_tokens.is_empty();
        let msg = if is_initial {
            WsOutgoingMessage::InitialMarket(clob::WsInitialMarketRequest::new(token_ids.clone()))
        } else {
            WsOutgoingMessage::Subscribe(clob::WsSubscribeRequest::market(token_ids.clone()))
        };
        self.send_message(msg).await?;

        self.subscribed_market_tokens.extend(token_ids);
        self.subscribed_market_tokens.dedup();

        Ok(())
    }

    async fn subscribe_user(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }

        let msg = WsOutgoingMessage::Subscribe(clob::WsSubscribeRequest::user(token_ids.clone()));
        self.send_message(msg).await?;

        self.subscribed_user_tokens.extend(token_ids);
        self.subscribed_user_tokens.dedup();

        Ok(())
    }

    async fn unsubscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if self.state != WsConnectionState::Connected {
            return Err(ClobError::Connection("Not connected".to_string()));
        }

        let msg =
            WsOutgoingMessage::Unsubscribe(clob::WsUnsubscribeRequest::market(token_ids.clone()));
        self.send_message(msg).await?;

        self.subscribed_market_tokens
            .retain(|id| !token_ids.contains(id));

        Ok(())
    }

    fn connection_state(&self) -> WsConnectionState {
        self.state
    }

    /// Return a stream of decoded `WsMessage` items.
    ///
    /// Moves the read half out of the struct; the sink remains available for
    /// `subscribe_market` / `subscribe_user` / `ping` calls while the stream
    /// is alive.  Pong responses to server Pings are sent via the shared sink
    /// (held only for the duration of the single `sink.send()` call).
    fn message_stream(&mut self) -> Result<WsMessageStream, ClobError> {
        let ws_read = self.ws_read.take().ok_or_else(|| {
            ClobError::Connection("Not connected or stream already consumed".to_string())
        })?;

        // Clone the Arc so the unfold can send Pong frames without holding the
        // mutex across the long-running `ws_read.next().await`.
        let sink_arc = Arc::clone(&self.ws_sink);

        let stream = futures::stream::unfold(ws_read, move |mut ws_read| {
            let sink_arc = Arc::clone(&sink_arc);
            async move {
                match ws_read.next().await {
                    Some(Ok(Message::Text(text))) => {
                        match serde_json::from_str::<serde_json::Value>(&text) {
                            Ok(serde_json::Value::Array(_)) => {
                                debug!("Ignoring server message (array without event_type)");
                                Some((Ok(WsMessage::Heartbeat), ws_read))
                            }
                            Ok(serde_json::Value::Object(ref o))
                                if !o.contains_key("event_type") =>
                            {
                                debug!(
                                    "Ignoring server message (object without event_type): {}",
                                    text
                                );
                                Some((Ok(WsMessage::Heartbeat), ws_read))
                            }
                            Ok(_) => match serde_json::from_str::<WsMessage>(&text) {
                                Ok(msg) => {
                                    debug!("Received WebSocket message: {:?}", msg);
                                    Some((Ok(msg), ws_read))
                                }
                                Err(e) => {
                                    warn!(
                                        "Failed to parse WebSocket message: {} - {}",
                                        e, text
                                    );
                                    Some((
                                        Err(ClobError::Parse(format!("Parse error: {}", e))),
                                        ws_read,
                                    ))
                                }
                            },
                            Err(_) => {
                                warn!("Server sent non-JSON text (ignoring): {}", text);
                                Some((Ok(WsMessage::Heartbeat), ws_read))
                            }
                        }
                    }
                    Some(Ok(Message::Ping(data))) => {
                        // Respond with Pong – lock the sink briefly (no long await held).
                        let mut guard = sink_arc.lock().await;
                        if let Some(sink) = guard.as_mut() {
                            if let Err(e) = sink.send(Message::Pong(data)).await {
                                error!("Failed to send pong: {}", e);
                            }
                        }
                        Some((Ok(WsMessage::Heartbeat), ws_read))
                    }
                    Some(Ok(Message::Pong(_))) => Some((Ok(WsMessage::Heartbeat), ws_read)),
                    Some(Ok(Message::Close(_))) => {
                        warn!("WebSocket connection closed by server");
                        None
                    }
                    Some(Ok(Message::Binary(_))) => {
                        warn!("Received unexpected binary message");
                        Some((Ok(WsMessage::Heartbeat), ws_read))
                    }
                    Some(Ok(Message::Frame(_))) => Some((Ok(WsMessage::Heartbeat), ws_read)),
                    Some(Err(e)) => {
                        error!("WebSocket error: {}", e);
                        Some((
                            Err(ClobError::WebSocket(format!("WebSocket error: {}", e))),
                            ws_read,
                        ))
                    }
                    None => {
                        warn!("WebSocket stream ended");
                        None
                    }
                }
            }
        });

        Ok(Box::pin(stream))
    }
}
