use std::collections::HashMap;

use app_config::get_brand_config_from_map;
use app_db::{ApiKeyRow, Database};
use app_solana::{
    activate_credit_burn, build_x402_challenge, parse_json_parsed_burn_tx,
    parse_json_parsed_usdc_transfer_tx, settle_x402_payment, verify_and_claim_channel_voucher,
    AuthoritySigner, ChannelAccountState, LocalKeypairSigner, MockSolanaVerifier,
    SignedChannelVoucher, SolanaError, SolanaSettlementConfig, VerifiedBurnEvent,
    VerifiedTransferEvent, SPL_TOKEN_2022_PROGRAM_ID, SPL_TOKEN_PROGRAM_ID,
};
use ed25519_dalek::{Signer, SigningKey};

#[test]
fn parses_spl_token_2022_burn_checked_and_rejects_wrong_program_or_failed_tx() {
    let credit_mint = "CrEd1tM1nt111111111111111111111111111111111";
    let user_wallet = "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU";

    // Valid Token-2022 burnChecked RPC payload (burning 2.5 CREDIT = 2,500,000 micro-USD)
    let valid_rpc_json = serde_json::json!({
        "meta": { "err": null },
        "transaction": {
            "message": {
                "instructions": [
                    {
                        "program": "spl-token-2022",
                        "programId": SPL_TOKEN_2022_PROGRAM_ID,
                        "parsed": {
                            "type": "burnChecked",
                            "info": {
                                "account": "UserTokenAcct111111111111111111111111111111",
                                "authority": user_wallet,
                                "mint": credit_mint,
                                "tokenAmount": {
                                    "amount": "2500000",
                                    "decimals": 6,
                                    "uiAmount": 2.5
                                }
                            }
                        }
                    }
                ]
            }
        }
    });

    let parsed = parse_json_parsed_burn_tx(&valid_rpc_json, credit_mint).unwrap();
    assert_eq!(parsed.authority_wallet, user_wallet);
    assert_eq!(parsed.burned_micros, 2_500_000);

    // Reject if transaction failed onchain (meta.err != null)
    let failed_rpc_json = serde_json::json!({
        "meta": { "err": { "InstructionError": [0, "Custom"] } },
        "transaction": valid_rpc_json["transaction"].clone()
    });
    assert!(matches!(
        parse_json_parsed_burn_tx(&failed_rpc_json, credit_mint),
        Err(SolanaError::TransactionFailed(_))
    ));

    // Reject if legacy SPL Token program was used instead of SPL Token-2022
    let wrong_prog_json = serde_json::json!({
        "meta": { "err": null },
        "transaction": {
            "message": {
                "instructions": [
                    {
                        "program": "spl-token",
                        "programId": SPL_TOKEN_PROGRAM_ID,
                        "parsed": {
                            "type": "burnChecked",
                            "info": {
                                "authority": user_wallet,
                                "mint": credit_mint,
                                "tokenAmount": { "amount": "2500000", "decimals": 6 }
                            }
                        }
                    }
                ]
            }
        }
    });
    assert!(matches!(
        parse_json_parsed_burn_tx(&wrong_prog_json, credit_mint),
        Err(SolanaError::InvalidInstruction(_))
    ));
}

