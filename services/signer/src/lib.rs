//! Signer service library for session key validation and EIP-712 signing.

pub mod config;
pub mod db;
pub mod encryption;
pub mod error;
pub mod signer_impl;

pub use error::{Result, SignerServiceError};
pub use signer_impl::SignerService;
pub use signing::Signer;

