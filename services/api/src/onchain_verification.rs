//! On-chain verification for session key authorization.
//!
//! This module verifies that session keys are properly authorized on-chain
//! by the user's smart wallet before allowing relationship activation.

use alloy::primitives::Address;
use alloy::providers::{ProviderBuilder, RootProvider};
use alloy::sol;
use alloy::transports::http::{Client, Http};
use std::sync::Arc;

use crate::error::{ApiError, Result};

// SessionKeyModule contract interface for session key authorization.
// This matches the deployed SessionKeyModule contract.
sol! {
    #[sol(rpc)]
    interface ISmartWallet {
        /// Check if a session key is authorized for a Safe wallet.
        /// Returns true if the session key is authorized, false otherwise.
        /// @param safe The Safe wallet address
        /// @param sessionKey The session key address to check
        function isAuthorized(address safe, address sessionKey) external view returns (bool);

        /// Get the policy hash for a session key.
        /// Returns the policy hash as bytes32, or 0 if not authorized.
        /// @param safe The Safe wallet address
        /// @param sessionKey The session key address
        function getSessionKeyPolicy(address safe, address sessionKey) external view returns (bytes32);

        /// Get the expiry timestamp for a session key.
        /// Returns the Unix timestamp when the session key expires, or 0 if not authorized.
        /// @param safe The Safe wallet address
        /// @param sessionKey The session key address
        function getSessionKeyExpiry(address safe, address sessionKey) external view returns (uint256);
    }
}

/// On-chain verification service.
pub struct OnChainVerifier {
    rpc_url: String,
    /// Optional smart wallet contract address (if all wallets use the same contract).
    /// If None, the wallet address itself is treated as the contract address.
    smart_wallet_contract: Option<Address>,
}

impl OnChainVerifier {
    /// Create a new on-chain verifier.
    ///
    /// # Arguments
    /// * `rpc_url` - Polygon RPC URL (HTTP or WebSocket)
    /// * `smart_wallet_contract` - Optional smart wallet contract address.
    ///   If None, assumes the wallet address is the contract address (EOA wallets).
    pub fn new(rpc_url: String, smart_wallet_contract: Option<Address>) -> Self {
        Self {
            rpc_url,
            smart_wallet_contract,
        }
    }

    /// Create a verifier from environment variables.
    ///
    /// Reads `POLYGON_RPC_URL` and the SessionKeyModule contract address from
    /// `SESSION_KEY_MODULE_ADDRESS` or `SMART_WALLET_CONTRACT_ADDRESS`.
    /// The contract must be the SessionKeyModule (has isAuthorized(safe, sessionKey));
    /// otherwise the on-chain check will revert.
    pub fn from_env() -> Result<Self> {
        let rpc_url = std::env::var("POLYGON_RPC_URL")
            .map_err(|_| ApiError::Config("POLYGON_RPC_URL not set".to_string()))?;

        let session_key_module = std::env::var("SESSION_KEY_MODULE_ADDRESS")
            .ok()
            .or_else(|| std::env::var("SMART_WALLET_CONTRACT_ADDRESS").ok())
            .and_then(|addr| {
                contracts::normalize_address(&addr)
                    .map_err(|e| {
                        tracing::warn!("Invalid SESSION_KEY_MODULE_ADDRESS/SMART_WALLET_CONTRACT_ADDRESS: {}", e);
                    })
                    .ok()
            });

        Ok(Self::new(rpc_url, session_key_module))
    }

