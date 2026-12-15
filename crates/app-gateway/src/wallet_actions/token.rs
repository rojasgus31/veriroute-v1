//! Stateless HMAC action tokens.
//!
//! A token is `{wallet}|{canonical_json}|{expires_at}|{hex_mac}`. The MAC key is derived from the
//! gateway authority key by signing `sunroute:wallet-action-key:v1` and SHA-256-hashing the
//! signature. The canonical JSON is the intent with `action`, plus `to`/`amount`/`limit` when
//! present, serialized with sorted keys so it round-trips exactly.

use app_solana::AuthoritySigner;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

use crate::wallet_actions::intent::{parse_amount, Intent};
use app_solana::decode_pubkey_32;

type HmacSha256 = Hmac<Sha256>;

/// Errors opening a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenError {
    Malformed,
    BadMac,
    Expired,
    WalletMismatch,
}

impl TokenError {
    pub fn message(&self) -> &'static str {
        match self {
            TokenError::Malformed => "The action token was malformed.",
            TokenError::BadMac => {
                "The action token could not be verified. It may have been tampered with."
            }
            TokenError::Expired => "The action token has expired. Please request the action again.",
            TokenError::WalletMismatch => "The action token was issued for a different wallet.",
        }
    }
}

const DOMAIN: &[u8] = b"sunroute:wallet-action-key:v1";

/// Derive the MAC key: sign the domain string with the authority key, then SHA-256 the signature.
fn hmac_key(signer: &dyn AuthoritySigner) -> [u8; 32] {
    let sig = signer
        .sign_message(DOMAIN)
        .expect("authority signing key is valid");
    Sha256::digest(&sig).into()
}

/// MAC the payload with the derived key, return hex.
fn mac(key: &[u8; 32], payload: &[u8]) -> String {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC key is 32 bytes");
    mac.update(payload);
    hex::encode(mac.finalize().into_bytes())
}

/// Canonical JSON for an intent: `action` plus `to`/`amount`/`limit` when present.
fn canonical_intent(intent: &Intent) -> serde_json::Value {
    let mut m = serde_json::Map::new();
    m.insert(
        "action".to_string(),
        serde_json::Value::String(intent.action_name().to_string()),
    );
    if let Some(to) = intent.to_address() {
        m.insert("to".to_string(), serde_json::Value::String(to.to_string()));
    }
    if let Some(amt) = intent.amount_str() {
        m.insert("amount".to_string(), serde_json::Value::String(amt));
    }
    if let Some(lim) = intent.limit() {
        m.insert("limit".to_string(), serde_json::Value::Number(lim.into()));
    }
    serde_json::Value::Object(m)
}

/// Mint a token: `{wallet}|{canonical}|{expires_at}|{mac}`.
pub fn mint_token(
    signer: &dyn AuthoritySigner,
    intent: &Intent,
    wallet: &str,
    expires_at: i64,
) -> String {
    let key = hmac_key(signer);
    let canonical = serde_json::to_string(&canonical_intent(intent)).expect("intent serializes");
    let payload = format!("{wallet}|{canonical}|{expires_at}");
    let mac = mac(&key, payload.as_bytes());
    format!("{payload}|{mac}")
}

/// Open a token: verify MAC, expiry, and wallet. Returns the original intent.
pub fn open_token(
    signer: &dyn AuthoritySigner,
    token: &str,
    wallet: &str,
    now: i64,
) -> Result<Intent, TokenError> {
    let parts: Vec<&str> = token.split('|').collect();
    if parts.len() != 4 {
        return Err(TokenError::Malformed);
    }
    let [token_wallet, canonical_str, expires_str, mac_hex] = parts.as_slice() else {
        return Err(TokenError::Malformed);
    };
    let expires_at: i64 = expires_str.parse().map_err(|_| TokenError::Malformed)?;
    let key = hmac_key(signer);
    if !hmac_verify(
        &key,
        format!("{token_wallet}|{canonical_str}|{expires_at}").as_bytes(),
        mac_hex,
    ) {
        return Err(TokenError::BadMac);
    }
    if *token_wallet != wallet {
        return Err(TokenError::WalletMismatch);
    }
    if now >= expires_at {
        return Err(TokenError::Expired);
    }
    let canonical: serde_json::Value =
        serde_json::from_str(canonical_str).map_err(|_| TokenError::Malformed)?;
    let intent = Intent::from_canonical(&canonical).ok_or(TokenError::Malformed)?;
    if let Some(to) = intent.to_address() {
        if to == wallet {
            return Err(TokenError::Malformed);
        }
    }
    Ok(intent)
}

fn hmac_verify(key: &[u8; 32], payload: &[u8], expected_hex: &str) -> bool {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC key is 32 bytes");
    mac.update(payload);
    let Ok(expected_bytes) = hex::decode(expected_hex) else {
        return false;
    };
    mac.verify_slice(&expected_bytes).is_ok()
}

impl Intent {
    /// Parse canonical JSON back into an intent. No user-message or cap validation: that was
    /// done at mint time.
    fn from_canonical(value: &serde_json::Value) -> Option<Intent> {
        let obj = value.as_object()?;
        if !obj
            .keys()
            .all(|k| ["action", "to", "amount", "limit"].contains(&k.as_str()))
        {
            return None;
        }
        let action = value.get("action")?.as_str()?;
        match action {
            "get_balance" => Some(Intent::GetBalance),
            "get_token_balances" => Some(Intent::GetTokenBalances),
            "create_token_account" => Some(Intent::CreateTokenAccount),
            "get_recent_transactions" => {
                let n = value.get("limit")?.as_u64()?;
                if !(1..=5).contains(&n) {
                    return None;
                }
                Some(Intent::GetRecentTransactions { limit: n as u8 })
            }
            "transfer_sol" => {
                let to_raw = value.get("to")?.as_str()?;
                let bytes = decode_pubkey_32(to_raw, "recipient").ok()?;
                let to = bs58::encode(bytes).into_string();
                let lamports = parse_amount(value.get("amount")?.as_str()?, 9)?;
                Some(Intent::TransferSol { to, lamports })
            }
            "transfer_spl" => {
                let to_raw = value.get("to")?.as_str()?;
                let bytes = decode_pubkey_32(to_raw, "recipient").ok()?;
                let to = bs58::encode(bytes).into_string();
                let micros = parse_amount(value.get("amount")?.as_str()?, 6)?;
                Some(Intent::TransferSpl { to, micros })
            }
            "request_airdrop" => {
                let lamports = parse_amount(value.get("amount")?.as_str()?, 9)?;
                Some(Intent::RequestAirdrop { lamports })
            }
            _ => None,
        }
    }
}
