use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use ed25519_dalek::VerifyingKey;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    rpc::{SPL_TOKEN_PROGRAM_ID, SYSTEM_PROGRAM_ID},
    SolanaError,
};

pub const ASSOCIATED_TOKEN_PROGRAM_ID: &str = "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL";
/// SPL Memo program (v2).
pub const MEMO_PROGRAM_ID: &str = "MemoSq4gqABAXKb96qnH8TysNcWxMyWCqXgDLGmfcHr";
const MAX_MEMO_BYTES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedMemoTx {
    pub transaction_base64: String,
    pub message_base58: String,
    pub payer_wallet: String,
    pub memo: String,
    pub recent_blockhash: String,
}

/// The text a receipt anchor writes on chain: a prefix and the receipt digest, nothing else.
pub fn anchor_memo_text(digest_hex: &str) -> String {
    format!("sunroute:r1:{digest_hex}")
}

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
    rest.sort_by_key(|m| match (m.is_signer, m.is_writable) {
        (true, true) => 0u8,
        (true, false) => 1u8,
        (false, true) => 2u8,
        (false, false) => 3u8,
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

    let mut wire_tx =
        Vec::with_capacity(1 + 64 * (num_required_signatures as usize) + message.len());
    encode_compact_u16(num_required_signatures as usize, &mut wire_tx);
    for _ in 0..num_required_signatures {
        wire_tx.extend_from_slice(&[0u8; 64]);
    }
    wire_tx.extend_from_slice(&message);

    (wire_tx, message)
}

/// Unsigned transaction with one Memo instruction. The payer is the fee payer and also signs
/// the memo instruction, so the anchor proves which wallet wrote it.
pub fn build_memo_wire_tx(
    payer_wallet: &str,
    memo: &str,
    recent_blockhash: &str,
) -> Result<PreparedMemoTx, SolanaError> {
    if memo.is_empty() || memo.len() > MAX_MEMO_BYTES {
        return Err(SolanaError::InvalidInstruction(format!(
            "memo must be 1 to {MAX_MEMO_BYTES} bytes"
        )));
    }
    let payer_pk = decode_pubkey_32(payer_wallet, "payer wallet")?;
    let blockhash_bytes = decode_pubkey_32(recent_blockhash, "recent blockhash")?;
    let memo_program_pk = decode_pubkey_32(MEMO_PROGRAM_ID, "Memo program")?;
    let instructions = vec![InstructionSpec {
        program_id: memo_program_pk,
        accounts: vec![AccountMetaSpec {
            pubkey: payer_pk,
            is_signer: true,
            is_writable: false,
        }],
        data: memo.as_bytes().to_vec(),
    }];
    let (wire_tx, message) = compile_legacy_transaction(payer_pk, blockhash_bytes, &instructions);
    Ok(PreparedMemoTx {
        transaction_base64: BASE64_STD.encode(&wire_tx),
        message_base58: bs58::encode(&message).into_string(),
        payer_wallet: payer_wallet.trim().to_string(),
        memo: memo.to_string(),
        recent_blockhash: recent_blockhash.trim().to_string(),
    })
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

/// Rent-exempt minimum for a 165-byte SPL token account, shown in previews.
pub const TOKEN_ACCOUNT_RENT_LAMPORTS: u64 = 2_039_280;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreparedWalletTx {
    pub transaction_base64: String,
    pub message_base58: String,
    pub payer_wallet: String,
    pub recent_blockhash: String,
}

fn account(pubkey: [u8; 32], is_signer: bool, is_writable: bool) -> AccountMetaSpec {
    AccountMetaSpec {
        pubkey,
        is_signer,
        is_writable,
    }
}

fn finish_wallet_tx(
    payer_wallet: &str,
    payer_pk: [u8; 32],
    blockhash: [u8; 32],
    recent_blockhash: &str,
    instructions: &[InstructionSpec],
) -> PreparedWalletTx {
    let (wire_tx, message) = compile_legacy_transaction(payer_pk, blockhash, instructions);
    PreparedWalletTx {
        transaction_base64: BASE64_STD.encode(&wire_tx),
        message_base58: bs58::encode(&message).into_string(),
        payer_wallet: payer_wallet.trim().to_string(),
        recent_blockhash: recent_blockhash.trim().to_string(),
    }
}

/// SPL Associated Token Account Program `CreateIdempotent` (discriminator 1).
fn create_idempotent_ata_ix(
    funder: [u8; 32],
    ata: [u8; 32],
    owner: [u8; 32],
    mint: [u8; 32],
) -> Result<InstructionSpec, SolanaError> {
    Ok(InstructionSpec {
        program_id: decode_pubkey_32(ASSOCIATED_TOKEN_PROGRAM_ID, "ATA program")?,
        accounts: vec![
            account(funder, true, true),
            account(ata, false, true),
            account(owner, false, false),
            account(mint, false, false),
            account(
                decode_pubkey_32(SYSTEM_PROGRAM_ID, "System program")?,
                false,
                false,
            ),
            account(
                decode_pubkey_32(SPL_TOKEN_PROGRAM_ID, "SPL Token program")?,
                false,
                false,
            ),
        ],
        data: vec![1u8],
    })
}

/// Unsigned System program transfer of `lamports` from `payer` to `to`.
pub fn build_sol_transfer_wire_tx(
    payer: &str,
    to: &str,
    lamports: u64,
    recent_blockhash: &str,
) -> Result<PreparedWalletTx, SolanaError> {
    if lamports == 0 {
        return Err(SolanaError::InvalidInstruction(
            "transfer lamports must be greater than zero".to_string(),
        ));
    }
    let payer_pk = decode_pubkey_32(payer, "payer wallet")?;
    let to_pk = decode_pubkey_32(to, "recipient wallet")?;
    let blockhash = decode_pubkey_32(recent_blockhash, "recent blockhash")?;
    let sys_pk = decode_pubkey_32(SYSTEM_PROGRAM_ID, "System program")?;

    // System program Transfer: instruction index 2 (u32 LE), then lamports (u64 LE).
    let mut data = Vec::with_capacity(12);
    data.extend_from_slice(&2u32.to_le_bytes());
    data.extend_from_slice(&lamports.to_le_bytes());
    let instructions = vec![InstructionSpec {
        program_id: sys_pk,
        accounts: vec![account(payer_pk, true, true), account(to_pk, false, true)],
        data,
    }];
    Ok(finish_wallet_tx(
        payer,
        payer_pk,
        blockhash,
        recent_blockhash,
        &instructions,
    ))
}

/// Unsigned devnet USDC transfer: idempotently creates the recipient's token account (paid by
/// the payer), then `TransferChecked` with 6 decimals from the payer's token account.
pub fn build_usdc_transfer_wire_tx(
    payer: &str,
    recipient_wallet: &str,
    mint: &str,
    micros: u64,
    recent_blockhash: &str,
) -> Result<PreparedWalletTx, SolanaError> {
    if micros == 0 {
        return Err(SolanaError::InvalidInstruction(
            "transfer amount must be greater than zero".to_string(),
        ));
    }
    let payer_pk = decode_pubkey_32(payer, "payer wallet")?;
    let recipient_pk = decode_pubkey_32(recipient_wallet, "recipient wallet")?;
    let mint_pk = decode_pubkey_32(mint, "token mint")?;
    let blockhash = decode_pubkey_32(recent_blockhash, "recent blockhash")?;
    let token_prog_pk = decode_pubkey_32(SPL_TOKEN_PROGRAM_ID, "SPL Token program")?;

    let (payer_ata, _) = derive_associated_token_address(payer, mint, SPL_TOKEN_PROGRAM_ID)?;
    let (recipient_ata, _) =
        derive_associated_token_address(recipient_wallet, mint, SPL_TOKEN_PROGRAM_ID)?;
    let payer_ata_pk = decode_pubkey_32(&payer_ata, "payer token account")?;
    let recipient_ata_pk = decode_pubkey_32(&recipient_ata, "recipient token account")?;

    // SPL Token TransferChecked: discriminator 12, u64 LE amount, u8 decimals (6).
    let mut data = Vec::with_capacity(10);
    data.push(12u8);
    data.extend_from_slice(&micros.to_le_bytes());
    data.push(6u8);

    let instructions = vec![
        create_idempotent_ata_ix(payer_pk, recipient_ata_pk, recipient_pk, mint_pk)?,
        InstructionSpec {
            program_id: token_prog_pk,
            accounts: vec![
                account(payer_ata_pk, false, true),
                account(mint_pk, false, false),
                account(recipient_ata_pk, false, true),
                account(payer_pk, true, true),
            ],
            data,
        },
    ];
    Ok(finish_wallet_tx(
        payer,
        payer_pk,
        blockhash,
        recent_blockhash,
        &instructions,
    ))
}

/// Unsigned idempotent creation of the owner's own associated token account; the owner pays.
pub fn build_create_token_account_wire_tx(
    owner: &str,
    mint: &str,
    recent_blockhash: &str,
) -> Result<PreparedWalletTx, SolanaError> {
    let owner_pk = decode_pubkey_32(owner, "owner wallet")?;
    let mint_pk = decode_pubkey_32(mint, "token mint")?;
    let blockhash = decode_pubkey_32(recent_blockhash, "recent blockhash")?;
    let (ata, _) = derive_associated_token_address(owner, mint, SPL_TOKEN_PROGRAM_ID)?;
    let ata_pk = decode_pubkey_32(&ata, "token account")?;
    let instructions = vec![create_idempotent_ata_ix(
        owner_pk, ata_pk, owner_pk, mint_pk,
    )?];
    Ok(finish_wallet_tx(
        owner,
        owner_pk,
        blockhash,
        recent_blockhash,
        &instructions,
    ))
}

#[cfg(test)]
mod memo_tests {
    use super::*;

    const PAYER: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
    const BLOCKHASH: &str = "11111111111111111111111111111111";

    #[test]
    fn memo_text_is_prefixed_with_sunroute_r1() {
        assert_eq!(anchor_memo_text("ab12"), "sunroute:r1:ab12");
    }

    #[test]
    fn memo_tx_has_one_signature_the_memo_program_and_the_exact_memo_bytes() {
        let memo = anchor_memo_text(&"cd".repeat(32));
        let prepared = build_memo_wire_tx(PAYER, &memo, BLOCKHASH).unwrap();
        let wire = BASE64_STD.decode(&prepared.transaction_base64).unwrap();
        // One signature slot: compact length 1 then 64 zero bytes.
        assert_eq!(wire[0], 1);
        assert!(wire[1..65].iter().all(|b| *b == 0));
        let message = &wire[65..];
        assert_eq!(
            &message[..3],
            &[1, 0, 1],
            "one signer, none readonly-signed, memo program readonly"
        );
        assert_eq!(message[3], 2, "payer and memo program only");
        let payer = decode_pubkey_32(PAYER, "payer").unwrap();
        let program = decode_pubkey_32(MEMO_PROGRAM_ID, "memo").unwrap();
        assert_eq!(
            &message[4..36],
            &payer,
            "payer is the fee payer and first account"
        );
        assert_eq!(&message[36..68], &program);
        let tail = &message[100..];
        assert_eq!(tail[0], 1, "one instruction");
        assert_eq!(tail[1], 1, "program index points at the memo program");
        assert_eq!(&tail[2..4], &[1, 0], "one account: the payer as signer");
        assert_eq!(tail[4] as usize, memo.len());
        assert_eq!(&tail[5..], memo.as_bytes());
        assert_eq!(prepared.memo, memo);
        assert_eq!(prepared.payer_wallet, PAYER);
    }

    #[test]
    fn memo_over_200_bytes_is_rejected() {
        assert!(build_memo_wire_tx(PAYER, &"x".repeat(201), BLOCKHASH).is_err());
        assert!(build_memo_wire_tx(PAYER, &"x".repeat(200), BLOCKHASH).is_ok());
        assert!(build_memo_wire_tx(PAYER, "", BLOCKHASH).is_err());
    }
}
