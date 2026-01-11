//! On-chain position source for reading positions from Polygon RPC.
//!
//! Reads actual ERC-1155 token balances directly from the blockchain.

use async_trait::async_trait;
use rust_decimal::Decimal;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::str::FromStr;
use std::sync::Arc;

use alloy::network::Network;
use alloy::primitives::{Address, U256};
use alloy::providers::Provider;
use alloy::sol;
use alloy::transports::Transport;

use crate::error::{ReconcilerError, Result};
use crate::types::{Outcome, PositionWithMarket};

use super::PositionSource;

// Define the ERC-1155 interface for balanceOf
sol! {
    #[sol(rpc)]
    interface IERC1155 {
        function balanceOf(address account, uint256 id) external view returns (uint256);
        function balanceOfBatch(address[] accounts, uint256[] ids) external view returns (uint256[]);
    }
}

// ============================================================================
// Helper functions (standalone for testing)
// ============================================================================

/// Convert U256 balance to Decimal.
/// ERC-1155 tokens on Polymarket are typically stored with 6 decimals (USDC precision).
fn u256_to_decimal(value: U256) -> Decimal {
    // Convert U256 to string then to Decimal
    let value_str = value.to_string();
    Decimal::from_str(&value_str).unwrap_or(Decimal::ZERO)
}

/// Parse a token ID string to U256.
fn parse_token_id(token_id: &str) -> Result<U256> {
    U256::from_str(token_id)
        .map_err(|_| ReconcilerError::InvalidPositionData(format!("Invalid token ID: {}", token_id)))
}

/// Parse a wallet address string to Address.
fn parse_address(addr: &str) -> Result<Address> {
    contracts::normalize_address(addr)
        .map_err(|_| ReconcilerError::InvalidPositionData(format!("Invalid address: {}", addr)))
}

/// On-chain position source for reading positions from Polygon RPC.
pub struct OnchainPositionSource<P, T = (), N = ()> {
    provider: Arc<P>,
    ctf_contract: Address,
    /// Cache of token_id -> (market_id, outcome) for position metadata.
    /// In production, this would be populated from the database.
    token_metadata: HashMap<String, (String, Outcome)>,
    _phantom: PhantomData<(T, N)>,
}

impl<P, T, N> OnchainPositionSource<P, T, N>
where
    T: Transport + Clone,
    N: Network,
    P: Provider<T, N> + Clone + 'static,
{
    /// Create a new on-chain position source.
    pub fn new(provider: Arc<P>, ctf_contract: Address) -> Self {
        Self {
            provider,
            ctf_contract,
            token_metadata: HashMap::new(),
            _phantom: PhantomData,
        }
    }

    /// Set the token metadata cache.
    pub fn with_token_metadata(mut self, metadata: HashMap<String, (String, Outcome)>) -> Self {
        self.token_metadata = metadata;
        self
    }

    /// Add token metadata for a single token.
    pub fn add_token_metadata(&mut self, token_id: &str, market_id: &str, outcome: Outcome) {
        self.token_metadata
            .insert(token_id.to_string(), (market_id.to_string(), outcome));
    }

    /// Get the balance for a single token directly from the contract.
    pub async fn get_token_balance(&self, wallet: Address, token_id: U256) -> Result<U256> {
        let contract = IERC1155::new(self.ctf_contract, self.provider.clone());

        let balance = contract
            .balanceOf(wallet, token_id)
            .call()
            .await
            .map_err(|e| ReconcilerError::RpcError(format!("Failed to get balance: {}", e)))?;

        Ok(balance._0)
    }

    /// Get balances for multiple tokens using balanceOfBatch.
    pub async fn get_token_balances_batch(
        &self,
        wallet: Address,
        token_ids: &[U256],
    ) -> Result<Vec<(U256, U256)>> {
        if token_ids.is_empty() {
            return Ok(vec![]);
        }

        let contract = IERC1155::new(self.ctf_contract, self.provider.clone());

        // Create arrays for batch call - same wallet for all tokens
        let accounts: Vec<Address> = vec![wallet; token_ids.len()];
        let ids: Vec<U256> = token_ids.to_vec();

        let balances = contract
            .balanceOfBatch(accounts, ids.clone())
            .call()
            .await
            .map_err(|e| {
                ReconcilerError::RpcError(format!("Failed to get batch balances: {}", e))
            })?;

        // Pair token IDs with their balances
        let results: Vec<(U256, U256)> = ids
            .into_iter()
            .zip(balances._0.into_iter())
            .collect();

        Ok(results)
    }
}

