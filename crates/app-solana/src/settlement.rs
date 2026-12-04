use app_config::BrandConfig;
use app_db::{Database, PointsReason, SignaturePurpose};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use rusqlite::{params, ErrorCode, OptionalExtension};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    rpc::{SolanaRpcVerifier, SolanaSettlementConfig, VerifiedBurnEvent, VerifiedTransferEvent},
    SolanaError,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditActivationReceipt {
    pub tx_signature: String,
    pub api_key_id: String,
    pub owner_wallet: String,
    pub credited_micros: i64,
    pub new_balance_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct X402PaymentChallenge {
    pub version: String,
    pub network: String,
    pub resource: String,
    pub required_micros: i64,
    pub usdc_mint: String,
    pub credit_mint: String,
    pub recipient_ata: String,
    pub schemes: Vec<String>,
}

impl X402PaymentChallenge {
    pub fn to_header_base64(&self) -> String {
        let json_bytes = serde_json::to_vec(self).unwrap_or_default();
        BASE64_STD.encode(json_bytes)
    }
}

pub fn build_x402_challenge(
    brand: &BrandConfig,
    cfg: &SolanaSettlementConfig,
    required_micros: i64,
    resource: &str,
) -> X402PaymentChallenge {
    X402PaymentChallenge {
        version: "x402-solana-v1".to_string(),
        network: format!("solana:{}", brand.solana_cluster.as_str()),
        resource: resource.to_string(),
        required_micros: required_micros.max(1),
        usdc_mint: cfg.usdc_mint.clone(),
        credit_mint: cfg.credit_mint.clone(),
        recipient_ata: cfg.treasury_usdc_account.clone(),
        schemes: vec![
            "solana-usdc-tx".to_string(),
            "solana-credit-burn".to_string(),
            "solana-pay-channel-voucher".to_string(),
        ],
    }
}

pub(crate) struct ImmediateSqliteTx<'a> {
    conn: &'a rusqlite::Connection,
    committed: bool,
}

impl<'a> ImmediateSqliteTx<'a> {
    pub(crate) fn begin(conn: &'a rusqlite::Connection) -> Result<Self, SolanaError> {
        conn.execute_batch("BEGIN IMMEDIATE")?;
        Ok(Self {
            conn,
            committed: false,
        })
    }

    pub(crate) fn commit(mut self) -> Result<(), SolanaError> {
        self.conn.execute_batch("COMMIT")?;
        self.committed = true;
        Ok(())
    }
}

impl Drop for ImmediateSqliteTx<'_> {
    fn drop(&mut self) {
        if !self.committed {
            let _ = self.conn.execute_batch("ROLLBACK");
        }
    }
}

pub fn validate_tx_signature_shape(sig: &str) -> Result<String, SolanaError> {
    let trimmed = sig.trim();
    if trimmed.is_empty() {
        return Err(SolanaError::InvalidSignature(
            "empty Solana transaction signature".to_string(),
        ));
    }
    let decoded = bs58::decode(trimmed)
        .into_vec()
        .map_err(|e| SolanaError::InvalidSignature(format!("invalid base58 tx signature: {e}")))?;
    if decoded.len() != 64 {
        return Err(SolanaError::InvalidSignature(format!(
            "Solana signature must decode to 64 bytes, got {}",
            decoded.len()
        )));
    }
    Ok(trimmed.to_string())
}

