use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    rpc::{SPL_TOKEN_PROGRAM_ID, SYSTEM_PROGRAM_ID},
    SolanaError,
};

pub const ASSOCIATED_TOKEN_PROGRAM_ID: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedUsdcTopupTx {
    pub transaction_base64: String,
    pub message_base58: String,
    pub payer_wallet: String,
    pub payer_usdc_ata: String,
    pub treasury_wallet: Option<String>,
    pub treasury_usdc_ata: String,
    pub usdc_mint: String,
    pub amount_micros: u64,
    pub recent_blockhash: String,
}

pub fn decode_pubkey_32(addr: &str, label: &str) -> Result<[u8; 32], SolanaError> {
    let bytes = bs58::decode(addr.trim()).into_vec().map_err(|e| {
        SolanaError::InvalidSignature(format!("invalid base58 {label} '{addr}': {e}"))
    })?;
    if bytes.len() != 32 {
        return Err(SolanaError::InvalidSignature(format!(
            "{label} '{addr}' must decode to 32 bytes, got {}",
            bytes.len()
        )));
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&bytes);
    Ok(out)
}

fn is_on_ed25519_curve(bytes: &[u8; 32]) -> bool {
    VerifyingKey::from_bytes(bytes).is_ok()
}

pub fn find_program_address(
    seeds: &[&[u8]],
    program_id: &[u8; 32],
) -> Result<([u8; 32], u8), SolanaError> {
    for bump in (0u8..=255).rev() {
        let mut hasher = Sha256::new();
        for seed in seeds {
            hasher.update(seed);
        }
        hasher.update([bump]);
        hasher.update(program_id);
        hasher.update(b"ProgramDerivedAddress");
        let digest = hasher.finalize();
        let mut candidate = [0u8; 32];
        candidate.copy_from_slice(&digest);
        if !is_on_ed25519_curve(&candidate) {
            return Ok((candidate, bump));
        }
    }
    Err(SolanaError::InvalidInstruction(
        "failed to find valid off-curve Solana PDA".to_string(),
    ))
}

pub fn derive_associated_token_address(
    owner_wallet: &str,
    mint: &str,
    token_program_id: &str,
) -> Result<(String, u8), SolanaError> {
    let owner = decode_pubkey_32(owner_wallet, "owner wallet")?;
    let mint_pk = decode_pubkey_32(mint, "token mint")?;
    let token_prog = decode_pubkey_32(token_program_id, "token program")?;
    let ata_prog = decode_pubkey_32(ASSOCIATED_TOKEN_PROGRAM_ID, "associated token program")?;

    let (pda, bump) = find_program_address(&[&owner, &token_prog, &mint_pk], &ata_prog)?;
    Ok((bs58::encode(pda).into_string(), bump))
}

#[derive(Clone, Copy)]
struct AccountMetaSpec {
    pubkey: [u8; 32],
    is_signer: bool,
    is_writable: bool,
}

struct InstructionSpec {
    program_id: [u8; 32],
    accounts: Vec<AccountMetaSpec>,
    data: Vec<u8>,
}

fn encode_compact_u16(mut val: usize, out: &mut Vec<u8>) {
    loop {
        let mut elem = (val & 0x7f) as u8;
        val >>= 7;
        if val == 0 {
            out.push(elem);
            break;
        } else {
            elem |= 0x80;
            out.push(elem);
        }
    }
}

fn compile_legacy_transaction(
    fee_payer: [u8; 32],
    recent_blockhash: [u8; 32],
    instructions: &[InstructionSpec],
) -> (Vec<u8>, Vec<u8>) {
    let mut metas: Vec<AccountMetaSpec> = vec![AccountMetaSpec {
        pubkey: fee_payer,
        is_signer: true,
        is_writable: true,
    }];

    let mut upsert = |pubkey: [u8; 32], is_signer: bool, is_writable: bool| {
        if let Some(existing) = metas.iter_mut().find(|m| m.pubkey == pubkey) {
            existing.is_signer |= is_signer;
            existing.is_writable |= is_writable;
        } else {
            metas.push(AccountMetaSpec {
                pubkey,
                is_signer,
                is_writable,
            });
        }
    };

    for ix in instructions {
        for acc in &ix.accounts {
            upsert(acc.pubkey, acc.is_signer, acc.is_writable);
        }
        upsert(ix.program_id, false, false);
    }

    // Keep fee_payer at index 0, then sort remaining accounts in Solana header order:
    // 1. Signer + Writable, 2. Signer + Readonly, 3. Non-signer + Writable, 4. Non-signer + Readonly
    let rest = &mut metas[1..];
    rest.sort_by_key(|m| {
        match (m.is_signer, m.is_writable) {
            (true, true) => 0u8,
            (true, false) => 1u8,
            (false, true) => 2u8,
            (false, false) => 3u8,
        }
    });

    let num_required_signatures = metas.iter().filter(|m| m.is_signer).count() as u8;
    let num_readonly_signed = metas
        .iter()
        .filter(|m| m.is_signer && !m.is_writable)
        .count() as u8;
    let num_readonly_unsigned = metas
        .iter()
        .filter(|m| !m.is_signer && !m.is_writable)
        .count() as u8;

    let index_of = |pk: &[u8; 32]| -> u8 {
        metas
            .iter()
            .position(|m| &m.pubkey == pk)
            .expect("account present in compiled table") as u8
    };

    let mut message = Vec::with_capacity(512);
    message.push(num_required_signatures);
    message.push(num_readonly_signed);
    message.push(num_readonly_unsigned);

    encode_compact_u16(metas.len(), &mut message);
    for m in &metas {
        message.extend_from_slice(&m.pubkey);
    }

    message.extend_from_slice(&recent_blockhash);

    encode_compact_u16(instructions.len(), &mut message);
    for ix in instructions {
        message.push(index_of(&ix.program_id));
        encode_compact_u16(ix.accounts.len(), &mut message);
        for acc in &ix.accounts {
            message.push(index_of(&acc.pubkey));
        }
        encode_compact_u16(ix.data.len(), &mut message);
        message.extend_from_slice(&ix.data);
    }

    let mut wire_tx = Vec::with_capacity(1 + 64 * (num_required_signatures as usize) + message.len());
    encode_compact_u16(num_required_signatures as usize, &mut wire_tx);
    for _ in 0..num_required_signatures {
        wire_tx.extend_from_slice(&[0u8; 64]);
    }
    wire_tx.extend_from_slice(&message);

    (wire_tx, message)
}

