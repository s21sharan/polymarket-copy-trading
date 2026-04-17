//! On-chain transaction helpers for session key operations.
//!
//! Provides functions to sign and submit ERC-20 approve/transfer transactions
//! from a session key's EOA on Polygon.

use crate::error::{ApiError, Result};
use signer::encryption::{decrypt_private_key, EncryptionError};

/// Polymarket uses USDC.e (bridged) on Polygon.
pub const USDC_E_ADDRESS: &str = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174";

/// CTF Exchange contract on Polygon. Settles orders on regular (non-negRisk) markets.
pub const CTF_EXCHANGE: &str = "0x4bFb41d5B3570DeFd03C39a9A4D8dE6Bd8B8982E";

/// NegRisk CTF Exchange contract on Polygon. Signs + matches orders on negRisk markets.
pub const NEG_RISK_CTF_EXCHANGE: &str = "0xC5d563A36AE78145C45a50134d48A1215220f80a";

/// NegRisk Adapter contract on Polygon. This is the actual USDC.e spender when
/// a negRisk order matches — the NegRisk CTF Exchange routes settlement through
/// the Adapter, so makers must approve USDC.e to it **in addition** to the
/// NegRisk CTF Exchange itself. Without this approval, CLOB rejects orders with
/// "allowance: 0 -> spender: 0xd91E80..." even after normal approvals succeed.
pub const NEG_RISK_ADAPTER: &str = "0xd91E80cF2E7be2e162c6513ceD06f1dD0dA35296";

/// Conditional Tokens Framework contract on Polygon.
pub const CTF_CONTRACT: &str = "0x4d97dcd97ec945f40cf65f87097ace5ea0476045";

/// ERC-20 function selector for `approve(address,uint256)`.
const APPROVE_SELECTOR: [u8; 4] = [0x09, 0x5e, 0xa7, 0xb3];

/// ERC-20 function selector for `transfer(address,uint256)`.
const TRANSFER_SELECTOR: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];

/// ERC-20 function selector for `balanceOf(address)`.
const BALANCE_OF_SELECTOR: [u8; 4] = [0x70, 0xa0, 0x82, 0x31];

/// ERC-20 function selector for `allowance(address,address)`.
const ALLOWANCE_SELECTOR: [u8; 4] = [0xdd, 0x62, 0xed, 0x3e];

/// ERC-1155 function selector for `setApprovalForAll(address,bool)`.
/// Used to authorize a Polymarket settlement contract to transfer outcome
/// tokens (CTF positions) out of a maker's wallet on SELL orders.
const SET_APPROVAL_FOR_ALL_SELECTOR: [u8; 4] = [0xa2, 0x2c, 0xb4, 0x65];

/// Max uint256 for unlimited approval.
const MAX_UINT256: [u8; 32] = [0xff; 32];

/// Decrypt a session key's private key from the database.
pub fn decrypt_session_key(encrypted: &str) -> Result<Vec<u8>> {
    let encryption_key_hex =
        std::env::var("ENCRYPTION_KEY").map_err(|_| ApiError::Config("ENCRYPTION_KEY not set".to_string()))?;
    let hex_trimmed = encryption_key_hex.strip_prefix("0x").unwrap_or(&encryption_key_hex);
    let encryption_key = hex::decode(hex_trimmed)
        .map_err(|_| ApiError::Config("ENCRYPTION_KEY is not valid hex".to_string()))?;
    if encryption_key.len() != 32 {
        return Err(ApiError::Config("ENCRYPTION_KEY must be 32 bytes".to_string()));
    }

    decrypt_private_key(encrypted, &encryption_key).map_err(|e| match e {
        EncryptionError::DecryptionFailed(msg) => ApiError::Internal(format!("Decryption failed: {}", msg)),
        _ => ApiError::Internal("Failed to decrypt session key".to_string()),
    })
}

/// Get the Polygon RPC URL from environment.
fn polygon_rpc_url() -> Result<String> {
    std::env::var("POLYGON_RPC_URL").map_err(|_| ApiError::Config("POLYGON_RPC_URL not set".to_string()))
}