fn atomic_credit_with_replay_guard(
    db: &Database,
    signature_key: &str,
    purpose: SignaturePurpose,
    expected_authority_wallet: &str,
    api_key_id: &str,
    credit_micros: i64,
    now_ts: i64,
) -> Result<CreditActivationReceipt, SolanaError> {
    let conn = db.connection();
    let tx = ImmediateSqliteTx::begin(conn)?;

    let key_row: Option<(String, i64)> = conn
        .query_row(
            "SELECT owner_wallet, balance_micros FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    let (owner_wallet, current_balance) = key_row.ok_or_else(|| {
        SolanaError::UnknownApiKey(format!("API key id '{api_key_id}' not found"))
    })?;

    if owner_wallet != expected_authority_wallet {
        return Err(SolanaError::WalletMismatch {
            expected: owner_wallet,
            actual: expected_authority_wallet.to_string(),
        });
    }

    let insert_sig = conn.execute(
        "INSERT INTO processed_signatures (
            tx_signature, purpose, wallet, amount_micros, processed_at
         ) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            signature_key,
            purpose.as_str(),
            owner_wallet,
            credit_micros,
            now_ts,
        ],
    );

    match insert_sig {
        Ok(_) => {}
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == ErrorCode::ConstraintViolation =>
        {
            return Err(SolanaError::ReplaySignature(signature_key.to_string()));
        }
        Err(other) => return Err(SolanaError::Sqlite(other)),
    }

    let new_balance_micros = current_balance.saturating_add(credit_micros);
    conn.execute(
        "UPDATE api_keys SET balance_micros = ?1 WHERE id = ?2",
        params![new_balance_micros, api_key_id],
    )?;

    let points = (credit_micros / 100_000).max(1);
    conn.execute(
        "INSERT INTO points_ledger (id, wallet_or_key_id, reason, points, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            format!("pts_{}", Uuid::new_v4()),
            owner_wallet,
            PointsReason::InferenceSpend.as_str(),
            points,
            now_ts,
        ],
    )?;

    tx.commit()?;

    Ok(CreditActivationReceipt {
        tx_signature: signature_key.to_string(),
        api_key_id: api_key_id.to_string(),
        owner_wallet,
        credited_micros: credit_micros,
        new_balance_micros,
    })
}

pub fn apply_verified_burn(
    db: &Database,
    normalized_sig: &str,
    burn_ev: &VerifiedBurnEvent,
    api_key_id: &str,
    now_ts: i64,
) -> Result<CreditActivationReceipt, SolanaError> {
    atomic_credit_with_replay_guard(
        db,
        normalized_sig,
        SignaturePurpose::CreditBurn,
        &burn_ev.authority_wallet,
        api_key_id,
        burn_ev.burned_micros,
        now_ts,
    )
}

pub fn apply_verified_x402_transfer(
    db: &Database,
    normalized_sig: &str,
    transfer_ev: &VerifiedTransferEvent,
    api_key_id: &str,
    min_required_micros: i64,
    now_ts: i64,
) -> Result<CreditActivationReceipt, SolanaError> {
    if transfer_ev.amount_micros < min_required_micros {
        return Err(SolanaError::InsufficientPayment {
            required_micros: min_required_micros,
            paid_micros: transfer_ev.amount_micros,
        });
    }

    atomic_credit_with_replay_guard(
        db,
        normalized_sig,
        SignaturePurpose::X402Payment,
        &transfer_ev.authority_wallet,
        api_key_id,
        transfer_ev.amount_micros,
        now_ts,
    )
}

pub async fn activate_credit_burn(
    db: &Database,
    verifier: &dyn SolanaRpcVerifier,
    cfg: &SolanaSettlementConfig,
    tx_signature: &str,
    api_key_id: &str,
    now_ts: i64,
) -> Result<CreditActivationReceipt, SolanaError> {
    let normalized_sig = validate_tx_signature_shape(tx_signature)?;
    let burn_ev = verifier
        .verify_credit_burn(&normalized_sig, &cfg.credit_mint)
        .await?;

    apply_verified_burn(db, &normalized_sig, &burn_ev, api_key_id, now_ts)
}

pub async fn settle_x402_payment(
    db: &Database,
    verifier: &dyn SolanaRpcVerifier,
    cfg: &SolanaSettlementConfig,
    tx_signature: &str,
    api_key_id: &str,
    min_required_micros: i64,
    now_ts: i64,
) -> Result<CreditActivationReceipt, SolanaError> {
    let normalized_sig = validate_tx_signature_shape(tx_signature)?;
    let transfer_ev = verifier
        .verify_usdc_transfer(&normalized_sig, &cfg.usdc_mint, &cfg.treasury_usdc_account)
        .await?;

    apply_verified_x402_transfer(
        db,
        &normalized_sig,
        &transfer_ev,
        api_key_id,
        min_required_micros,
        now_ts,
    )
}
