use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::RwLock;
use std::time::Duration;

use app_config::{BrandConfig, SolanaCluster};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::SolanaError;

pub const SPL_TOKEN_PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
pub const SPL_TOKEN_2022_PROGRAM_ID: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";

pub const DEVNET_USDC_MINT: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
pub const MAINNET_USDC_MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1";

pub const DEFAULT_DEVNET_CREDIT_MINT: &str = "CrEd1t2022DevnetM1nt11111111111111111111111";
pub const DEFAULT_DEVNET_TREASURY_USDC_ATA: &str = "TrEaSuRyUsDcAta1111111111111111111111111111";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolanaSettlementConfig {
    pub rpc_url: String,
    pub credit_mint: String,
    pub usdc_mint: String,
    pub treasury_usdc_account: String,
}

impl SolanaSettlementConfig {
    pub fn default_for_brand(brand: &BrandConfig) -> Self {
        let scheme = "https";
        let (rpc_host, usdc_mint) = match brand.solana_cluster {
            SolanaCluster::Devnet => ("api.devnet.solana.com", DEVNET_USDC_MINT),
            SolanaCluster::MainnetBeta => ("api.mainnet-beta.solana.com", MAINNET_USDC_MINT),
        };

        Self {
            rpc_url: format!("{scheme}://{rpc_host}"),
            credit_mint: DEFAULT_DEVNET_CREDIT_MINT.to_string(),
            usdc_mint: usdc_mint.to_string(),
            treasury_usdc_account: DEFAULT_DEVNET_TREASURY_USDC_ATA.to_string(),
        }
    }

