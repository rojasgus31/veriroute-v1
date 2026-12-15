use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::RwLock;
use std::time::Duration;

use app_config::{BrandConfig, SolanaCluster};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::SolanaError;

pub const SYSTEM_PROGRAM_ID: &str = "11111111111111111111111111111111";
pub const SPL_TOKEN_PROGRAM_ID: &str = "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA";
pub const SPL_TOKEN_2022_PROGRAM_ID: &str = "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb";

pub const DEVNET_USDC_MINT: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
pub const MAINNET_USDC_MINT: &str = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1";

pub const DEFAULT_DEVNET_CREDIT_MINT: &str = "CrEd1t2022DevnetM1nt11111111111111111111111";
pub const DEFAULT_DEVNET_TREASURY_WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
pub const DEFAULT_DEVNET_TREASURY_USDC_ATA: &str = "6FLzR1MfsZyBGwKTfTxt4b6MPKuXTw4qiWfuNUfeSLNG";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolanaSettlementConfig {
    pub rpc_url: String,
    pub credit_mint: String,
    pub usdc_mint: String,
    pub treasury_wallet: Option<String>,
    pub treasury_usdc_account: String,
}

impl SolanaSettlementConfig {
    pub fn default_for_brand(brand: &BrandConfig) -> Self {
        let scheme = "https";
        let (rpc_host, usdc_mint) = match brand.solana_cluster {
            SolanaCluster::Devnet => ("api.devnet.solana.com", DEVNET_USDC_MINT),
            SolanaCluster::MainnetBeta => ("api.mainnet-beta.solana.com", MAINNET_USDC_MINT),
        };

        let treasury_usdc_account = crate::tx_builder::derive_associated_token_address(
            DEFAULT_DEVNET_TREASURY_WALLET,
            usdc_mint,
            SPL_TOKEN_PROGRAM_ID,
        )
        .map(|(ata, _)| ata)
        .unwrap_or_else(|_| DEFAULT_DEVNET_TREASURY_USDC_ATA.to_string());

        Self {
            rpc_url: format!("{scheme}://{rpc_host}"),
            credit_mint: DEFAULT_DEVNET_CREDIT_MINT.to_string(),
            usdc_mint: usdc_mint.to_string(),
            treasury_wallet: Some(DEFAULT_DEVNET_TREASURY_WALLET.to_string()),
            treasury_usdc_account,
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
                if let Some(ref tw) = cfg.treasury_wallet {
                    if let Ok((ata, _)) = crate::tx_builder::derive_associated_token_address(
                        tw,
                        &cfg.usdc_mint,
                        SPL_TOKEN_PROGRAM_ID,
                    ) {
                        cfg.treasury_usdc_account = ata;
                    }
                }
            }
        }
        if let Ok(v) = std::env::var("TREASURY_USDC_WALLET") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                cfg.treasury_wallet = Some(trimmed.to_string());
                if let Ok((ata, _)) = crate::tx_builder::derive_associated_token_address(
                    trimmed,
                    &cfg.usdc_mint,
                    SPL_TOKEN_PROGRAM_ID,
                ) {
                    cfg.treasury_usdc_account = ata;
                }
            }
        }
        if let Ok(v) = std::env::var("TREASURY_USDC_ACCOUNT") {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                cfg.treasury_usdc_account = trimmed.to_string();
                if std::env::var("TREASURY_USDC_WALLET")
                    .map(|w| w.trim().is_empty())
                    .unwrap_or(true)
                {
                    cfg.treasury_wallet = None;
                }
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoAnchor {
    pub memo: String,
    pub signer: String,
    pub slot: u64,
    pub succeeded: bool,
}

/// Balance of one SPL token account, converted to 6-decimal base units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenBalance {
    pub mint: String,
    pub raw_amount: u64,
    pub decimals: u8,
}

/// One signature from `getSignaturesForAddress`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureInfo {
    pub signature: String,
    pub slot: u64,
    pub block_time: Option<u64>,
    pub failed: bool,
}

/// Outcome of `simulateTransaction`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimulationOutcome {
    pub ok: bool,
    pub error: Option<String>,
    pub logs: Vec<String>,
    pub post_accounts: Vec<Option<AccountSnapshot>>,
}

/// Snapshot of one account after simulation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountSnapshot {
    pub lamports: u64,
    pub token_raw_amount: Option<u64>,
}

