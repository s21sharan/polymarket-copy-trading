//! # CLOB Crate
//!
//! Polymarket CLOB API client traits, message types, and utilities.
//!
//! This crate provides:
//! - **Client traits**: [`ClobClient`] for REST API and [`ClobWsClient`] for WebSocket
//! - **HTTP implementation**: [`HttpClobClient`] for real API calls
//! - **Mock implementations**: [`MockClobClient`] and [`MockClobWsClient`] for testing
//! - **Type definitions**: Order book, messages, and WebSocket types
//! - **Utility functions**: Slippage calculation, VWAP, price rounding
//!
//! ## Quick Start
//!
//! ```rust,no_run
//! use clob::{ClobClient, GetBookParams, HttpClobClient};
//!
//! #[tokio::main]
//! async fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     // Create HTTP client
//!     let client = HttpClobClient::new()?;
//!
//!     // Get order book for a token
//!     let book = client.get_book(GetBookParams {
//!         token_id: "your_token_id".to_string(),
//!     }).await?;
//!
//!     println!("Best bid: {:?}", book.best_bid());
//!     println!("Best ask: {:?}", book.best_ask());
//!     Ok(())
//! }
//! ```
//!
//! ## Testing with Mocks
//!
//! ```rust
//! use clob::{BookBuilder, MockClobClient, ClobClient, GetBookParams};
//! use rust_decimal_macros::dec;
//!
//! #[tokio::main]
//! async fn main() {
//!     let mock = MockClobClient::new()
//!         .with_book("token_123", BookBuilder::new("token_123")
//!             .bid(dec!(0.60), dec!(100))
//!             .ask(dec!(0.65), dec!(150))
//!             .build());
//!
//!     let book = mock.get_book(GetBookParams {
//!         token_id: "token_123".to_string(),
//!     }).await.unwrap();
//!
//!     assert_eq!(book.spread().unwrap(), dec!(0.05));
//! }
//! ```
//!
//! ## REST API Endpoints
//!
//! The base URL is `https://clob.polymarket.com`. Available operations:
//! - `GET /book` - Get order book for a token
//! - `GET /price` - Get current price
//! - `GET /midpoint` - Get midpoint price
//! - `GET /spread` - Get bid-ask spread
//! - `POST /order` - Submit an order
//! - `DELETE /order` - Cancel an order
//! - `GET /orders` - Get user's orders
//! - `GET /trades` - Get user's trades
//!
//! ## Message Types
//!
//! Inter-service communication uses versioned message types:
//! - [`OrderIntentV1`] - Order intent from Execution Engine to Order Router
//! - [`SignedOrderV1`] - Signed order from Signer to Order Router
//! - [`OrderSubmitResultV1`] - Order submission result
//! - [`FillEventV1`] - Fill event from exchange

mod client;
mod error;
mod http_client;
pub mod mock;
mod types;
pub mod utils;
mod ws_client;

pub use client::{
    CancelOrderParams, CancelOrderResponse, ClobClient, GetBookParams, GetOrdersParams,
    GetTradesParams, MidpointResponse, PostOrderParams, PostOrderResponse, PriceResponse,
    SpreadResponse, TradeRecord,
};
pub use error::ClobError;
pub use http_client::{HttpClientConfig, HttpClobClient, DEFAULT_BASE_URL};
pub use mock::{BookBuilder, MockClobClient, MockClobWsClient, OrderBuilder};
pub use types::{
    BookLevel, BookSnapshot, FillEventV1, OrderInfo, OrderIntentV1, OrderStatus,
    OrderSubmitResultV1, OrderType, Side, SignedOrderV1, WsBookLevel, WsBookUpdate, WsChannel,
    WsConnectionState, WsInitialMarketRequest, WsMarketResolved, WsMessage, WsOrderUpdate,
    WsOutgoingMessage, WsSubscribeRequest, WsTradeEvent, WsUnsubscribeRequest,
};
pub use utils::{
    calculate_limit_price, calculate_liquidity_within_slippage, calculate_notional,
    calculate_slippage_bps, calculate_vwap, find_fill_price, has_sufficient_depth,
    is_slippage_acceptable, price_to_probability, probability_to_price, round_to_lot,
    round_to_tick,
};
pub use ws_client::{ClobWsClient, WsConfig, WsMessageStream, WsStats};