/// Encode an ERC-20 `approve(address spender, uint256 amount)` call.
fn encode_approve(spender: &str, unlimited: bool) -> Result<Vec<u8>> {
    let spender_bytes = parse_address(spender)?;
    let mut data = Vec::with_capacity(68);
    data.extend_from_slice(&APPROVE_SELECTOR);
    // address is left-padded to 32 bytes
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&spender_bytes);
    // amount
    if unlimited {
        data.extend_from_slice(&MAX_UINT256);
    } else {
        data.extend_from_slice(&[0u8; 32]);
    }
    Ok(data)
}

/// Encode an ERC-1155 `setApprovalForAll(address operator, bool approved)` call.
/// Used once per (operator) per wallet to authorize Polymarket settlement
/// contracts (CTF Exchange, NegRisk CTF Exchange, NegRisk Adapter) to move CTF
/// outcome tokens on behalf of the maker. Without this, SELL orders are
/// rejected by CLOB with "allowance: 0" even after USDC.e approvals are in
/// place — the error refers to the ERC-1155 token allowance, not USDC.
fn encode_set_approval_for_all(operator: &str, approved: bool) -> Result<Vec<u8>> {
    let operator_bytes = parse_address(operator)?;
    let mut data = Vec::with_capacity(68);
    data.extend_from_slice(&SET_APPROVAL_FOR_ALL_SELECTOR);
    // operator address (left-padded to 32 bytes)
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&operator_bytes);
    // bool as uint256 (1 or 0, big-endian, left-padded)
    let mut approved_word = [0u8; 32];
    approved_word[31] = if approved { 1 } else { 0 };
    data.extend_from_slice(&approved_word);
    Ok(data)
}

/// Encode an ERC-20 `transfer(address to, uint256 amount)` call.
fn encode_transfer(to: &str, amount: u128) -> Result<Vec<u8>> {
    let to_bytes = parse_address(to)?;
    let mut data = Vec::with_capacity(68);
    data.extend_from_slice(&TRANSFER_SELECTOR);
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&to_bytes);
    // amount as uint256 (big-endian, left-padded)
    let mut amount_bytes = [0u8; 32];
    amount_bytes[16..].copy_from_slice(&amount.to_be_bytes());
    data.extend_from_slice(&amount_bytes);
    Ok(data)
}

/// Encode an ERC-20 `balanceOf(address)` call.
fn encode_balance_of(address: &str) -> Result<Vec<u8>> {
    let addr_bytes = parse_address(address)?;
    let mut data = Vec::with_capacity(36);
    data.extend_from_slice(&BALANCE_OF_SELECTOR);
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&addr_bytes);
    Ok(data)
}

/// Encode an ERC-20 `allowance(address owner, address spender)` call.
fn encode_allowance(owner: &str, spender: &str) -> Result<Vec<u8>> {
    let owner_bytes = parse_address(owner)?;
    let spender_bytes = parse_address(spender)?;
    let mut data = Vec::with_capacity(68);
    data.extend_from_slice(&ALLOWANCE_SELECTOR);
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&owner_bytes);
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&spender_bytes);
    Ok(data)
}

/// Parse a hex address string to 20 bytes.
fn parse_address(addr: &str) -> Result<[u8; 20]> {
    let hex_str = addr.strip_prefix("0x").unwrap_or(addr);
    let bytes = hex::decode(hex_str).map_err(|_| ApiError::Validation(format!("Invalid address: {}", addr)))?;
    if bytes.len() != 20 {
        return Err(ApiError::Validation(format!("Address must be 20 bytes: {}", addr)));
    }
    let mut arr = [0u8; 20];
    arr.copy_from_slice(&bytes);
    Ok(arr)
}

/// Minimum MATIC balance (in wei) before we top up from gas tank.
/// 0.05 MATIC = 50_000_000_000_000_000 wei — enough for a couple of ERC-20 txs.
const MIN_MATIC_WEI: u128 = 50_000_000_000_000_000;

/// Amount of MATIC (in wei) to drip from gas tank.
/// 0.1 MATIC = 100_000_000_000_000_000 wei — enough for several ERC-20 txs.
const DRIP_MATIC_WEI: u64 = 100_000_000_000_000_000;