/// Reads the Memo text, fee-paying signer and slot from a `jsonParsed` transaction. A failed
/// transaction is returned with `succeeded: false` so callers can report it; a transaction
/// without a Memo instruction is an error.
pub fn parse_json_parsed_memo_tx(tx_json: &Value) -> Result<MemoAnchor, SolanaError> {
    let memo = collect_all_instructions(tx_json)
        .into_iter()
        .find(|ix| {
            ix.get("programId").and_then(Value::as_str) == Some(crate::tx_builder::MEMO_PROGRAM_ID)
        })
        .and_then(|ix| ix.get("parsed").and_then(Value::as_str))
        .ok_or_else(|| {
            SolanaError::InvalidInstruction("transaction has no Memo instruction".to_string())
        })?;
    let signer = tx_json
        .pointer("/transaction/message/accountKeys/0/pubkey")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            SolanaError::InvalidInstruction("transaction has no fee payer".to_string())
        })?;
    let succeeded = tx_json
        .get("meta")
        .and_then(|meta| meta.get("err"))
        .is_none_or(Value::is_null);
    Ok(MemoAnchor {
        memo: memo.to_string(),
        signer: signer.to_string(),
        slot: tx_json.get("slot").and_then(Value::as_u64).unwrap_or(0),
        succeeded,
    })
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
        let decimals = tok_amt
            .get("decimals")
            .and_then(|d| d.as_u64())
            .unwrap_or(6) as u32;
        return Some(scale_raw_token_amount_to_micros(raw, decimals));
    }
    let raw_str = info.get("amount")?.as_str()?;
    let raw: u128 = raw_str.parse().ok()?;
    Some(scale_raw_token_amount_to_micros(raw, 6))
}

/// Params for `getTokenAccountsByOwner`: the filter must be a single-key map
/// (`{"programId": ...}`); `encoding` belongs in the options object. Combining them
/// is rejected by the RPC with -32602 "expected map with a single key".
#[doc(hidden)]
pub fn token_accounts_params(owner: &str) -> Value {
    json!([
        owner,
        {"programId": SPL_TOKEN_PROGRAM_ID},
        {"encoding": "jsonParsed", "commitment": "confirmed"}
    ])
}

pub fn parse_get_balance(result: &Value) -> Result<u64, SolanaError> {
    result
        .get("value")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| SolanaError::InvalidInstruction("getBalance response missing value".into()))
}

pub fn parse_get_token_balances(result: &Value) -> Result<Vec<TokenBalance>, SolanaError> {
    let accounts = result
        .get("value")
        .and_then(|v| v.as_array())
        .ok_or_else(|| {
            SolanaError::InvalidInstruction(
                "getTokenAccountsByOwner response missing value array".into(),
            )
        })?;
    let mut out = Vec::new();
    for acct in accounts.iter().take(20) {
        let info = acct
            .get("account")
            .and_then(|a| a.get("data"))
            .and_then(|d| d.get(0))
            .and_then(|d| d.get("parsed"))
            .and_then(|p| p.get("info"))
            .ok_or_else(|| {
                SolanaError::InvalidInstruction("token account missing parsed info".into())
            })?;
        let mint = info
            .get("mint")
            .and_then(|v| v.as_str())
            .ok_or_else(|| SolanaError::InvalidInstruction("token account missing mint".into()))?;
        let token_amount = info.get("tokenAmount").ok_or_else(|| {
            SolanaError::InvalidInstruction("token account missing tokenAmount".into())
        })?;
        let amount_str = token_amount
            .get("amount")
            .and_then(|v| v.as_str())
            .ok_or_else(|| SolanaError::InvalidInstruction("tokenAmount missing amount".into()))?;
        let raw: u128 = amount_str.parse().map_err(|_| {
            SolanaError::InvalidInstruction("tokenAmount amount is not a number".into())
        })?;
        let decimals = token_amount
            .get("decimals")
            .and_then(|v| v.as_u64())
            .unwrap_or(6) as u8;
        out.push(TokenBalance {
            mint: mint.to_string(),
            raw_amount: scale_raw_token_amount_to_micros(raw, decimals as u32) as u64,
            decimals,
        });
    }
    Ok(out)
}