#[async_trait]
impl<P, T, N> PositionSource for OnchainPositionSource<P, T, N>
where
    T: Transport + Clone,
    N: Network,
    P: Provider<T, N> + Clone + 'static,
{
    /// Get all positions for a wallet address.
    ///
    /// Note: This requires knowing which tokens to check. In practice, you would
    /// pass a list of known token IDs (e.g., from database) to check on-chain.
    /// This implementation returns positions for tokens in the metadata cache.
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>> {
        let wallet = parse_address(wallet_addr)?;

        if self.token_metadata.is_empty() {
            return Ok(vec![]);
        }

        // Get all token IDs from metadata
        let token_ids: Vec<(String, U256)> = self
            .token_metadata
            .keys()
            .filter_map(|id| parse_token_id(id).ok().map(|u| (id.clone(), u)))
            .collect();

        if token_ids.is_empty() {
            return Ok(vec![]);
        }

        // Batch fetch balances
        let u256_ids: Vec<U256> = token_ids.iter().map(|(_, u)| *u).collect();
        let balances = self.get_token_balances_batch(wallet, &u256_ids).await?;

        // Build position list
        let mut positions = Vec::new();
        for ((token_id_str, _), (_, balance)) in token_ids.iter().zip(balances.iter()) {
            let balance_decimal = u256_to_decimal(*balance);

            // Skip zero balances
            if balance_decimal.is_zero() {
                continue;
            }

            if let Some((market_id, outcome)) = self.token_metadata.get(token_id_str) {
                positions.push(PositionWithMarket {
                    owner_wallet_addr: wallet_addr.to_lowercase(),
                    token_id: token_id_str.clone(),
                    balance: balance_decimal,
                    last_block: None, // On-chain source doesn't track block numbers
                    market_id: market_id.clone(),
                    outcome: *outcome,
                });
            }
        }

        Ok(positions)
    }

    /// Get the balance for a specific token.
    async fn get_balance(&self, wallet_addr: &str, token_id: &str) -> Result<Decimal> {
        let wallet = parse_address(wallet_addr)?;
        let token_id_u256 = parse_token_id(token_id)?;

        let balance = self.get_token_balance(wallet, token_id_u256).await?;
        Ok(u256_to_decimal(balance))
    }
}

/// Mock on-chain position source for testing.
#[derive(Default)]
pub struct MockOnchainSource {
    balances: HashMap<(String, String), Decimal>,
    token_metadata: HashMap<String, (String, Outcome)>,
    should_fail: bool,
}

impl MockOnchainSource {
    /// Create a new mock on-chain source.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set a balance for a wallet/token pair.
    pub fn with_balance(mut self, wallet: &str, token_id: &str, balance: Decimal) -> Self {
        self.balances
            .insert((wallet.to_lowercase(), token_id.to_string()), balance);
        self
    }

    /// Set token metadata.
    pub fn with_token_metadata(mut self, token_id: &str, market_id: &str, outcome: Outcome) -> Self {
        self.token_metadata
            .insert(token_id.to_string(), (market_id.to_string(), outcome));
        self
    }

    /// Configure to fail on next call.
    pub fn set_should_fail(&mut self, should_fail: bool) {
        self.should_fail = should_fail;
    }
}

#[async_trait]
impl PositionSource for MockOnchainSource {
    async fn get_positions(&self, wallet_addr: &str) -> Result<Vec<PositionWithMarket>> {
        if self.should_fail {
            return Err(ReconcilerError::RpcError("Mock RPC failure".into()));
        }

        let wallet_lower = wallet_addr.to_lowercase();
        let positions: Vec<PositionWithMarket> = self
            .balances
            .iter()
            .filter(|((w, _), _)| w == &wallet_lower)
            .filter_map(|((_, token_id), balance)| {
                if balance.is_zero() {
                    return None;
                }
                self.token_metadata.get(token_id).map(|(market_id, outcome)| {
                    PositionWithMarket {
                        owner_wallet_addr: wallet_lower.clone(),
                        token_id: token_id.clone(),
                        balance: *balance,
                        last_block: None,
                        market_id: market_id.clone(),
                        outcome: *outcome,
                    }
                })
            })
            .collect();

        Ok(positions)
    }