/// Load the gas tank private key from environment.
fn gas_tank_private_key() -> Result<Vec<u8>> {
    let key_hex = std::env::var("GAS_TANK_PRIVATE_KEY")
        .map_err(|_| ApiError::Config("GAS_TANK_PRIVATE_KEY not set".to_string()))?;
    let hex_trimmed = key_hex.strip_prefix("0x").unwrap_or(&key_hex);
    hex::decode(hex_trimmed)
        .map_err(|_| ApiError::Config("GAS_TANK_PRIVATE_KEY is not valid hex".to_string()))
}

/// Get native MATIC balance (in wei) for an address.
pub async fn get_matic_balance(address: &str) -> Result<u128> {
    let rpc_url = polygon_rpc_url()?;
    let client = reqwest::Client::new();
    let resp = jsonrpc_call(&client, &rpc_url, "eth_getBalance", serde_json::json!([address, "latest"])).await?;
    let hex_str = resp.as_str().unwrap_or("0x0");
    let hex_trimmed = hex_str.strip_prefix("0x").unwrap_or(hex_str);
    Ok(u128::from_str_radix(hex_trimmed, 16).unwrap_or(0))
}

/// Ensure a session key has enough MATIC for gas. If not, drip from gas tank.
/// Returns the gas tank tx hash if a drip was needed, or None if balance was sufficient.
pub async fn ensure_gas(session_key_address: &str) -> Result<Option<String>> {
    let balance = get_matic_balance(session_key_address).await?;
    if balance >= MIN_MATIC_WEI {
        tracing::info!(
            address = %session_key_address,
            balance_wei = balance,
            "Session key has sufficient MATIC for gas"
        );
        return Ok(None);
    }

    tracing::info!(
        address = %session_key_address,
        balance_wei = balance,
        drip_wei = DRIP_MATIC_WEI,
        "Session key low on MATIC, dripping from gas tank"
    );

    let gas_tank_key = gas_tank_private_key()?;
    let tx_hash = send_tx_full(&gas_tank_key, session_key_address, vec![], DRIP_MATIC_WEI, 21_000).await?;

    tracing::info!(
        tx_hash = %tx_hash,
        to = %session_key_address,
        amount_wei = DRIP_MATIC_WEI,
        "Gas tank drip submitted"
    );

    // Wait for the drip tx to be mined before proceeding
    wait_for_tx(&tx_hash).await?;

    Ok(Some(tx_hash))
}

/// Sign and submit a transaction. Supports both contract calls (data, value=0)
/// and native transfers (empty data, value>0).
///
/// Returns the transaction hash as a hex string.
async fn send_tx(
    private_key_bytes: &[u8],
    to: &str,
    data: Vec<u8>,
) -> Result<String> {
    send_tx_full(private_key_bytes, to, data, 0, 60_000).await
}