pub fn parse_get_recent_signatures(
    result: &Value,
    limit: u8,
) -> Result<Vec<SignatureInfo>, SolanaError> {
    let arr = result.as_array().ok_or_else(|| {
        SolanaError::InvalidInstruction("getSignaturesForAddress response missing array".into())
    })?;
    let limit = limit.min(5) as usize;
    let mut out = Vec::new();
    for entry in arr.iter().take(limit) {
        out.push(SignatureInfo {
            signature: entry
                .get("signature")
                .and_then(|v| v.as_str())
                .ok_or_else(|| {
                    SolanaError::InvalidInstruction("signature entry missing signature".into())
                })?
                .to_string(),
            slot: entry.get("slot").and_then(|v| v.as_u64()).unwrap_or(0),
            block_time: entry
                .get("blockTime")
                .and_then(|v| v.as_i64())
                .map(|v| v as u64),
            failed: entry.get("err").map(|v| !v.is_null()).unwrap_or(false),
        });
    }
    Ok(out)
}

pub fn parse_simulate_transaction(result: &Value) -> Result<SimulationOutcome, SolanaError> {
    let value = result.get("value").ok_or_else(|| {
        SolanaError::InvalidInstruction("simulateTransaction response missing value".into())
    })?;
    let err = value.get("err");
    let ok = err.is_none() || err.unwrap().is_null();
    let error = err
        .and_then(|e| {
            if e.is_null() {
                None
            } else {
                Some(e.to_string())
            }
        })
        .map(|s| s.chars().take(200).collect::<String>());
    let logs = value
        .get("logs")
        .and_then(|v| v.as_array())
        .unwrap_or(&vec![])
        .iter()
        .take(20)
        .filter_map(|v| v.as_str())
        .map(|s| s.chars().take(200).collect::<String>())
        .collect();
    let post_accounts = value
        .get("accounts")
        .and_then(|v| v.as_array())
        .unwrap_or(&vec![])
        .iter()
        .map(|acct| {
            if acct.is_null() {
                return None;
            }
            let lamports = acct.get("lamports").and_then(|v| v.as_u64()).unwrap_or(0);
            let token_raw_amount = acct
                .get("data")
                .and_then(|d| d.get(0))
                .and_then(|d| d.get("parsed"))
                .and_then(|p| p.get("info"))
                .and_then(|i| i.get("tokenAmount"))
                .and_then(|t| t.get("amount"))
                .and_then(|a| a.as_str())
                .and_then(|s| s.parse::<u128>().ok())
                .and_then(|raw| {
                    let decimals = acct
                        .get("data")
                        .and_then(|d| d.get(0))
                        .and_then(|d| d.get("parsed"))
                        .and_then(|p| p.get("info"))
                        .and_then(|i| i.get("tokenAmount"))
                        .and_then(|d| d.get("decimals"))
                        .and_then(|d| d.as_u64())
                        .unwrap_or(6) as u32;
                    Some(scale_raw_token_amount_to_micros(raw, decimals) as u64)
                });
            Some(AccountSnapshot {
                lamports,
                token_raw_amount,
            })
        })
        .collect();
    Ok(SimulationOutcome {
        ok,
        error,
        logs,
        post_accounts,
    })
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

    fn fetch_latest_blockhash<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Ok(SYSTEM_PROGRAM_ID.to_string()) })
    }

    fn fetch_memo_anchor<'a>(
        &'a self,
        tx_signature: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<MemoAnchor, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::TransactionNotFound(tx_signature.to_string())) })
    }

    fn preflight_usdc_topup<'a>(
        &'a self,
        _payer_wallet: &'a str,
        _payer_usdc_ata: &'a str,
        _required_micros: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), SolanaError>> + Send + 'a>> {
        Box::pin(async move { Ok(()) })
    }

    fn get_balance_lamports<'a>(
        &'a self,
        _address: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<u64, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::RpcError("not supported".into())) })
    }

    fn get_token_balances<'a>(
        &'a self,
        _owner: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<TokenBalance>, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::RpcError("not supported".into())) })
    }

    fn get_recent_signatures<'a>(
        &'a self,
        _address: &'a str,
        _limit: u8,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SignatureInfo>, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::RpcError("not supported".into())) })
    }

    fn account_exists<'a>(
        &'a self,
        _address: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<bool, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::RpcError("not supported".into())) })
    }

    fn simulate_transaction<'a>(
        &'a self,
        _transaction_base64: &'a str,
        _watch: &'a [String],
    ) -> Pin<Box<dyn Future<Output = Result<SimulationOutcome, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::RpcError("not supported".into())) })
    }

    fn request_airdrop<'a>(
        &'a self,
        _address: &'a str,
        _lamports: u64,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async move { Err(SolanaError::RpcError("not supported".into())) })
    }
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

    async fn rpc_call(&self, method: &str, params: Value) -> Result<Value, SolanaError> {
        let req_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": method,
            "params": params,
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

        Ok(payload.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn fetch_parsed_tx(&self, tx_signature: &str) -> Result<Value, SolanaError> {
        let params = json!([
            tx_signature,
            {
                "encoding": "jsonParsed",
                "commitment": "confirmed",
                "maxSupportedTransactionVersion": 0
            }
        ]);

        for attempt in 0..12 {
            let result = self.rpc_call("getTransaction", params.clone()).await?;
            if !result.is_null() {
                return Ok(result);
            }
            if attempt < 11 {
                tokio::time::sleep(Duration::from_millis(650)).await;
            }
        }

        Err(SolanaError::TransactionNotFound(format!(
            "signature {tx_signature} not found at confirmed commitment"
        )))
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
            parse_json_parsed_usdc_transfer_tx(
                &tx_json,
                expected_usdc_mint,
                expected_destination_ata,
            )
        })
    }

    fn fetch_memo_anchor<'a>(
        &'a self,
        tx_signature: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<MemoAnchor, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let tx_json = self.fetch_parsed_tx(tx_signature).await?;
            parse_json_parsed_memo_tx(&tx_json)
        })
    }

    fn fetch_latest_blockhash<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let res = self
                .rpc_call("getLatestBlockhash", json!([{ "commitment": "confirmed" }]))
                .await?;
            res.get("value")
                .and_then(|v| v.get("blockhash"))
                .and_then(|b| b.as_str())
                .map(ToOwned::to_owned)
                .ok_or_else(|| {
                    SolanaError::RpcError(
                        "missing blockhash in getLatestBlockhash RPC response".to_string(),
                    )
                })
        })
    }

    fn preflight_usdc_topup<'a>(
        &'a self,
        payer_wallet: &'a str,
        payer_usdc_ata: &'a str,
        required_micros: u64,
    ) -> Pin<Box<dyn Future<Output = Result<(), SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let sol_res = self
                .rpc_call(
                    "getBalance",
                    json!([payer_wallet, { "commitment": "confirmed" }]),
                )
                .await?;
            let lamports = sol_res.get("value").and_then(|v| v.as_u64()).unwrap_or(0);
            if lamports < 10_000 {
                return Err(SolanaError::InvalidInstruction(format!(
                    "Wallet {payer_wallet} has 0 Devnet SOL for transaction fees. Request free Devnet SOL at faucet.solana.com first."
                )));
            }

            let req_usd = (required_micros as f64) / 1_000_000.0;
            let tok_res = self
                .rpc_call(
                    "getTokenAccountBalance",
                    json!([payer_usdc_ata, { "commitment": "confirmed" }]),
                )
                .await;

            let available_micros: u64 = match tok_res {
                Ok(val) => val
                    .get("value")
                    .and_then(|v| v.get("amount"))
                    .and_then(|a| a.as_str())
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0),
                Err(_) => 0,
            };

            if available_micros < required_micros {
                let have_usd = (available_micros as f64) / 1_000_000.0;
                return Err(SolanaError::InvalidInstruction(format!(
                    "Wallet {payer_wallet} has {have_usd:.2} Devnet USDC (needs {req_usd:.2} Devnet USDC). Mint free Devnet USDC at faucet.circle.com (select Solana Devnet), then try again."
                )));
            }

            Ok(())
        })
    }

    fn get_balance_lamports<'a>(
        &'a self,
        address: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<u64, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let res = self
                .rpc_call("getBalance", json!([address, {"commitment": "confirmed"}]))
                .await?;
            res.get("value")
                .and_then(|v| v.as_u64())
                .ok_or_else(|| SolanaError::InvalidInstruction("getBalance missing value".into()))
        })
    }

    fn get_token_balances<'a>(
        &'a self,
        owner: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<TokenBalance>, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let res = self
                .rpc_call("getTokenAccountsByOwner", token_accounts_params(owner))
                .await?;
            parse_get_token_balances(&res)
        })
    }

    fn get_recent_signatures<'a>(
        &'a self,
        address: &'a str,
        limit: u8,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SignatureInfo>, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let params = json!([address, {"limit": limit.min(5)}]);
            let res = self.rpc_call("getSignaturesForAddress", params).await?;
            parse_get_recent_signatures(&res, limit.min(5))
        })
    }

    fn account_exists<'a>(
        &'a self,
        address: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<bool, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let res = self
                .rpc_call(
                    "getAccountInfo",
                    json!([address, {"encoding": "jsonParsed", "commitment": "confirmed"}]),
                )
                .await?;
            Ok(res.get("value").map(|v| !v.is_null()).unwrap_or(false))
        })
    }

    fn simulate_transaction<'a>(
        &'a self,
        transaction_base64: &'a str,
        watch: &'a [String],
    ) -> Pin<Box<dyn Future<Output = Result<SimulationOutcome, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let params = json!([
                transaction_base64,
                {
                    "encoding": "base64",
                    "sigVerify": false,
                    "replaceRecentBlockhash": true,
                    "accounts": {"encoding": "jsonParsed", "addresses": watch}
                }
            ]);
            let res = self.rpc_call("simulateTransaction", params).await?;
            parse_simulate_transaction(&res)
        })
    }

    fn request_airdrop<'a>(
        &'a self,
        address: &'a str,
        lamports: u64,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let res = self
                .rpc_call("requestAirdrop", json!([address, lamports]))
                .await?;
            res.as_str().map(ToOwned::to_owned).ok_or_else(|| {
                SolanaError::InvalidInstruction("requestAirdrop missing signature".into())
            })
        })
    }
}