pub fn build_usdc_topup_wire_tx(
    payer_wallet: &str,
    usdc_mint: &str,
    treasury_wallet: Option<&str>,
    treasury_usdc_ata: &str,
    amount_micros: u64,
    recent_blockhash: &str,
) -> Result<PreparedUsdcTopupTx, SolanaError> {
    if amount_micros == 0 {
        return Err(SolanaError::InvalidInstruction(
            "top-up amount_micros must be greater than zero".to_string(),
        ));
    }

    let payer_pk = decode_pubkey_32(payer_wallet, "payer wallet")?;
    let mint_pk = decode_pubkey_32(usdc_mint, "USDC mint")?;
    let dest_ata_pk = decode_pubkey_32(treasury_usdc_ata, "treasury USDC token account")?;
    let blockhash_bytes = decode_pubkey_32(recent_blockhash, "recent blockhash")?;

    let token_prog_pk = decode_pubkey_32(SPL_TOKEN_PROGRAM_ID, "SPL Token program")?;
    let ata_prog_pk = decode_pubkey_32(ASSOCIATED_TOKEN_PROGRAM_ID, "ATA program")?;
    let sys_prog_pk = decode_pubkey_32(SYSTEM_PROGRAM_ID, "System program")?;

    let (payer_ata_str, _) =
        derive_associated_token_address(payer_wallet, usdc_mint, SPL_TOKEN_PROGRAM_ID)?;
    let payer_ata_pk = decode_pubkey_32(&payer_ata_str, "payer USDC ATA")?;

    let mut instructions = Vec::new();

    if let Some(tw_str) = treasury_wallet.map(str::trim).filter(|s| !s.is_empty()) {
        let tw_pk = decode_pubkey_32(tw_str, "treasury wallet")?;
        // SPL Associated Token Account Program: CreateIdempotent (discriminator = 1)
        instructions.push(InstructionSpec {
            program_id: ata_prog_pk,
            accounts: vec![
                AccountMetaSpec {
                    pubkey: payer_pk,
                    is_signer: true,
                    is_writable: true,
                },
                AccountMetaSpec {
                    pubkey: dest_ata_pk,
                    is_signer: false,
                    is_writable: true,
                },
                AccountMetaSpec {
                    pubkey: tw_pk,
                    is_signer: false,
                    is_writable: false,
                },
                AccountMetaSpec {
                    pubkey: mint_pk,
                    is_signer: false,
                    is_writable: false,
                },
                AccountMetaSpec {
                    pubkey: sys_prog_pk,
                    is_signer: false,
                    is_writable: false,
                },
                AccountMetaSpec {
                    pubkey: token_prog_pk,
                    is_signer: false,
                    is_writable: false,
                },
            ],
            data: vec![1u8],
        });
    }

    // SPL Token Program: TransferChecked (discriminator = 12, u64 LE amount, u8 decimals = 6)
    let mut transfer_data = Vec::with_capacity(10);
    transfer_data.push(12u8);
    transfer_data.extend_from_slice(&amount_micros.to_le_bytes());
    transfer_data.push(6u8);

    instructions.push(InstructionSpec {
        program_id: token_prog_pk,
        accounts: vec![
            AccountMetaSpec {
                pubkey: payer_ata_pk,
                is_signer: false,
                is_writable: true,
            },
            AccountMetaSpec {
                pubkey: mint_pk,
                is_signer: false,
                is_writable: false,
            },
            AccountMetaSpec {
                pubkey: dest_ata_pk,
                is_signer: false,
                is_writable: true,
            },
            AccountMetaSpec {
                pubkey: payer_pk,
                is_signer: true,
                is_writable: true,
            },
        ],
        data: transfer_data,
    });

    let (wire_tx, message) = compile_legacy_transaction(payer_pk, blockhash_bytes, &instructions);

    Ok(PreparedUsdcTopupTx {
        transaction_base64: BASE64_STD.encode(&wire_tx),
        message_base58: bs58::encode(&message).into_string(),
        payer_wallet: payer_wallet.trim().to_string(),
        payer_usdc_ata: payer_ata_str,
        treasury_wallet: treasury_wallet
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned),
        treasury_usdc_ata: treasury_usdc_ata.trim().to_string(),
        usdc_mint: usdc_mint.trim().to_string(),
        amount_micros,
        recent_blockhash: recent_blockhash.trim().to_string(),
    })
}
