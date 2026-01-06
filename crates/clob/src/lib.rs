//! # CLOB Crate
//!
//! Polymarket CLOB API client traits, message types, and utilities.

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
    WsConnectionState, WsMessage, WsOrderUpdate, WsOutgoingMessage, WsSubscribeRequest,
    WsTradeEvent, WsUnsubscribeRequest,
};
pub use utils::{
    calculate_limit_price, calculate_liquidity_within_slippage, calculate_notional,
    calculate_slippage_bps, calculate_vwap, find_fill_price, has_sufficient_depth,
    is_slippage_acceptable, price_to_probability, probability_to_price, round_to_lot,
    round_to_tick,
};
pub use ws_client::{ClobWsClient, WsConfig, WsMessageStream, WsStats};
