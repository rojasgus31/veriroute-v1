use app_config::SolanaCluster;
use app_db::{Database, SignaturePurpose};
use rusqlite::{params, ErrorCode, OptionalExtension};
use serde::{Deserialize, Serialize};

use crate::{
    settlement::ImmediateSqliteTx,
    signer::verify_ed25519_signature,
    SolanaError,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelAccountState {
    pub channel_id: String,
    pub payer_wallet: String,
    pub escrow_cap_micros: i64,
    pub claimed_micros: i64,
    pub last_nonce: u64,
    pub expiry_ts: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedChannelVoucher {
    pub channel_id: String,
    pub payer_wallet: String,
    pub cumulative_micros: i64,
    pub nonce: u64,
    pub signature_base58: String,
}

impl SignedChannelVoucher {
    pub fn canonical_message(
        cluster: SolanaCluster,
        channel_id: &str,
        cumulative_micros: i64,
        nonce: u64,
    ) -> Vec<u8> {
        format!(
            "veriroute:channel:v1|{}|{}|{}|{}",
            cluster.as_str(),
            channel_id.trim(),
            cumulative_micros,
            nonce
        )
        .into_bytes()
    }
}

pub fn verify_and_claim_channel_voucher(
    db: &Database,
    cluster: SolanaCluster,
    channel: &mut ChannelAccountState,
    voucher: &SignedChannelVoucher,
    api_key_id: &str,
    now_ts: i64,
) -> Result<i64, SolanaError> {
    if now_ts > channel.expiry_ts {
        return Err(SolanaError::ChannelExpired(channel.channel_id.clone()));
    }

    if voucher.channel_id != channel.channel_id || voucher.payer_wallet != channel.payer_wallet {
        return Err(SolanaError::InvalidInstruction(
            "voucher channel_id or payer_wallet mismatch".to_string(),
        ));
    }

    if voucher.nonce <= channel.last_nonce || voucher.cumulative_micros <= channel.claimed_micros {
        return Err(SolanaError::StaleChannelVoucher {
            last_nonce: channel.last_nonce,
            got_nonce: voucher.nonce,
            claimed_micros: channel.claimed_micros,
            got_cumulative_micros: voucher.cumulative_micros,
        });
    }

    if voucher.cumulative_micros > channel.escrow_cap_micros {
        return Err(SolanaError::ChannelCapExceeded {
            escrow_cap_micros: channel.escrow_cap_micros,
            requested_cumulative_micros: voucher.cumulative_micros,
        });
    }

    let message = SignedChannelVoucher::canonical_message(
        cluster,
        &voucher.channel_id,
        voucher.cumulative_micros,
        voucher.nonce,
    );
    verify_ed25519_signature(&voucher.payer_wallet, &message, &voucher.signature_base58)?;

    let delta_micros = voucher.cumulative_micros - channel.claimed_micros;
    let replay_key = format!("chan:{}:{}", voucher.channel_id, voucher.nonce);

    let conn = db.connection();
    let tx = ImmediateSqliteTx::begin(conn)?;

    let owner_wallet: Option<String> = conn
        .query_row(
            "SELECT owner_wallet FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| r.get(0),
        )
        .optional()?;

    let owner_wallet = owner_wallet
        .ok_or_else(|| SolanaError::UnknownApiKey(format!("API key '{api_key_id}' not found")))?;

    if owner_wallet != voucher.payer_wallet {
        return Err(SolanaError::WalletMismatch {
            expected: owner_wallet,
            actual: voucher.payer_wallet.clone(),
        });
    }

    let sig_insert = conn.execute(
        "INSERT INTO processed_signatures (
            tx_signature, purpose, wallet, amount_micros, processed_at
         ) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            replay_key,
            SignaturePurpose::X402Payment.as_str(),
            voucher.payer_wallet,
            delta_micros,
            now_ts,
        ],
    );

    match sig_insert {
        Ok(_) => {}
        Err(rusqlite::Error::SqliteFailure(err, _))
            if err.code == ErrorCode::ConstraintViolation =>
        {
            return Err(SolanaError::ReplaySignature(replay_key));
        }
        Err(other) => return Err(SolanaError::Sqlite(other)),
    }

    conn.execute(
        "UPDATE api_keys SET balance_micros = balance_micros + ?1 WHERE id = ?2",
        params![delta_micros, api_key_id],
    )?;

    tx.commit()?;

    channel.claimed_micros = voucher.cumulative_micros;
    channel.last_nonce = voucher.nonce;
    Ok(delta_micros)
}