    pub fn from_env_and_brand(brand: &BrandConfig) -> Self {
        let mut cfg = Self::default_for_brand(brand);
        if let Ok(v) = std::env::var("SOLANA_RPC_URL") {
            if !v.trim().is_empty() {
                cfg.rpc_url = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("CREDIT_TOKEN_MINT") {
            if !v.trim().is_empty() {
                cfg.credit_mint = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("USDC_TOKEN_MINT") {
            if !v.trim().is_empty() {
                cfg.usdc_mint = v.trim().to_string();
            }
        }
        if let Ok(v) = std::env::var("TREASURY_USDC_ACCOUNT") {
            if !v.trim().is_empty() {
                cfg.treasury_usdc_account = v.trim().to_string();
            }
        }
        cfg
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedBurnEvent {
    pub mint: String,
    pub authority_wallet: String,
    pub burned_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedTransferEvent {
    pub mint: String,
    pub authority_wallet: String,
    pub destination_account: String,
    pub amount_micros: i64,
}

fn collect_all_instructions(tx_json: &Value) -> Vec<&Value> {
    let mut out = Vec::new();
    if let Some(outer) = tx_json
        .get("transaction")
        .and_then(|t| t.get("message"))
        .and_then(|m| m.get("instructions"))
        .and_then(|i| i.as_array())
    {
        out.extend(outer.iter());
    }
    if let Some(inner_groups) = tx_json
        .get("meta")
        .and_then(|m| m.get("innerInstructions"))
        .and_then(|i| i.as_array())
    {
        for group in inner_groups {
            if let Some(ixs) = group.get("instructions").and_then(|i| i.as_array()) {
                out.extend(ixs.iter());
            }
        }
    }
    out
}

fn scale_raw_token_amount_to_micros(raw_amount: u128, decimals: u32) -> i64 {
    let scaled = if decimals == 6 {
        raw_amount
    } else if decimals > 6 {
        let divisor = 10u128.pow(decimals - 6);
        raw_amount / divisor
    } else {
        let mult = 10u128.pow(6 - decimals);
        raw_amount.saturating_mul(mult)
    };
    scaled.min(i64::MAX as u128) as i64
}

fn extract_micros_from_info(info: &Value) -> Option<i64> {
    if let Some(tok_amt) = info.get("tokenAmount") {
        let raw_str = tok_amt.get("amount")?.as_str()?;
        let raw: u128 = raw_str.parse().ok()?;
        let decimals = tok_amt.get("decimals").and_then(|d| d.as_u64()).unwrap_or(6) as u32;
        return Some(scale_raw_token_amount_to_micros(raw, decimals));
    }
    let raw_str = info.get("amount")?.as_str()?;
    let raw: u128 = raw_str.parse().ok()?;
    Some(scale_raw_token_amount_to_micros(raw, 6))
}

fn ensure_tx_succeeded(tx_json: &Value) -> Result<(), SolanaError> {
    let Some(meta) = tx_json.get("meta") else {
        return Err(SolanaError::InvalidInstruction(
            "missing transaction meta object".to_string(),
        ));
    };
    if let Some(err_val) = meta.get("err") {
        if !err_val.is_null() {
            return Err(SolanaError::TransactionFailed(err_val.to_string()));
        }
    }
    Ok(())
}

pub fn parse_json_parsed_burn_tx(
    tx_json: &Value,
    expected_credit_mint: &str,
) -> Result<VerifiedBurnEvent, SolanaError> {
    ensure_tx_succeeded(tx_json)?;

    for ix in collect_all_instructions(tx_json) {
        let prog_id = ix.get("programId").and_then(|v| v.as_str()).unwrap_or("");
        if prog_id != SPL_TOKEN_2022_PROGRAM_ID {
            continue;
        }
        let Some(parsed) = ix.get("parsed") else {
            continue;
        };
        let ix_type = parsed.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if ix_type != "burnChecked" && ix_type != "burn" {
            continue;
        }
        let Some(info) = parsed.get("info") else {
            continue;
        };
        let mint = info.get("mint").and_then(|v| v.as_str()).unwrap_or("");
        if mint != expected_credit_mint {
            continue;
        }
        let authority = info
            .get("authority")
            .or_else(|| info.get("multisigAuthority"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if authority.is_empty() {
            continue;
        }
        if let Some(burned_micros) = extract_micros_from_info(info) {
            if burned_micros > 0 {
                return Ok(VerifiedBurnEvent {
                    mint: mint.to_string(),
                    authority_wallet: authority.to_string(),
                    burned_micros,
                });
            }
        }
    }

    Err(SolanaError::InvalidInstruction(format!(
        "no confirmed SPL Token-2022 burnChecked instruction found for mint {expected_credit_mint}"
    )))
}

pub fn parse_json_parsed_usdc_transfer_tx(
    tx_json: &Value,
    expected_usdc_mint: &str,
    expected_destination_ata: &str,
) -> Result<VerifiedTransferEvent, SolanaError> {
    ensure_tx_succeeded(tx_json)?;

    for ix in collect_all_instructions(tx_json) {
        let prog_id = ix.get("programId").and_then(|v| v.as_str()).unwrap_or("");
        if prog_id != SPL_TOKEN_PROGRAM_ID && prog_id != SPL_TOKEN_2022_PROGRAM_ID {
            continue;
        }
        let Some(parsed) = ix.get("parsed") else {
            continue;
        };
        let ix_type = parsed.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if ix_type != "transferChecked" && ix_type != "transfer" {
            continue;
        }
        let Some(info) = parsed.get("info") else {
            continue;
        };
        let destination = info
            .get("destination")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if destination != expected_destination_ata {
            continue;
        }
        if let Some(mint) = info.get("mint").and_then(|v| v.as_str()) {
            if mint != expected_usdc_mint {
                continue;
            }
        }
        let authority = info
            .get("authority")
            .or_else(|| info.get("multisigAuthority"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        if authority.is_empty() {
            continue;
        }
        if let Some(amount_micros) = extract_micros_from_info(info) {
            if amount_micros > 0 {
                return Ok(VerifiedTransferEvent {
                    mint: expected_usdc_mint.to_string(),
                    authority_wallet: authority.to_string(),
                    destination_account: destination.to_string(),
                    amount_micros,
                });
            }
        }
    }

    Err(SolanaError::InvalidInstruction(format!(
        "no confirmed USDC transfer to treasury {expected_destination_ata} found"
    )))
}

pub trait SolanaRpcVerifier: Send + Sync {
    fn verify_credit_burn<'a>(
        &'a self,
        tx_signature: &'a str,
        expected_credit_mint: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedBurnEvent, SolanaError>> + Send + 'a>>;

    fn verify_usdc_transfer<'a>(
        &'a self,
        tx_signature: &'a str,
        expected_usdc_mint: &'a str,
        expected_destination_ata: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedTransferEvent, SolanaError>> + Send + 'a>>;
}

pub struct JsonRpcSolanaVerifier {
    rpc_url: String,
    client: reqwest::Client,
}

impl JsonRpcSolanaVerifier {
    pub fn new(rpc_url: impl Into<String>) -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .expect("failed to build Solana RPC reqwest client");
        Self {
            rpc_url: rpc_url.into(),
            client,
        }
    }

    async fn fetch_parsed_tx(&self, tx_signature: &str) -> Result<Value, SolanaError> {
        let req_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getTransaction",
            "params": [
                tx_signature,
                {
                    "encoding": "jsonParsed",
                    "commitment": "confirmed",
                    "maxSupportedTransactionVersion": 0
                }
            ]
        });

        let resp = self
            .client
            .post(&self.rpc_url)
            .json(&req_body)
            .send()
            .await
            .map_err(|e| SolanaError::RpcError(e.to_string()))?;

        if !resp.status().is_success() {
            return Err(SolanaError::RpcError(format!(
                "RPC HTTP status {}",
                resp.status()
            )));
        }

        let payload: Value = resp
            .json()
            .await
            .map_err(|e| SolanaError::RpcError(e.to_string()))?;

        if let Some(err) = payload.get("error") {
            return Err(SolanaError::RpcError(err.to_string()));
        }

        payload
            .get("result")
            .filter(|r| !r.is_null())
            .cloned()
            .ok_or_else(|| {
                SolanaError::TransactionNotFound(format!(
                    "signature {tx_signature} not found at confirmed commitment"
                ))
            })
    }
}

impl SolanaRpcVerifier for JsonRpcSolanaVerifier {
    fn verify_credit_burn<'a>(
        &'a self,
        tx_signature: &'a str,
        expected_credit_mint: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedBurnEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let tx_json = self.fetch_parsed_tx(tx_signature).await?;
            parse_json_parsed_burn_tx(&tx_json, expected_credit_mint)
        })
    }

    fn verify_usdc_transfer<'a>(
        &'a self,
        tx_signature: &'a str,
        expected_usdc_mint: &'a str,
        expected_destination_ata: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedTransferEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let tx_json = self.fetch_parsed_tx(tx_signature).await?;
            parse_json_parsed_usdc_transfer_tx(&tx_json, expected_usdc_mint, expected_destination_ata)
        })
    }
}

#[derive(Default)]
pub struct MockSolanaVerifier {
    burns: RwLock<HashMap<String, VerifiedBurnEvent>>,
    transfers: RwLock<HashMap<String, VerifiedTransferEvent>>,
}

impl MockSolanaVerifier {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_burn(&self, tx_signature: &str, event: VerifiedBurnEvent) {
        self.burns
            .write()
            .expect("mock burns lock")
            .insert(tx_signature.trim().to_string(), event);
    }

    pub fn register_usdc_transfer(&self, tx_signature: &str, event: VerifiedTransferEvent) {
        self.transfers
            .write()
            .expect("mock transfers lock")
            .insert(tx_signature.trim().to_string(), event);
    }
}

impl SolanaRpcVerifier for MockSolanaVerifier {
    fn verify_credit_burn<'a>(
        &'a self,
        tx_signature: &'a str,
        expected_credit_mint: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedBurnEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let ev = self
                .burns
                .read()
                .expect("mock burns lock")
                .get(tx_signature.trim())
                .cloned()
                .ok_or_else(|| SolanaError::TransactionNotFound(tx_signature.to_string()))?;

            if ev.mint != expected_credit_mint {
                return Err(SolanaError::InvalidInstruction(format!(
                    "burn mint mismatch: expected {expected_credit_mint}, got {}",
                    ev.mint
                )));
            }
            Ok(ev)
        })
    }

    fn verify_usdc_transfer<'a>(
        &'a self,
        tx_signature: &'a str,
        expected_usdc_mint: &'a str,
        expected_destination_ata: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedTransferEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let ev = self
                .transfers
                .read()
                .expect("mock transfers lock")
                .get(tx_signature.trim())
                .cloned()
                .ok_or_else(|| SolanaError::TransactionNotFound(tx_signature.to_string()))?;

            if ev.mint != expected_usdc_mint || ev.destination_account != expected_destination_ata {
                return Err(SolanaError::InvalidInstruction(
                    "transfer mint or destination treasury mismatch".to_string(),
                ));
            }
            Ok(ev)
        })
    }
}