/// Full send_tx with configurable value and gas limit.
async fn send_tx_full(
    private_key_bytes: &[u8],
    to: &str,
    data: Vec<u8>,
    value_wei: u64,
    gas_limit: u64,
) -> Result<String> {
    use k256::ecdsa::SigningKey;
    use sha3::{Keccak256, Digest};

    let rpc_url = polygon_rpc_url()?;

    // Derive the sender address from private key
    let signing_key = SigningKey::from_bytes(private_key_bytes.into())
        .map_err(|e| ApiError::Internal(format!("Invalid private key: {}", e)))?;
    let verifying_key = signing_key.verifying_key();
    let pk_point = verifying_key.to_encoded_point(false);
    let pk_uncompressed = &pk_point.as_bytes()[1..];
    let addr_hash = Keccak256::digest(pk_uncompressed);
    let sender = format!("0x{}", hex::encode(&addr_hash[12..]));

    // Use reqwest to call JSON-RPC
    let client = reqwest::Client::new();

    // Get nonce (use "pending" to include unconfirmed txs and avoid nonce collisions)
    let nonce_resp = jsonrpc_call(&client, &rpc_url, "eth_getTransactionCount", serde_json::json!([sender, "pending"])).await?;
    let nonce = u64_from_hex(&nonce_resp)?;

    // Get gas price
    let gas_price_resp = jsonrpc_call(&client, &rpc_url, "eth_gasPrice", serde_json::json!([])).await?;
    let gas_price = u64_from_hex(&gas_price_resp)?;

    // Estimate gas with a 25% safety buffer. Falls back to caller-provided gas_limit
    // if estimation fails (e.g. RPC hiccup). Handles proxy contracts like USDC.e
    // where hardcoded limits are too low for delegatecall overhead.
    let estimate_params = serde_json::json!([{
        "from": sender,
        "to": to,
        "value": format!("0x{:x}", value_wei),
        "data": format!("0x{}", hex::encode(&data)),
    }]);
    let gas_limit = match jsonrpc_call(&client, &rpc_url, "eth_estimateGas", estimate_params).await {
        Ok(val) => match u64_from_hex(&val) {
            Ok(estimated) => {
                let buffered = estimated.saturating_mul(125) / 100;
                tracing::debug!(estimated = estimated, buffered = buffered, "Gas estimated with buffer");
                // Never go below caller's floor (keeps simple transfers at 21k, etc.)
                buffered.max(gas_limit)
            }
            Err(e) => {
                tracing::warn!(error = %e, fallback = gas_limit, "Gas estimate parse failed");
                gas_limit
            }
        },
        Err(e) => {
            tracing::warn!(error = %e, fallback = gas_limit, "eth_estimateGas failed, using fallback gas_limit");
            gas_limit
        }
    };

    // Build legacy transaction (Polygon supports legacy txs)
    let to_bytes = parse_address(to)?;
    let chain_id: u64 = 137;

    // RLP-encode the unsigned transaction for signing
    let unsigned_tx = rlp_encode_unsigned_tx(nonce, gas_price, gas_limit, &to_bytes, value_wei, &data, chain_id);

    // Sign: keccak256(unsigned_rlp) then ECDSA sign
    let tx_hash_to_sign = Keccak256::digest(&unsigned_tx);

    use k256::ecdsa::signature::hazmat::PrehashSigner;
    let (signature, recid) = signing_key
        .sign_prehash_recoverable(&tx_hash_to_sign)
        .map_err(|e| ApiError::Internal(format!("Signing failed: {}", e)))?;
    let (r_bytes, s_bytes) = signature.split_bytes();
    let v = recid.to_byte() as u64 + chain_id * 2 + 35; // EIP-155

    // RLP-encode signed transaction
    let signed_tx = rlp_encode_signed_tx(nonce, gas_price, gas_limit, &to_bytes, value_wei, &data, v, &r_bytes, &s_bytes);
    let raw_tx = format!("0x{}", hex::encode(&signed_tx));

    // Send
    let send_resp = jsonrpc_call(&client, &rpc_url, "eth_sendRawTransaction", serde_json::json!([raw_tx])).await?;
    let tx_hash = send_resp
        .as_str()
        .ok_or_else(|| ApiError::Internal("No tx hash in response".to_string()))?
        .to_string();

    tracing::info!(tx_hash = %tx_hash, sender = %sender, to = %to, value_wei = value_wei, "Transaction submitted");
    Ok(tx_hash)
}

