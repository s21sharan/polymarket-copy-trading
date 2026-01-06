//! # CLOB Crate
//!
//! Polymarket CLOB API client traits, message types, and utilities.

mod error;
mod types;

pub use error::ClobError;
pub use types::{
    BookLevel, BookSnapshot, FillEventV1, OrderInfo, OrderIntentV1, OrderStatus,
    OrderSubmitResultV1, OrderType, Side, SignedOrderV1,
};
