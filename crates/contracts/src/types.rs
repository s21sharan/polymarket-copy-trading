//! Address and token types for ERC-1155 contracts.

use crate::error::ContractError;

/// Re-export alloy Address type.
pub use alloy::primitives::Address;

/// Token ID type - stored as String since Polymarket uses large uint256 values.
pub type TokenId = String;

/// Normalize an Ethereum address string to a proper Address type.
///
/// Handles:
/// - Addresses with or without 0x prefix
/// - Case-insensitive (checksummed or lowercase)
///
/// # Errors
/// Returns `ContractError::InvalidAddress` if the address is invalid.
pub fn normalize_address(addr: &str) -> Result<Address, ContractError> {
    // Handle addresses with or without 0x prefix
    let normalized = if addr.starts_with("0x") || addr.starts_with("0X") {
        addr.to_string()
    } else {
        format!("0x{}", addr)
    };

    // Parse the address (alloy handles case-insensitivity)
    normalized
        .parse::<Address>()
        .map_err(|_| ContractError::InvalidAddress(addr.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_address_valid() {
        let addr = normalize_address("0x1234567890123456789012345678901234567890").unwrap();
        let addr_str = format!("{:?}", addr).to_lowercase();
        assert!(addr_str.contains("1234567890"));
    }

    #[test]
    fn test_normalize_address_lowercase() {
        let addr1 = normalize_address("0xABCDEF1234567890123456789012345678901234").unwrap();
        let addr2 = normalize_address("0xabcdef1234567890123456789012345678901234").unwrap();
        assert_eq!(addr1, addr2);
    }

    #[test]
    fn test_normalize_address_invalid() {
        let result = normalize_address("0xinvalid");
        assert!(result.is_err());

        let result = normalize_address("not an address");
        assert!(result.is_err());

        let result = normalize_address("");
        assert!(result.is_err());
    }

    #[test]
    fn test_normalize_address_no_prefix() {
        // Should handle addresses without 0x prefix
        let result = normalize_address("1234567890123456789012345678901234567890");
        assert!(result.is_ok());

        // Should match the same address with prefix
        let with_prefix = normalize_address("0x1234567890123456789012345678901234567890").unwrap();
        let without_prefix = normalize_address("1234567890123456789012345678901234567890").unwrap();
        assert_eq!(with_prefix, without_prefix);
    }

    #[test]
    fn test_normalize_address_polymarket_ctf() {
        // Real Polymarket CTF contract address
        let addr = normalize_address("0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E").unwrap();
        let expected = normalize_address("0x4bfb41d5b3570defd03c39a9a4d8de6bd8b8982e").unwrap();
        assert_eq!(addr, expected);
    }

    #[test]
    fn test_token_id_type() {
        // TokenId is a String, can hold large uint256 values
        let token_id: TokenId = "123456789012345678901234567890".to_string();
        assert_eq!(token_id.len(), 30);
    }
}