#[tokio::test]
async fn activates_credit_burn_once_blocks_replay_and_enforces_wallet_ownership() {
    let db = Database::open_in_memory().unwrap();
    let owner_wallet = "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU";
    let attacker_wallet = "9xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsZ";

    db.insert_api_key(&ApiKeyRow {
        id: "key_owner".to_string(),
        key_hash: "hash_owner_1".to_string(),
        owner_wallet: owner_wallet.to_string(),
        balance_micros: 100_000, // $0.10 existing
        created_at: 1_764_800_000,
    })
    .unwrap();

    db.insert_api_key(&ApiKeyRow {
        id: "key_attacker".to_string(),
        key_hash: "hash_attacker_1".to_string(),
        owner_wallet: attacker_wallet.to_string(),
        balance_micros: 0,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let cfg = SolanaSettlementConfig::default_for_brand(&brand);

    let mock_rpc = MockSolanaVerifier::new();
    let tx_sig = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW";
    mock_rpc.register_burn(
        tx_sig,
        VerifiedBurnEvent {
            mint: cfg.credit_mint.clone(),
            authority_wallet: owner_wallet.to_string(),
            burned_micros: 5_000_000, // 5.00 CREDIT = $5.00 compute
        },
    );

    // 1) Attacker cannot claim owner's burn signature onto attacker's API key
    let hijack_attempt =
        activate_credit_burn(&db, &mock_rpc, &cfg, tx_sig, "key_attacker", 1_764_800_010).await;
    assert!(matches!(hijack_attempt, Err(SolanaError::WalletMismatch { .. })));
    assert_eq!(db.get_api_key_balance_micros("key_attacker").unwrap(), 0);

    // 2) Legitimate owner activates 5.00 CREDIT -> balance jumps from $0.10 to $5.10 (5,100,000 micros)
    let receipt =
        activate_credit_burn(&db, &mock_rpc, &cfg, tx_sig, "key_owner", 1_764_800_015)
            .await
            .unwrap();
    assert_eq!(receipt.credited_micros, 5_000_000);
    assert_eq!(receipt.new_balance_micros, 5_100_000);
    assert_eq!(db.get_api_key_balance_micros("key_owner").unwrap(), 5_100_000);

    // 3) Replaying the exact same Solana signature is atomically rejected with ReplaySignature
    let replay_attempt =
        activate_credit_burn(&db, &mock_rpc, &cfg, tx_sig, "key_owner", 1_764_800_020).await;
    assert!(matches!(replay_attempt, Err(SolanaError::ReplaySignature(_))));
    assert_eq!(db.get_api_key_balance_micros("key_owner").unwrap(), 5_100_000);
}

#[tokio::test]
async fn settles_x402_usdc_transfer_and_verifies_monotonic_payment_channel_vouchers() {
    let db = Database::open_in_memory().unwrap();
    let payer_signing_key = SigningKey::from_bytes(&[7u8; 32]);
    let payer_wallet = bs58::encode(payer_signing_key.verifying_key().as_bytes()).into_string();

    db.insert_api_key(&ApiKeyRow {
        id: "key_agent_x402".to_string(),
        key_hash: "hash_agent_x402".to_string(),
        owner_wallet: payer_wallet.clone(),
        balance_micros: 0,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let cfg = SolanaSettlementConfig::default_for_brand(&brand);

    // Verify x402 challenge advertises Devnet USDC, Token-2022 CREDIT mint, and payment channel support
    let challenge = build_x402_challenge(&brand, &cfg, 250_000, "/v1/chat/completions");
    assert_eq!(challenge.required_micros, 250_000);
    assert_eq!(challenge.network, "solana:devnet");
    assert!(challenge.schemes.contains(&"solana-pay-channel-voucher".to_string()));

    // A) Parse and settle an onchain x402 USDC transferChecked instruction
    let usdc_rpc_json = serde_json::json!({
        "meta": { "err": null },
        "transaction": {
            "message": {
                "instructions": [
                    {
                        "program": "spl-token",
                        "programId": SPL_TOKEN_PROGRAM_ID,
                        "parsed": {
                            "type": "transferChecked",
                            "info": {
                                "authority": payer_wallet,
                                "destination": cfg.treasury_usdc_account,
                                "mint": cfg.usdc_mint,
                                "tokenAmount": { "amount": "250000", "decimals": 6 }
                            }
                        }
                    }
                ]
            }
        }
    });
    let transfer_ev: VerifiedTransferEvent = parse_json_parsed_usdc_transfer_tx(
        &usdc_rpc_json,
        &cfg.usdc_mint,
        &cfg.treasury_usdc_account,
    )
    .unwrap();
    assert_eq!(transfer_ev.amount_micros, 250_000);

    let mock_rpc = MockSolanaVerifier::new();
    let x402_sig = bs58::encode([0x42u8; 64]).into_string();
    mock_rpc.register_usdc_transfer(&x402_sig, transfer_ev);

    let settled_x402 = settle_x402_payment(
        &db,
        &mock_rpc,
        &cfg,
        &x402_sig,
        "key_agent_x402",
        250_000,
        1_764_800_100,
    )
    .await
    .unwrap();
    assert_eq!(settled_x402.credited_micros, 250_000);
    assert_eq!(
        db.get_api_key_balance_micros("key_agent_x402").unwrap(),
        250_000
    );

    // B) Verify Solana Payment Channel offchain cumulative Ed25519 voucher ("bar tab" delta settlement)
    let mut channel_state = ChannelAccountState {
        channel_id: "chan_devnet_01".to_string(),
        payer_wallet: payer_wallet.clone(),
        escrow_cap_micros: 1_000_000, // $1.00 channel cap
        claimed_micros: 0,
        last_nonce: 0,
        expiry_ts: 1_800_000_000,
    };

    let msg_1 = SignedChannelVoucher::canonical_message(
        brand.solana_cluster,
        "chan_devnet_01",
        150_000,
        1,
    );
    let sig_1 = payer_signing_key.sign(&msg_1);
    let voucher_1 = SignedChannelVoucher {
        channel_id: "chan_devnet_01".to_string(),
        payer_wallet: payer_wallet.clone(),
        cumulative_micros: 150_000,
        nonce: 1,
        signature_base58: bs58::encode(sig_1.to_bytes()).into_string(),
    };

    let delta_1 = verify_and_claim_channel_voucher(
        &db,
        brand.solana_cluster,
        &mut channel_state,
        &voucher_1,
        "key_agent_x402",
        1_764_800_110,
    )
    .unwrap();
    assert_eq!(delta_1, 150_000);
    assert_eq!(channel_state.claimed_micros, 150_000);
    assert_eq!(
        db.get_api_key_balance_micros("key_agent_x402").unwrap(),
        400_000
    );

    // Voucher #2 for cumulative 350,000 micros credits ONLY the +200,000 delta!
    let msg_2 = SignedChannelVoucher::canonical_message(
        brand.solana_cluster,
        "chan_devnet_01",
        350_000,
        2,
    );
    let sig_2 = payer_signing_key.sign(&msg_2);
    let voucher_2 = SignedChannelVoucher {
        channel_id: "chan_devnet_01".to_string(),
        payer_wallet: payer_wallet.clone(),
        cumulative_micros: 350_000,
        nonce: 2,
        signature_base58: bs58::encode(sig_2.to_bytes()).into_string(),
    };

    let delta_2 = verify_and_claim_channel_voucher(
        &db,
        brand.solana_cluster,
        &mut channel_state,
        &voucher_2,
        "key_agent_x402",
        1_764_800_120,
    )
    .unwrap();
    assert_eq!(delta_2, 200_000);
    assert_eq!(
        db.get_api_key_balance_micros("key_agent_x402").unwrap(),
        600_000
    );

    // Replaying voucher #1 (stale nonce / lower cumulative) is rejected
    let stale = verify_and_claim_channel_voucher(
        &db,
        brand.solana_cluster,
        &mut channel_state,
        &voucher_1,
        "key_agent_x402",
        1_764_800_130,
    );
    assert!(matches!(stale, Err(SolanaError::StaleChannelVoucher { .. })));

    // Key isolation check: AuthoritySigner signs attestation digest deterministically without exposing raw secret bytes
    let auth_signer = LocalKeypairSigner::from_seed([42u8; 32]);
    let auth_sig = auth_signer.sign_message(b"attestation-payload").unwrap();
    assert_eq!(auth_sig.len(), 64);
    assert!(!auth_signer.pubkey_base58().is_empty());
}

#[test]
fn derives_exact_ata_pdas_and_compiles_valid_devnet_usdc_topup_wire_tx() {
    use app_solana::{
        build_usdc_topup_wire_tx, derive_associated_token_address, DEFAULT_DEVNET_TREASURY_USDC_ATA,
        DEFAULT_DEVNET_TREASURY_WALLET, DEVNET_USDC_MINT, SYSTEM_PROGRAM_ID,
    };

    // 1) Bump = 255 reference vector verified against @solana/addresses
    let (ata_1, bump_1) = derive_associated_token_address(
        "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU",
        DEVNET_USDC_MINT,
        SPL_TOKEN_PROGRAM_ID,
    )
    .unwrap();
    assert_eq!(ata_1, "EVADx2QYJwSufAQ5Ps5RHRrxKbA5AbTYd28kUwcPcRnm");
    assert_eq!(bump_1, 255);

    // 2) Non-255 off-curve bumps (bump = 253 and bump = 251) verified against @solana/addresses
    let (treasury_ata, treasury_bump) = derive_associated_token_address(
        DEFAULT_DEVNET_TREASURY_WALLET,
        DEVNET_USDC_MINT,
        SPL_TOKEN_PROGRAM_ID,
    )
    .unwrap();
    assert_eq!(treasury_ata, DEFAULT_DEVNET_TREASURY_USDC_ATA);
    assert_eq!(treasury_bump, 253);

    let (ata_251, bump_251) = derive_associated_token_address(
        "25hjHpTATmkdET17ynDhf1MCuYNDn1z7wXfVw5iaxLAK",
        DEVNET_USDC_MINT,
        SPL_TOKEN_PROGRAM_ID,
    )
    .unwrap();
    assert_eq!(ata_251, "GRR5gpMREPi8onPgmyZPnnX1Qya8yxXTrsZuHfdgjAW");
    assert_eq!(bump_251, 251);

    // 3) Wire transaction compiles cleanly with 1 signature slot + CreateIdempotent + TransferChecked
    let prepared = build_usdc_topup_wire_tx(
        "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU",
        DEVNET_USDC_MINT,
        Some(DEFAULT_DEVNET_TREASURY_WALLET),
        DEFAULT_DEVNET_TREASURY_USDC_ATA,
        1_000_000,
        SYSTEM_PROGRAM_ID,
    )
    .unwrap();
    assert_eq!(prepared.payer_usdc_ata, "EVADx2QYJwSufAQ5Ps5RHRrxKbA5AbTYd28kUwcPcRnm");
    assert_eq!(prepared.amount_micros, 1_000_000);
    assert!(!prepared.transaction_base64.is_empty());
    assert!(!prepared.message_base58.is_empty());
}