#[derive(Default)]
pub struct MockSolanaVerifier {
    burns: RwLock<HashMap<String, VerifiedBurnEvent>>,
    transfers: RwLock<HashMap<String, VerifiedTransferEvent>>,
    memo_anchors: RwLock<HashMap<String, MemoAnchor>>,
    balances: RwLock<HashMap<String, u64>>,
    token_balances: RwLock<HashMap<String, Vec<TokenBalance>>>,
    recent_signatures: RwLock<HashMap<String, Vec<SignatureInfo>>>,
    account_exists: RwLock<HashMap<String, bool>>,
    simulation: RwLock<Option<Result<SimulationOutcome, String>>>,
    airdrop: RwLock<Option<Result<String, String>>>,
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

    pub fn register_memo_anchor(&self, tx_signature: &str, anchor: MemoAnchor) {
        self.memo_anchors
            .write()
            .expect("mock memo anchors lock")
            .insert(tx_signature.trim().to_string(), anchor);
    }

    pub fn register_usdc_transfer(&self, tx_signature: &str, event: VerifiedTransferEvent) {
        self.transfers
            .write()
            .expect("mock transfers lock")
            .insert(tx_signature.trim().to_string(), event);
    }

    pub fn set_balance(&self, address: &str, lamports: u64) {
        self.balances
            .write()
            .expect("mock balances lock")
            .insert(address.trim().to_string(), lamports);
    }