    /// Verify that a session key is authorized on-chain for a given wallet.
    ///
    /// # Arguments
    /// * `wallet_address` - The follower's smart wallet address
    /// * `session_key_address` - The session key address to verify
    /// * `expected_policy_hash` - The expected policy hash (from database)
    ///
    /// # Returns
    /// * `Ok(())` if the session key is authorized and policy matches
    /// * `Err(ApiError)` if verification fails
    pub async fn verify_session_key_authorization(
        &self,
        wallet_address: &str,
        session_key_address: &str,
        expected_policy_hash: &str,
    ) -> Result<()> {
        // Normalize addresses
        let wallet_addr = contracts::normalize_address(wallet_address)
            .map_err(|e| ApiError::Validation(format!("Invalid wallet address: {}", e)))?;

        let session_key_addr = contracts::normalize_address(session_key_address)
            .map_err(|e| ApiError::Validation(format!("Invalid session key address: {}", e)))?;

        // SessionKeyModule contract address (must be set; we call isAuthorized on the module, not the Safe)
        let contract_addr = self.smart_wallet_contract.ok_or_else(|| {
            ApiError::Config(
                "SESSION_KEY_MODULE_ADDRESS or SMART_WALLET_CONTRACT_ADDRESS must be set to the SessionKeyModule contract address for on-chain verification".to_string(),
            )
        })?;

        // Create RPC provider
        let url = self.rpc_url.parse().map_err(|e| {
            ApiError::Config(format!("Invalid RPC URL: {}", e))
        })?;
        let provider: Arc<RootProvider<Http<Client>>> = Arc::new(
            ProviderBuilder::new().on_http(url)
        );

        // Create contract instance
        let contract = ISmartWallet::new(contract_addr, provider.clone());

        // Sanity check: SessionKeyModule.isAuthorized(zero, zero) returns false and never reverts.
        // If this reverts, the configured address is not the SessionKeyModule (e.g. it's the Safe).
        if contract
            .isAuthorized(Address::ZERO, Address::ZERO)
            .call()
            .await
            .is_err()
        {
            return Err(ApiError::SmartWalletError(
                "SESSION_KEY_MODULE_ADDRESS does not appear to be the SessionKeyModule contract (isAuthorized reverted). \
                Use the SessionKeyModule contract address on Polygon, not your Safe address.".to_string(),
            ));
        }

        // Check if session key is authorized
        // Note: SessionKeyModule requires both safe and sessionKey parameters
        let is_authorized = contract
            .isAuthorized(wallet_addr, session_key_addr)
            .call()
            .await
            .map_err(|e| {
                let msg = format!("{}", e);
                let hint = if msg.to_lowercase().contains("revert") {
                    " Ensure SESSION_KEY_MODULE_ADDRESS is the SessionKeyModule contract on Polygon (not the Safe)."
                } else {
                    ""
                };
                ApiError::SmartWalletError(format!(
                    "Failed to check authorization: {}{}",
                    msg, hint
                ))
            })?;

        if !is_authorized._0 {
            return Err(ApiError::SessionKeyNotAuthorized(format!(
                "Session key {} is not authorized on-chain for wallet {}",
                session_key_address, wallet_address
            )));
        }

        // Verify policy hash matches
        let onchain_policy_hash = contract
            .getSessionKeyPolicy(wallet_addr, session_key_addr)
            .call()
            .await
            .map_err(|e| {
                ApiError::SmartWalletError(format!(
                    "Failed to get policy hash: {}",
                    e
                ))
            })?;

        // Convert bytes32 to hex string (remove 0x prefix for comparison)
        let onchain_hash_hex = hex::encode(onchain_policy_hash._0.as_slice());
        let expected_hash_hex = expected_policy_hash
            .strip_prefix("0x")
            .unwrap_or(expected_policy_hash)
            .to_lowercase();

        if onchain_hash_hex != expected_hash_hex {
            return Err(ApiError::PolicyHashMismatch {
                expected: expected_policy_hash.to_string(),
                got: format!("0x{}", onchain_hash_hex),
            });
        }

        // Optionally verify expiry (for now, we'll trust the database expiry)
        // In the future, we could cross-check with on-chain expiry

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_verifier_creation() {
        let verifier = OnChainVerifier::new(
            "https://polygon-rpc.com".to_string(),
            None,
        );
        assert_eq!(verifier.rpc_url, "https://polygon-rpc.com");
        assert!(verifier.smart_wallet_contract.is_none());
    }

    #[test]
    fn test_verifier_with_contract() {
        let contract_addr = contracts::normalize_address(
            "0x1234567890123456789012345678901234567890"
        ).unwrap();
        let verifier = OnChainVerifier::new(
            "https://polygon-rpc.com".to_string(),
            Some(contract_addr),
        );
        assert!(verifier.smart_wallet_contract.is_some());
    }
}

