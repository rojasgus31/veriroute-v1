use app_solana::{
    build_create_token_account_wire_tx, build_sol_transfer_wire_tx, build_usdc_transfer_wire_tx,
    decode_pubkey_32, derive_associated_token_address, ASSOCIATED_TOKEN_PROGRAM_ID,
    SPL_TOKEN_PROGRAM_ID, SYSTEM_PROGRAM_ID, TOKEN_ACCOUNT_RENT_LAMPORTS,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine};

const PAYER: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
const TO: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
const MINT: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
const BLOCKHASH: &str = "11111111111111111111111111111111";

struct Ix {
    program: [u8; 32],
    accounts: Vec<[u8; 32]>,
    data: Vec<u8>,
}

struct Decoded {
    header: [u8; 3],
    keys: Vec<[u8; 32]>,
    blockhash: [u8; 32],
    ixs: Vec<Ix>,
}

fn pk(s: &str) -> [u8; 32] {
    decode_pubkey_32(s, "test").unwrap()
}

/// Decodes a wire transaction. All compact-u16 values in these tests are below 128.
fn decode(b64: &str) -> Decoded {
    let wire = B64.decode(b64).unwrap();
    assert_eq!(wire[0], 1, "one signature slot");
    assert!(wire[1..65].iter().all(|b| *b == 0), "placeholder is zeros");
    let m = &wire[65..];
    let header = [m[0], m[1], m[2]];
    let n = m[3] as usize;
    let mut pos = 4;
    let mut keys = Vec::new();
    for _ in 0..n {
        keys.push(<[u8; 32]>::try_from(&m[pos..pos + 32]).unwrap());
        pos += 32;
    }
    let blockhash = <[u8; 32]>::try_from(&m[pos..pos + 32]).unwrap();
    pos += 32;
    let count = m[pos] as usize;
    pos += 1;
    let mut ixs = Vec::new();
    for _ in 0..count {
        let program = keys[m[pos] as usize];
        pos += 1;
        let na = m[pos] as usize;
        pos += 1;
        let accounts = m[pos..pos + na].iter().map(|i| keys[*i as usize]).collect();
        pos += na;
        let nd = m[pos] as usize;
        pos += 1;
        let data = m[pos..pos + nd].to_vec();
        pos += nd;
        ixs.push(Ix {
            program,
            accounts,
            data,
        });
    }
    assert_eq!(pos, m.len(), "no trailing bytes");
    Decoded {
        header,
        keys,
        blockhash,
        ixs,
    }
}

#[test]
fn sol_transfer_encodes_system_transfer() {
    let lamports = 123_456_789u64;
    let p = build_sol_transfer_wire_tx(PAYER, TO, lamports, BLOCKHASH).unwrap();
    assert_eq!(p.payer_wallet, PAYER);
    assert_eq!(p.recent_blockhash, BLOCKHASH);
    let d = decode(&p.transaction_base64);
    assert_eq!(d.header, [1, 0, 1], "one signer, system program readonly");
    assert_eq!(d.keys[0], pk(PAYER), "payer is account 0");
    assert_eq!(d.keys[1], pk(TO), "recipient is writable, non-signer");
    assert_eq!(d.keys[2], pk(SYSTEM_PROGRAM_ID));
    assert_eq!(d.blockhash, pk(BLOCKHASH));
    assert_eq!(d.ixs.len(), 1);
    let ix = &d.ixs[0];
    assert_eq!(ix.program, pk(SYSTEM_PROGRAM_ID));
    assert_eq!(ix.accounts, vec![pk(PAYER), pk(TO)]);
    let mut expected = 2u32.to_le_bytes().to_vec();
    expected.extend_from_slice(&lamports.to_le_bytes());
    assert_eq!(ix.data, expected);
    assert_eq!(
        bs58::decode(&p.message_base58).into_vec().unwrap(),
        B64.decode(&p.transaction_base64).unwrap()[65..].to_vec()
    );
}