/// Wait for a transaction to be mined (poll for receipt).
async fn wait_for_tx(tx_hash: &str) -> Result<()> {
    let rpc_url = polygon_rpc_url()?;
    let client = reqwest::Client::new();

    for attempt in 0..30 {
        let resp = jsonrpc_call(
            &client,
            &rpc_url,
            "eth_getTransactionReceipt",
            serde_json::json!([tx_hash]),
        )
        .await;

        match resp {
            Ok(receipt) if !receipt.is_null() => {
                let status = receipt.get("status").and_then(|s| s.as_str()).unwrap_or("0x0");
                if status == "0x1" {
                    tracing::info!(tx_hash = %tx_hash, attempt = attempt, "Transaction mined successfully");
                    return Ok(());
                } else {
                    return Err(ApiError::Internal(format!("Transaction {} reverted", tx_hash)));
                }
            }
            _ => {
                // Not mined yet, wait and retry
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
    }
    Err(ApiError::Internal(format!("Transaction {} not mined after 60s", tx_hash)))
}

/// Call an eth_call (read-only) and return the raw hex result.
async fn eth_call(to: &str, data: Vec<u8>) -> Result<String> {
    let rpc_url = polygon_rpc_url()?;
    let client = reqwest::Client::new();
    let call_obj = serde_json::json!({
        "to": to,
        "data": format!("0x{}", hex::encode(&data)),
    });
    let resp = jsonrpc_call(&client, &rpc_url, "eth_call", serde_json::json!([call_obj, "latest"])).await?;
    resp.as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| ApiError::Internal("Invalid eth_call response".to_string()))
}

/// Approve both CTF exchanges to spend USDC.e on behalf of the session key.
/// Returns a list of transaction hashes.
pub async fn approve_exchanges(private_key_bytes: &[u8]) -> Result<Vec<String>> {
    let mut tx_hashes = Vec::new();

    // --- USDC.e approvals (needed for BUY-side settlement) ---
    // Approve USDC.e to all three Polymarket settlement contracts:
    //   1. CTF Exchange        — regular market matcher/spender.
    //   2. NegRisk CTF Exchange — negRisk market matcher.
    //   3. NegRisk Adapter      — negRisk settlement pool (actual USDC.e sink on
    //      negRisk fills); without this, negRisk orders rejected with
    //      "allowance: 0 -> spender: 0xd91E80...".
    for spender in [CTF_EXCHANGE, NEG_RISK_CTF_EXCHANGE, NEG_RISK_ADAPTER] {
        let data = encode_approve(spender, true)?;
        let tx_hash = send_tx(private_key_bytes, USDC_E_ADDRESS, data).await?;
        tracing::info!(spender = %spender, tx_hash = %tx_hash, "USDC.e approval submitted");
        tx_hashes.push(tx_hash);
        // Small delay between transactions to avoid nonce issues.
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }

    // --- CTF token approvals (needed for SELL-side settlement) ---
    // Approve each settlement contract to move the maker's ERC-1155 outcome
    // tokens via setApprovalForAll. Without this, SELLs fail with the same
    // "allowance: 0 -> spender: …" error but referring to the token amount
    // (e.g. 4440000 = 4.44 tokens) instead of a USDC amount.
    for operator in [CTF_EXCHANGE, NEG_RISK_CTF_EXCHANGE, NEG_RISK_ADAPTER] {
        let data = encode_set_approval_for_all(operator, true)?;
        let tx_hash = send_tx(private_key_bytes, CTF_CONTRACT, data).await?;
        tracing::info!(
            operator = %operator,
            tx_hash = %tx_hash,
            "CTF setApprovalForAll submitted"
        );
        tx_hashes.push(tx_hash);
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }

    Ok(tx_hashes)
}

/// Transfer USDC.e from session key to a destination address.
/// Returns the transaction hash.
pub async fn transfer_usdc(private_key_bytes: &[u8], to: &str, amount: u128) -> Result<String> {
    let data = encode_transfer(to, amount)?;
    send_tx(private_key_bytes, USDC_E_ADDRESS, data).await
}

/// Get USDC.e balance for an address.
pub async fn get_usdc_balance(address: &str) -> Result<u128> {
    let data = encode_balance_of(address)?;
    let result = eth_call(USDC_E_ADDRESS, data).await?;
    let hex_str = result.strip_prefix("0x").unwrap_or(&result);
    let balance = u128::from_str_radix(hex_str, 16).unwrap_or(0);
    Ok(balance)
}

/// Get USDC.e allowance for a session key to a spender.
pub async fn get_usdc_allowance(owner: &str, spender: &str) -> Result<u128> {
    let data = encode_allowance(owner, spender)?;
    let result = eth_call(USDC_E_ADDRESS, data).await?;
    let hex_str = result.strip_prefix("0x").unwrap_or(&result);
    let balance = u128::from_str_radix(hex_str, 16).unwrap_or(0);
    Ok(balance)
}

// --- JSON-RPC and RLP helpers ---

async fn jsonrpc_call(
    client: &reqwest::Client,
    url: &str,
    method: &str,
    params: serde_json::Value,
) -> Result<serde_json::Value> {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
        "id": 1,
    });
    let resp = client
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| ApiError::Internal(format!("RPC request failed: {}", e)))?;
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| ApiError::Internal(format!("RPC response parse failed: {}", e)))?;
    if let Some(error) = json.get("error") {
        return Err(ApiError::Internal(format!("RPC error: {}", error)));
    }
    json.get("result")
        .cloned()
        .ok_or_else(|| ApiError::Internal("No result in RPC response".to_string()))
}