    pub fn set_token_balances(&self, owner: &str, bals: Vec<TokenBalance>) {
        self.token_balances
            .write()
            .expect("mock token balances lock")
            .insert(owner.trim().to_string(), bals);
    }

    pub fn set_recent_signatures(&self, address: &str, sigs: Vec<SignatureInfo>) {
        self.recent_signatures
            .write()
            .expect("mock recent signatures lock")
            .insert(address.trim().to_string(), sigs);
    }

    pub fn set_account_exists(&self, address: &str, exists: bool) {
        self.account_exists
            .write()
            .expect("mock account exists lock")
            .insert(address.trim().to_string(), exists);
    }

    pub fn set_simulation(&self, outcome: Result<SimulationOutcome, String>) {
        self.simulation
            .write()
            .expect("mock simulation lock")
            .replace(outcome);
    }

    pub fn set_airdrop(&self, sig: Result<String, String>) {
        self.airdrop
            .write()
            .expect("mock airdrop lock")
            .replace(sig);
    }
}

impl SolanaRpcVerifier for MockSolanaVerifier {
    fn fetch_memo_anchor<'a>(
        &'a self,
        tx_signature: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<MemoAnchor, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            self.memo_anchors
                .read()
                .expect("mock memo anchors lock")
                .get(tx_signature.trim())
                .cloned()
                .ok_or_else(|| SolanaError::TransactionNotFound(tx_signature.to_string()))
        })
    }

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

    fn get_balance_lamports<'a>(
        &'a self,
        address: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<u64, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            self.balances
                .read()
                .expect("mock balances lock")
                .get(address.trim())
                .cloned()
                .ok_or_else(|| SolanaError::RpcError("not supported".into()))
        })
    }

    fn get_token_balances<'a>(
        &'a self,
        owner: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<TokenBalance>, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            self.token_balances
                .read()
                .expect("mock token balances lock")
                .get(owner.trim())
                .cloned()
                .ok_or_else(|| SolanaError::RpcError("not supported".into()))
        })
    }

    fn get_recent_signatures<'a>(
        &'a self,
        address: &'a str,
        limit: u8,
    ) -> Pin<Box<dyn Future<Output = Result<Vec<SignatureInfo>, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            let sigs = self
                .recent_signatures
                .read()
                .expect("mock recent signatures lock")
                .get(address.trim())
                .cloned()
                .unwrap_or_default();
            Ok(sigs.into_iter().take(limit.min(5) as usize).collect())
        })
    }

    fn account_exists<'a>(
        &'a self,
        address: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<bool, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            Ok(self
                .account_exists
                .read()
                .expect("mock account exists lock")
                .get(address.trim())
                .cloned()
                .unwrap_or(false))
        })
    }

    fn simulate_transaction<'a>(
        &'a self,
        _transaction_base64: &'a str,
        _watch: &'a [String],
    ) -> Pin<Box<dyn Future<Output = Result<SimulationOutcome, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            self.simulation
                .read()
                .expect("mock simulation lock")
                .clone()
                .unwrap_or(Err("not supported".to_string()))
                .map_err(|e| SolanaError::RpcError(e))
        })
    }

    fn request_airdrop<'a>(
        &'a self,
        _address: &'a str,
        _lamports: u64,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async move {
            self.airdrop
                .read()
                .expect("mock airdrop lock")
                .clone()
                .unwrap_or(Err("not supported".to_string()))
                .map_err(|e| SolanaError::RpcError(e))
        })
    }
}