    async fn get_balance(&self, wallet_addr: &str, token_id: &str) -> Result<Decimal> {
        if self.should_fail {
            return Err(ReconcilerError::RpcError("Mock RPC failure".into()));
        }

        let key = (wallet_addr.to_lowercase(), token_id.to_string());
        Ok(self.balances.get(&key).copied().unwrap_or(Decimal::ZERO))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    // ==================== Mock Source Tests ====================

    #[tokio::test]
    async fn test_mock_source_empty() {
        let source = MockOnchainSource::new();

        let positions = source.get_positions("0xwallet").await.unwrap();
        assert!(positions.is_empty());
    }

    #[tokio::test]
    async fn test_mock_source_with_balance() {
        let source = MockOnchainSource::new()
            .with_balance("0xwallet", "token_1", dec!(100))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let balance = source.get_balance("0xwallet", "token_1").await.unwrap();
        assert_eq!(balance, dec!(100));
    }

    #[tokio::test]
    async fn test_mock_source_get_positions() {
        let source = MockOnchainSource::new()
            .with_balance("0xwallet", "token_1", dec!(100))
            .with_balance("0xwallet", "token_2", dec!(50))
            .with_token_metadata("token_1", "market_1", Outcome::Yes)
            .with_token_metadata("token_2", "market_1", Outcome::No);

        let positions = source.get_positions("0xwallet").await.unwrap();
        assert_eq!(positions.len(), 2);
    }

    #[tokio::test]
    async fn test_mock_source_skips_zero_balances() {
        let source = MockOnchainSource::new()
            .with_balance("0xwallet", "token_1", dec!(100))
            .with_balance("0xwallet", "token_2", Decimal::ZERO)
            .with_token_metadata("token_1", "market_1", Outcome::Yes)
            .with_token_metadata("token_2", "market_1", Outcome::No);

        let positions = source.get_positions("0xwallet").await.unwrap();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].token_id, "token_1");
    }

    #[tokio::test]
    async fn test_mock_source_case_insensitive_wallet() {
        let source = MockOnchainSource::new()
            .with_balance("0xWallet", "token_1", dec!(100))
            .with_token_metadata("token_1", "market_1", Outcome::Yes);

        let balance = source.get_balance("0xwallet", "token_1").await.unwrap();
        assert_eq!(balance, dec!(100));
    }

    #[tokio::test]
    async fn test_mock_source_failure() {
        let mut source = MockOnchainSource::new();
        source.set_should_fail(true);

        let result = source.get_balance("0xwallet", "token_1").await;
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), ReconcilerError::RpcError(_)));
    }

    #[tokio::test]
    async fn test_mock_source_missing_metadata() {
        let source = MockOnchainSource::new()
            .with_balance("0xwallet", "token_1", dec!(100));
        // No metadata for token_1

        let positions = source.get_positions("0xwallet").await.unwrap();
        // Should be empty because metadata is missing
        assert!(positions.is_empty());
    }

    // ==================== Helper Function Unit Tests ====================

    #[test]
    fn test_u256_to_decimal() {
        assert_eq!(
            super::u256_to_decimal(U256::from(1000000)),
            dec!(1000000)
        );
        assert_eq!(
            super::u256_to_decimal(U256::ZERO),
            Decimal::ZERO
        );
    }

    #[test]
    fn test_parse_token_id_valid() {
        let result = super::parse_token_id("123456789");
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), U256::from(123456789u64));
    }

    #[test]
    fn test_parse_token_id_large() {
        // Large token IDs are common on Polymarket
        let token_id = "123456789012345678901234567890123456789";
        let result = super::parse_token_id(token_id);
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_token_id_invalid() {
        let result = super::parse_token_id("not_a_number");
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_address_valid() {
        let result =
            super::parse_address("0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E");
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_address_invalid() {
        let result = super::parse_address("not_an_address");
        assert!(result.is_err());
    }
}
