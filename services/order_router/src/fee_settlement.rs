use std::time::Duration;

use k256::ecdsa::SigningKey;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use sha3::{Digest, Keccak256};
use sqlx::PgPool;
use tokio::sync::broadcast;

use crate::config::Config;
use crate::db;
use crate::error::{OrderRouterError, Result};
use signer::encryption::decrypt_private_key;

const USDC_E_ADDRESS: &str = "0x2791Bca1f2de4661ED88A30C99A7a9449Aa84174";
const TRANSFER_SELECTOR: [u8; 4] = [0xa9, 0x05, 0x9c, 0xbb];
const MIN_MATIC_WEI: u128 = 50_000_000_000_000_000;
const DRIP_MATIC_WEI: u64 = 100_000_000_000_000_000;

pub async fn run_loop(
    db_pool: std::sync::Arc<PgPool>,
    config: std::sync::Arc<Config>,
    mut shutdown_rx: broadcast::Receiver<()>,
) -> anyhow::Result<()> {
    if !config.copy_fee_enabled {
        tracing::info!("Copy fee disabled; settlement loop idle");
        loop {
            if shutdown_rx.try_recv().is_ok() {
                break;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        return Ok(());
    }

    let treasury = config.fee_treasury_address.clone().ok_or_else(|| {
        anyhow::anyhow!("COPY_FEE_ENABLED=true requires FEE_TREASURY_ADDRESS")
    })?;

    let interval = Duration::from_secs(config.fee_settlement_interval_secs.max(5));
    tracing::info!(
        threshold = %config.fee_settlement_threshold_usdc,
        interval_secs = config.fee_settlement_interval_secs,
        treasury = %treasury,
        "Starting fee settlement loop"
    );

    loop {
        if shutdown_rx.try_recv().is_ok() {
            tracing::info!("Stopping fee settlement loop");
            break;
        }

        let candidates = db::get_fee_settlement_candidates(
            db_pool.as_ref(),
            config.fee_settlement_threshold_usdc,
        ).await?;

        for candidate in candidates {
            let amount_units = decimal_to_usdc_units(candidate.unsettled_usdc);
            if amount_units == 0 {
                continue;
            }
            let amount_usdc = usdc_units_to_decimal(amount_units);

            match settle_single(
                &candidate.private_key_encrypted,
                &candidate.session_key_address,
                &treasury,
                amount_units,
            ).await {
                Ok(tx_hash) => {
                    db::record_fee_settlement_success(
                        db_pool.as_ref(),
                        candidate.relationship_id,
                        amount_usdc,
                        &tx_hash,
                    ).await?;
                    tracing::info!(
                        relationship_id = %candidate.relationship_id,
                        session_key_id = %candidate.session_key_id,
                        tx_hash = %tx_hash,
                        amount_usdc = %amount_usdc,
                        "Fee settlement confirmed"
                    );
                }
                Err(err) => {
                    db::record_fee_settlement_failure(
                        db_pool.as_ref(),
                        candidate.relationship_id,
                        amount_usdc,
                        &err.to_string(),
                    ).await?;
                    tracing::warn!(
                        relationship_id = %candidate.relationship_id,
                        session_key_id = %candidate.session_key_id,
                        error = %err,
                        "Fee settlement failed, will retry later"
                    );
                }
            }
        }

        tokio::time::sleep(interval).await;
    }

    Ok(())
}

async fn settle_single(
    encrypted_private_key: &str,
    sender: &str,
    treasury: &str,
    amount_units: u128,
) -> Result<String> {
    let private_key = decrypt_session_key(encrypted_private_key)?;
    ensure_gas(&private_key, sender).await?;
    transfer_usdc(&private_key, treasury, amount_units).await
}

fn decrypt_session_key(encrypted: &str) -> Result<Vec<u8>> {
    let encryption_key_hex = std::env::var("ENCRYPTION_KEY")
        .map_err(|_| OrderRouterError::Config("ENCRYPTION_KEY not set".to_string()))?;
    let trimmed = encryption_key_hex.strip_prefix("0x").unwrap_or(&encryption_key_hex);
    let key = hex::decode(trimmed)
        .map_err(|_| OrderRouterError::Config("ENCRYPTION_KEY is not valid hex".to_string()))?;
    decrypt_private_key(encrypted, &key)
        .map_err(|e| OrderRouterError::SigningService(format!("Decrypt session key failed: {}", e)))
}

fn decimal_to_usdc_units(amount: Decimal) -> u128 {
    let scaled = amount * Decimal::from(1_000_000u64);
    scaled.floor().to_u128().unwrap_or(0)
}

fn usdc_units_to_decimal(units: u128) -> Decimal {
    Decimal::from_i128_with_scale(units as i128, 6)
}

fn encode_transfer(to: &str, amount: u128) -> Result<Vec<u8>> {
    let to_bytes = parse_address(to)?;
    let mut data = Vec::with_capacity(68);
    data.extend_from_slice(&TRANSFER_SELECTOR);
    data.extend_from_slice(&[0u8; 12]);
    data.extend_from_slice(&to_bytes);
    let mut amount_bytes = [0u8; 32];
    amount_bytes[16..].copy_from_slice(&amount.to_be_bytes());
    data.extend_from_slice(&amount_bytes);
    Ok(data)
}

fn parse_address(addr: &str) -> Result<[u8; 20]> {
    let hex_str = addr.strip_prefix("0x").unwrap_or(addr);
    let bytes = hex::decode(hex_str)
        .map_err(|_| OrderRouterError::InvalidOrder(format!("Invalid address {}", addr)))?;
    if bytes.len() != 20 {
        return Err(OrderRouterError::InvalidOrder(format!("Address must be 20 bytes: {}", addr)));
    }
    let mut arr = [0u8; 20];
    arr.copy_from_slice(&bytes);
    Ok(arr)
}

async fn ensure_gas(private_key: &[u8], sender: &str) -> Result<()> {
    let balance = get_matic_balance(sender).await?;
    if balance >= MIN_MATIC_WEI {
        return Ok(());
    }
    let gas_tank_hex = std::env::var("GAS_TANK_PRIVATE_KEY")
        .map_err(|_| OrderRouterError::Config("GAS_TANK_PRIVATE_KEY not set".to_string()))?;
    let gas_tank_key = hex::decode(gas_tank_hex.strip_prefix("0x").unwrap_or(&gas_tank_hex))
        .map_err(|_| OrderRouterError::Config("GAS_TANK_PRIVATE_KEY invalid hex".to_string()))?;
    let _ = send_tx_full(&gas_tank_key, sender, vec![], DRIP_MATIC_WEI, 21_000).await?;
    let _ = private_key;
    Ok(())
}

async fn get_matic_balance(address: &str) -> Result<u128> {
    let rpc = polygon_rpc_url()?;
    let client = reqwest::Client::new();
    let result = jsonrpc_call(
        &client,
        &rpc,
        "eth_getBalance",
        serde_json::json!([address, "latest"]),
    )
    .await?;
    let hex_str = result.as_str().unwrap_or("0x0").trim_start_matches("0x");
    Ok(u128::from_str_radix(hex_str, 16).unwrap_or(0))
}

async fn transfer_usdc(private_key: &[u8], to: &str, amount: u128) -> Result<String> {
    let data = encode_transfer(to, amount)?;
    send_tx_full(private_key, USDC_E_ADDRESS, data, 0, 120_000).await
}

fn polygon_rpc_url() -> Result<String> {
    std::env::var("POLYGON_RPC_URL")
        .map_err(|_| OrderRouterError::Config("POLYGON_RPC_URL not set".to_string()))
}

async fn send_tx_full(
    private_key_bytes: &[u8],
    to: &str,
    data: Vec<u8>,
    value_wei: u64,
    gas_limit: u64,
) -> Result<String> {
    let rpc_url = polygon_rpc_url()?;
    let signing_key = SigningKey::from_bytes(private_key_bytes.into())
        .map_err(|e| OrderRouterError::SigningService(format!("Invalid private key: {}", e)))?;
    let verifying_key = signing_key.verifying_key();
    let pk = verifying_key.to_encoded_point(false);
    let addr_hash = Keccak256::digest(&pk.as_bytes()[1..]);
    let sender = format!("0x{}", hex::encode(&addr_hash[12..]));

    let client = reqwest::Client::new();
    let nonce = u64_from_hex(
        &jsonrpc_call(
            &client,
            &rpc_url,
            "eth_getTransactionCount",
            serde_json::json!([sender, "pending"]),
        )
        .await?,
    )?;
    let gas_price = u64_from_hex(
        &jsonrpc_call(&client, &rpc_url, "eth_gasPrice", serde_json::json!([])).await?,
    )?;
    let to_bytes = parse_address(to)?;
    let chain_id = 137u64;

    let unsigned_tx =
        rlp_encode_unsigned_tx(nonce, gas_price, gas_limit, &to_bytes, value_wei, &data, chain_id);
    let hash = Keccak256::digest(&unsigned_tx);
    let (signature, recid) = signing_key
        .sign_prehash_recoverable(&hash)
        .map_err(|e| OrderRouterError::SigningService(format!("Signing failed: {}", e)))?;
    let (r_bytes, s_bytes) = signature.split_bytes();
    let v = recid.to_byte() as u64 + chain_id * 2 + 35;
    let signed_tx = rlp_encode_signed_tx(
        nonce,
        gas_price,
        gas_limit,
        &to_bytes,
        value_wei,
        &data,
        v,
        &r_bytes,
        &s_bytes,
    );
    let raw_tx = format!("0x{}", hex::encode(&signed_tx));
    let send_resp = jsonrpc_call(
        &client,
        &rpc_url,
        "eth_sendRawTransaction",
        serde_json::json!([raw_tx]),
    )
    .await?;
    let tx_hash = send_resp
        .as_str()
        .ok_or_else(|| OrderRouterError::Http("Missing tx hash".to_string()))?
        .to_string();
    wait_for_tx(&client, &rpc_url, &tx_hash).await?;
    Ok(tx_hash)
}

async fn wait_for_tx(client: &reqwest::Client, rpc_url: &str, tx_hash: &str) -> Result<()> {
    for _ in 0..30 {
        let resp = jsonrpc_call(
            client,
            rpc_url,
            "eth_getTransactionReceipt",
            serde_json::json!([tx_hash]),
        )
        .await?;
        if !resp.is_null() {
            let status = resp.get("status").and_then(|s| s.as_str()).unwrap_or("0x0");
            if status == "0x1" {
                return Ok(());
            }
            return Err(OrderRouterError::Http(format!("Settlement tx reverted: {}", tx_hash)));
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    Err(OrderRouterError::Http(format!("Settlement tx not mined: {}", tx_hash)))
}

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
        .map_err(|e| OrderRouterError::Http(format!("RPC request failed: {}", e)))?;
    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| OrderRouterError::Http(format!("RPC parse failed: {}", e)))?;
    if let Some(err) = json.get("error") {
        return Err(OrderRouterError::Http(format!("RPC error: {}", err)));
    }
    json.get("result")
        .cloned()
        .ok_or_else(|| OrderRouterError::Http("RPC result missing".to_string()))
}

fn u64_from_hex(val: &serde_json::Value) -> Result<u64> {
    let s = val
        .as_str()
        .ok_or_else(|| OrderRouterError::Http("Expected hex string".to_string()))?;
    u64::from_str_radix(s.trim_start_matches("0x"), 16)
        .map_err(|e| OrderRouterError::Http(format!("Invalid hex u64: {}", e)))
}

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
        return vec![0x80];
    }
    let bytes = val.to_be_bytes();
    let first_nonzero = bytes.iter().position(|&b| b != 0).unwrap_or(8);
    rlp_encode_bytes(&bytes[first_nonzero..])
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

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    #[test]
    fn test_decimal_to_usdc_units_flooring() {
        assert_eq!(decimal_to_usdc_units(dec!(1.2345678)), 1_234_567);
    }

    #[test]
    fn test_usdc_units_to_decimal() {
        assert_eq!(usdc_units_to_decimal(1_500_000), dec!(1.5));
    }
}