#[test]
fn usdc_transfer_creates_recipient_ata_then_transfers_checked() {
    let micros = 2_500_000u64;
    let p = build_usdc_transfer_wire_tx(PAYER, TO, MINT, micros, BLOCKHASH).unwrap();
    let d = decode(&p.transaction_base64);
    let (payer_ata, _) =
        derive_associated_token_address(PAYER, MINT, SPL_TOKEN_PROGRAM_ID).unwrap();
    let (to_ata, _) = derive_associated_token_address(TO, MINT, SPL_TOKEN_PROGRAM_ID).unwrap();
    assert_eq!(d.keys[0], pk(PAYER));
    assert_eq!(d.header[0], 1, "only the payer signs");
    assert_eq!(d.ixs.len(), 2);

    let create = &d.ixs[0];
    assert_eq!(create.program, pk(ASSOCIATED_TOKEN_PROGRAM_ID));
    assert_eq!(
        create.accounts,
        vec![
            pk(PAYER),
            pk(&to_ata),
            pk(TO),
            pk(MINT),
            pk(SYSTEM_PROGRAM_ID),
            pk(SPL_TOKEN_PROGRAM_ID)
        ]
    );
    assert_eq!(create.data, vec![1u8]);

    let xfer = &d.ixs[1];
    assert_eq!(xfer.program, pk(SPL_TOKEN_PROGRAM_ID));
    assert_eq!(
        xfer.accounts,
        vec![pk(&payer_ata), pk(MINT), pk(&to_ata), pk(PAYER)]
    );
    let mut expected = vec![12u8];
    expected.extend_from_slice(&micros.to_le_bytes());
    expected.push(6);
    assert_eq!(xfer.data, expected);
}

#[test]
fn create_token_account_is_single_idempotent_instruction() {
    let p = build_create_token_account_wire_tx(PAYER, MINT, BLOCKHASH).unwrap();
    assert_eq!(p.payer_wallet, PAYER);
    let d = decode(&p.transaction_base64);
    let (ata, _) = derive_associated_token_address(PAYER, MINT, SPL_TOKEN_PROGRAM_ID).unwrap();
    assert_eq!(d.keys[0], pk(PAYER));
    assert_eq!(d.ixs.len(), 1);
    let ix = &d.ixs[0];
    assert_eq!(ix.program, pk(ASSOCIATED_TOKEN_PROGRAM_ID));
    assert_eq!(
        ix.accounts,
        vec![
            pk(PAYER),
            pk(&ata),
            pk(PAYER),
            pk(MINT),
            pk(SYSTEM_PROGRAM_ID),
            pk(SPL_TOKEN_PROGRAM_ID)
        ]
    );
    assert_eq!(ix.data, vec![1u8]);
    assert_eq!(TOKEN_ACCOUNT_RENT_LAMPORTS, 2_039_280);
}

#[test]
fn zero_amounts_and_bad_addresses_error() {
    assert!(build_sol_transfer_wire_tx(PAYER, TO, 0, BLOCKHASH).is_err());
    assert!(build_sol_transfer_wire_tx("nope", TO, 1, BLOCKHASH).is_err());
    assert!(build_sol_transfer_wire_tx(PAYER, "nope", 1, BLOCKHASH).is_err());
    assert!(build_sol_transfer_wire_tx(PAYER, TO, 1, "bad").is_err());
    assert!(build_usdc_transfer_wire_tx(PAYER, TO, MINT, 0, BLOCKHASH).is_err());
    assert!(build_usdc_transfer_wire_tx(PAYER, "nope", MINT, 1, BLOCKHASH).is_err());
    assert!(build_usdc_transfer_wire_tx(PAYER, TO, "nope", 1, BLOCKHASH).is_err());
    assert!(build_create_token_account_wire_tx("nope", MINT, BLOCKHASH).is_err());
    assert!(build_create_token_account_wire_tx(PAYER, "nope", BLOCKHASH).is_err());
}