#[cfg(test)]
mod memo_anchor_tests {
    use super::*;

    fn tx(memo: Option<&str>, err: Value) -> Value {
        let mut instructions = vec![json!({
            "programId": SYSTEM_PROGRAM_ID, "program": "system", "parsed": {"type": "transfer"}
        })];
        if let Some(text) = memo {
            instructions.push(json!({
                "program": "spl-memo", "programId": crate::tx_builder::MEMO_PROGRAM_ID, "parsed": text
            }));
        }
        json!({
            "slot": 4242,
            "meta": {"err": err},
            "transaction": {"message": {
                "accountKeys": [
                    {"pubkey": "PayerWallet1111", "signer": true, "writable": true},
                    {"pubkey": "Other", "signer": false, "writable": false}
                ],
                "instructions": instructions
            }}
        })
    }

    #[test]
    fn parse_memo_tx_reads_memo_signer_slot_and_failure() {
        let ok = parse_json_parsed_memo_tx(&tx(Some("sunroute:r1:abc"), Value::Null)).unwrap();
        assert_eq!(ok.memo, "sunroute:r1:abc");
        assert_eq!(ok.signer, "PayerWallet1111");
        assert_eq!(ok.slot, 4242);
        assert!(ok.succeeded);

        let failed =
            parse_json_parsed_memo_tx(&tx(Some("m"), json!({"InstructionError": [0, "x"]})))
                .unwrap();
        assert!(!failed.succeeded);

        assert!(parse_json_parsed_memo_tx(&tx(None, Value::Null)).is_err());
    }

    #[tokio::test]
    async fn mock_verifier_returns_only_registered_anchors() {
        let verifier = MockSolanaVerifier::new();
        let anchor = MemoAnchor {
            memo: "m".into(),
            signer: "s".into(),
            slot: 1,
            succeeded: true,
        };
        verifier.register_memo_anchor("sig1", anchor.clone());
        assert_eq!(verifier.fetch_memo_anchor("sig1").await.unwrap(), anchor);
        assert!(verifier.fetch_memo_anchor("other").await.is_err());
    }
}
