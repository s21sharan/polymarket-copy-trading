//! WebSocket client implementation for Polymarket CLOB.

use async_trait::async_trait;
use clob::{ClobError, ClobWsClient, WsConfig, WsConnectionState, WsMessage, WsMessageStream, WsOutgoingMessage};
use futures::{SinkExt, StreamExt};
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_tungstenite::{connect_async, tungstenite::Message, MaybeTlsStream, WebSocketStream};
use tracing::{debug, error, info, warn};

/// Real WebSocket client implementation for Polymarket CLOB.
pub struct RealClobWsClient {
    config: WsConfig,
    connection_state: Arc<Mutex<WsConnectionState>>,
    stream: Arc<Mutex<Option<WebSocketStream<MaybeTlsStream<tokio::net::TcpStream>>>>>,
    subscribed_market_tokens: Arc<Mutex<Vec<String>>>,
    subscribed_user_tokens: Arc<Mutex<Vec<String>>>,
}

impl RealClobWsClient {
    /// Create a new WebSocket client with the given configuration.
    pub fn new(config: WsConfig) -> Self {
        Self {
            config,
            connection_state: Arc::new(Mutex::new(WsConnectionState::Disconnected)),
            stream: Arc::new(Mutex::new(None)),
            subscribed_market_tokens: Arc::new(Mutex::new(Vec::new())),
            subscribed_user_tokens: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Send a message over the WebSocket connection.
    async fn send_message(&self, msg: WsOutgoingMessage) -> Result<(), ClobError> {
        let mut stream_guard = self.stream.lock().await;
        if let Some(stream) = stream_guard.as_mut() {
            let json = serde_json::to_string(&msg)
                .map_err(|e| ClobError::WebSocket(format!("Failed to serialize message: {}", e)))?;
            
            stream.send(Message::Text(json)).await
                .map_err(|e| ClobError::WebSocket(format!("Failed to send message: {}", e)))?;
            
            debug!("Sent WebSocket message: {:?}", msg);
            Ok(())
        } else {
            Err(ClobError::Connection("Not connected".to_string()))
        }
    }
}

#[async_trait]
impl ClobWsClient for RealClobWsClient {
    async fn connect(&mut self) -> Result<(), ClobError> {
        let mut state = self.connection_state.lock().await;
        *state = WsConnectionState::Connecting;
        drop(state);

        info!("Connecting to WebSocket: {}", self.config.url);

        match connect_async(&self.config.url).await {
            Ok((ws_stream, _)) => {
                let mut stream_guard = self.stream.lock().await;
                *stream_guard = Some(ws_stream);
                drop(stream_guard);

                let mut state = self.connection_state.lock().await;
                *state = WsConnectionState::Connected;
                drop(state);

                info!("WebSocket connected successfully");

                // Resubscribe to previously subscribed tokens
                let market_tokens = self.subscribed_market_tokens.lock().await.clone();
                if !market_tokens.is_empty() {
                    if let Err(e) = self.subscribe_market(market_tokens).await {
                        warn!("Failed to resubscribe to market tokens: {:?}", e);
                    }
                }

                let user_tokens = self.subscribed_user_tokens.lock().await.clone();
                if !user_tokens.is_empty() {
                    if let Err(e) = self.subscribe_user(user_tokens).await {
                        warn!("Failed to resubscribe to user tokens: {:?}", e);
                    }
                }

                Ok(())
            }
            Err(e) => {
                let mut state = self.connection_state.lock().await;
                *state = WsConnectionState::Disconnected;
                drop(state);

                error!("Failed to connect to WebSocket: {}", e);
                Err(ClobError::Connection(format!("Connection failed: {}", e)))
            }
        }
    }

    async fn disconnect(&mut self) -> Result<(), ClobError> {
        let mut state = self.connection_state.lock().await;
        *state = WsConnectionState::Disconnected;
        drop(state);

        // Clear so next connect sends initial {"type": "market", "assets_ids": [...]}
        self.subscribed_market_tokens.lock().await.clear();
        self.subscribed_user_tokens.lock().await.clear();

        let mut stream_guard = self.stream.lock().await;
        if let Some(mut stream) = stream_guard.take() {
            stream.close(None).await
                .map_err(|e| ClobError::WebSocket(format!("Failed to close connection: {}", e)))?;
            info!("WebSocket disconnected");
        }

        Ok(())
    }

    async fn subscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if !self.is_connected() {
            return Err(ClobError::Connection("Not connected".to_string()));
        }

        let subscribed = self.subscribed_market_tokens.lock().await;
        let is_initial = subscribed.is_empty();
        drop(subscribed);

        let msg = if is_initial {
            WsOutgoingMessage::InitialMarket(clob::WsInitialMarketRequest::new(token_ids.clone()))
        } else {
            WsOutgoingMessage::Subscribe(clob::WsSubscribeRequest::market(token_ids.clone()))
        };
        self.send_message(msg).await?;

        let mut subscribed = self.subscribed_market_tokens.lock().await;
        subscribed.extend(token_ids);
        subscribed.dedup();

        Ok(())
    }

    async fn subscribe_user(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if !self.is_connected() {
            return Err(ClobError::Connection("Not connected".to_string()));
        }

        let subscribe_msg = WsOutgoingMessage::Subscribe(
            clob::WsSubscribeRequest::user(token_ids.clone())
        );

        self.send_message(subscribe_msg).await?;

        // Track subscribed tokens
        let mut subscribed = self.subscribed_user_tokens.lock().await;
        subscribed.extend(token_ids);
        subscribed.dedup();

        Ok(())
    }

    async fn unsubscribe_market(&mut self, token_ids: Vec<String>) -> Result<(), ClobError> {
        if !self.is_connected() {
            return Err(ClobError::Connection("Not connected".to_string()));
        }

        let unsubscribe_msg = WsOutgoingMessage::Unsubscribe(
            clob::WsUnsubscribeRequest::market(token_ids.clone())
        );

        self.send_message(unsubscribe_msg).await?;

        // Remove from tracked tokens
        let mut subscribed = self.subscribed_market_tokens.lock().await;
        subscribed.retain(|id| !token_ids.contains(id));

        Ok(())
    }

    fn connection_state(&self) -> WsConnectionState {
        // We need to block here, but this should be fast
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                *self.connection_state.lock().await
            })
        })
    }

    fn message_stream(&mut self) -> Result<WsMessageStream, ClobError> {
        let stream_arc = Arc::clone(&self.stream);
        let state_arc = Arc::clone(&self.connection_state);

        let stream = futures::stream::unfold((), move |_| {
            let stream_arc = Arc::clone(&stream_arc);
            let state_arc = Arc::clone(&state_arc);

            async move {
                let mut stream_guard = stream_arc.lock().await;
                
                if let Some(ref mut ws_stream) = *stream_guard {
                    match ws_stream.next().await {
                        Some(Ok(Message::Text(text))) => {
                            // Polymarket may send non-JSON (e.g. "INVALID OPERATION") or messages without event_type (e.g. []).
                            // Only treat as fatal when we have valid JSON that looks like an event but fails to parse.
                            match serde_json::from_str::<serde_json::Value>(&text) {
                                Ok(serde_json::Value::Array(_)) => {
                                    debug!("Ignoring server message (array without event_type)");
                                    Some((Ok(WsMessage::Heartbeat), ()))
                                }
                                Ok(serde_json::Value::Object(ref o)) if !o.contains_key("event_type") => {
                                    debug!("Ignoring server message (object without event_type): {}", text);
                                    Some((Ok(WsMessage::Heartbeat), ()))
                                }
                                Ok(_) => match serde_json::from_str::<WsMessage>(&text) {
                                    Ok(msg) => {
                                        debug!("Received WebSocket message: {:?}", msg);
                                        Some((Ok(msg), ()))
                                    }
                                    Err(e) => {
                                        warn!("Failed to parse WebSocket message: {} - {}", e, text);
                                        Some((Err(ClobError::Parse(format!("Parse error: {}", e))), ()))
                                    }
                                },
                                Err(_) => {
                                    // Non-JSON text (e.g. "INVALID OPERATION") - log and continue
                                    warn!("Server sent non-JSON text (ignoring): {}", text);
                                    Some((Ok(WsMessage::Heartbeat), ()))
                                }
                            }
                        }
                        Some(Ok(Message::Ping(data))) => {
                            // Echo pong
                            if let Err(e) = ws_stream.send(Message::Pong(data)).await {
                                error!("Failed to send pong: {}", e);
                            }
                            Some((Ok(WsMessage::Heartbeat), ()))
                        }
                        Some(Ok(Message::Pong(_))) => {
                            // Ignore pong
                            Some((Ok(WsMessage::Heartbeat), ()))
                        }
                        Some(Ok(Message::Close(_))) => {
                            let mut state = state_arc.lock().await;
                            *state = WsConnectionState::Disconnected;
                            warn!("WebSocket connection closed by server");
                            None
                        }
                        Some(Ok(Message::Binary(_))) => {
                            warn!("Received unexpected binary message");
                            Some((Ok(WsMessage::Heartbeat), ()))
                        }
                        Some(Ok(Message::Frame(_))) => {
                            // Ignore raw frames
                            Some((Ok(WsMessage::Heartbeat), ()))
                        }
                        Some(Err(e)) => {
                            let mut state = state_arc.lock().await;
                            *state = WsConnectionState::Disconnected;
                            error!("WebSocket error: {}", e);
                            Some((Err(ClobError::WebSocket(format!("WebSocket error: {}", e))), ()))
                        }
                        None => {
                            let mut state = state_arc.lock().await;
                            *state = WsConnectionState::Disconnected;
                            warn!("WebSocket stream ended");
                            None
                        }
                    }
                } else {
                    // Not connected, wait a bit and retry
                    tokio::time::sleep(tokio::time::Duration::from_millis(100)).await;
                    Some((Err(ClobError::Connection("Not connected".to_string())), ()))
                }
            }
        });

        Ok(Box::pin(stream))
    }
}