fn u64_from_hex(val: &serde_json::Value) -> Result<u64> {
    let s = val
        .as_str()
        .ok_or_else(|| ApiError::Internal("Expected hex string".to_string()))?;
    let hex_str = s.strip_prefix("0x").unwrap_or(s);
    u64::from_str_radix(hex_str, 16).map_err(|e| ApiError::Internal(format!("Invalid hex u64: {}", e)))
}

/// RLP-encode an unsigned EIP-155 transaction for signing.
fn rlp_encode_unsigned_tx(
    nonce: u64,
    gas_price: u64,
    gas_limit: u64,
    to: &[u8; 20],
    value: u64,
    data: &[u8],
    chain_id: u64,
) -> Vec<u8> {
    let items: Vec<Vec<u8>> = vec![
        rlp_encode_u64(nonce),
        rlp_encode_u64(gas_price),
        rlp_encode_u64(gas_limit),
        rlp_encode_bytes(to),
        rlp_encode_u64(value),
        rlp_encode_bytes(data),
        rlp_encode_u64(chain_id),
        rlp_encode_u64(0),
        rlp_encode_u64(0),
    ];
    rlp_encode_list(&items)
}

/// RLP-encode a signed EIP-155 transaction.
fn rlp_encode_signed_tx(
    nonce: u64,
    gas_price: u64,
    gas_limit: u64,
    to: &[u8; 20],
    value: u64,
    data: &[u8],
    v: u64,
    r: &[u8],
    s: &[u8],
) -> Vec<u8> {
    let items: Vec<Vec<u8>> = vec![
        rlp_encode_u64(nonce),
        rlp_encode_u64(gas_price),
        rlp_encode_u64(gas_limit),
        rlp_encode_bytes(to),
        rlp_encode_u64(value),
        rlp_encode_bytes(data),
        rlp_encode_u64(v),
        rlp_encode_bytes(&strip_leading_zeros(r)),
        rlp_encode_bytes(&strip_leading_zeros(s)),
    ];
    rlp_encode_list(&items)
}

fn strip_leading_zeros(bytes: &[u8]) -> Vec<u8> {
    let first_nonzero = bytes.iter().position(|&b| b != 0).unwrap_or(bytes.len());
    if first_nonzero == bytes.len() {
        vec![]
    } else {
        bytes[first_nonzero..].to_vec()
    }
}

fn rlp_encode_u64(val: u64) -> Vec<u8> {
    if val == 0 {
        return vec![0x80]; // empty string
    }
    let bytes = val.to_be_bytes();
    let first_nonzero = bytes.iter().position(|&b| b != 0).unwrap_or(8);
    let significant = &bytes[first_nonzero..];
    rlp_encode_bytes(significant)
}

fn rlp_encode_bytes(bytes: &[u8]) -> Vec<u8> {
    if bytes.len() == 1 && bytes[0] < 0x80 {
        return vec![bytes[0]];
    }
    if bytes.is_empty() {
        return vec![0x80];
    }
    if bytes.len() <= 55 {
        let mut out = vec![(0x80 + bytes.len()) as u8];
        out.extend_from_slice(bytes);
        out
    } else {
        let len_bytes = to_minimal_be_bytes(bytes.len() as u64);
        let mut out = vec![(0xb7 + len_bytes.len()) as u8];
        out.extend_from_slice(&len_bytes);
        out.extend_from_slice(bytes);
        out
    }
}

fn rlp_encode_list(items: &[Vec<u8>]) -> Vec<u8> {
    let payload: Vec<u8> = items.iter().flatten().copied().collect();
    if payload.len() <= 55 {
        let mut out = vec![(0xc0 + payload.len()) as u8];
        out.extend_from_slice(&payload);
        out
    } else {
        let len_bytes = to_minimal_be_bytes(payload.len() as u64);
        let mut out = vec![(0xf7 + len_bytes.len()) as u8];
        out.extend_from_slice(&len_bytes);
        out.extend_from_slice(&payload);
        out
    }
}

fn to_minimal_be_bytes(val: u64) -> Vec<u8> {
    let bytes = val.to_be_bytes();
    let first_nonzero = bytes.iter().position(|&b| b != 0).unwrap_or(7);
    bytes[first_nonzero..].to_vec()
}
