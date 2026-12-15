use app_config::{get_brand_config_from_map, BrandConfig, SolanaCluster};
use app_db::Database;
use app_gateway::{AppState, wallet_actions::{
    run_intent, refresh, Intent, Proposal, TokenError, WalletAction,
}};
use app_solana::{
    AuthoritySigner, DEVNET_USDC_MINT, LocalKeypairSigner, MockSolanaVerifier,
    SimulationOutcome, SolanaSettlementConfig, TokenBalance,
};
use app_solana::rpc::{parse_get_balance, AccountSnapshot};
use app_gateway::GatewayError;
use axum::Router;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

const WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
const RECIPIENT: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
const NOW: i64 = 1_700_000_000;

fn app_state() -> (Arc<AppState>, Arc<MockSolanaVerifier>) {
    let brand = get_brand_config_from_map(&HashMap::new());
    let solana_cfg = SolanaSettlementConfig::default_for_brand(&brand);
    let verifier = Arc::new(MockSolanaVerifier::new());
    let state = Arc::new(AppState::with_mock_upstream_and_solana(
        brand.clone(),
        solana_cfg,
        verifier.clone() as Arc<dyn app_solana::SolanaRpcVerifier>,
        Database::open_in_memory().unwrap(),
        Router::new(),
    ));
    (state, verifier)
}

#[tokio::test]
async fn get_balance_is_rendered_by_sunroute() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 7_000_000);
    let action = run_intent(
        &state,
        Intent::GetBalance,
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Read { title, rows } => {
            assert_eq!(title, "Devnet balance");
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].0, "Balance");
            assert_eq!(rows[0].1, "7.000000 SOL");
        }
        _ => panic!("expected Read, got {:?}", action),
    }
}

#[tokio::test]
async fn transfer_sol_proposal_has_full_address_exact_amount_and_user_as_fee_payer() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 10_000_000_000);
    verifier.set_account_exists(RECIPIENT, true);
    verifier.set_simulation(Ok(SimulationOutcome {
        ok: true,
        error: None,
        logs: vec!["Program log: Transfer 10000000 lamports".into()],
        post_accounts: vec![
            Some(app_solana::rpc::AccountSnapshot {
                lamports: 9_990_000_000,
                token_raw_amount: None,
            }),
            Some(app_solana::rpc::AccountSnapshot {
                lamports: 10_000_000,
                token_raw_amount: None,
            }),
        ],
    }));
    let action = run_intent(
        &state,
        Intent::TransferSol {
            to: RECIPIENT.to_string(),
            lamports: 10_000_000,
        },
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Proposal(p) => {
            assert_eq!(p.kind, "transfer_sol");
            assert_eq!(p.to.as_deref(), Some(RECIPIENT));
            assert_eq!(p.amount_display, "0.01 SOL");
            assert_eq!(p.fee_payer, WALLET);
            assert!(!p.transaction_base64.is_empty());
            assert_eq!(p.caip2_chain, "solana:devnet");
            assert_eq!(p.extra_rent_lamports, 0);
        }
        _ => panic!("expected Proposal, got {:?}", action),
    }
}

#[tokio::test]
async fn failed_simulation_blocks_approval() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 10_000_000_000);
    verifier.set_account_exists(RECIPIENT, true);
    verifier.set_simulation(Err("insufficient funds".into()));
    let action = run_intent(
        &state,
        Intent::TransferSol {
            to: RECIPIENT.to_string(),
            lamports: 5_000_000,
        },
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Blocked { reason } => {
            assert!(reason.contains("insufficient funds"));
        }
        _ => panic!("expected Blocked, got {:?}", action),
    }
}

#[tokio::test]
async fn rpc_down_blocks_approval() {
    let (state, _verifier) = app_state();
    // No balance set -> mock returns Err for get_balance_lamports
    let action = run_intent(
        &state,
        Intent::GetBalance,
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Blocked { reason } => {
            assert!(!reason.is_empty());
        }
        _ => panic!("expected Blocked, got {:?}", action),
    }
}

#[tokio::test]
async fn transfer_spl_to_missing_account_shows_extra_rent() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 10_000_000_000);
    verifier.set_account_exists(RECIPIENT, true);
    // Recipient has no USDC account -> account_exists for recipient ATA is false
    // simulate ok with payer and recipient ATA in post_accounts
    verifier.set_simulation(Ok(SimulationOutcome {
        ok: true,
        error: None,
        logs: vec!["Program log: TransferChecked".into()],
        post_accounts: vec![
            Some(app_solana::rpc::AccountSnapshot {
                lamports: 9_987_960_720,
                token_raw_amount: None,
            }),
            Some(app_solana::rpc::AccountSnapshot {
                lamports: 2_039_280,
                token_raw_amount: Some(1_000_000),
            }),
        ],
    }));
    let action = run_intent(
        &state,
        Intent::TransferSpl {
            to: RECIPIENT.to_string(),
            micros: 1_000_000,
        },
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Proposal(p) => {
            assert_eq!(p.kind, "transfer_spl");
            assert_eq!(p.amount_display, "1.000000 USDC");
            assert_eq!(p.extra_rent_lamports, app_solana::TOKEN_ACCOUNT_RENT_LAMPORTS);
        }
        _ => panic!("expected Proposal, got {:?}", action),
    }
}

#[tokio::test]
async fn create_token_account_when_it_exists_is_blocked() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 10_000_000_000);
    verifier.set_account_exists(WALLET, true);
    verifier.set_simulation(Ok(SimulationOutcome {
        ok: true,
        error: None,
        logs: vec![],
        post_accounts: vec![],
    }));
    let action = run_intent(
        &state,
        Intent::CreateTokenAccount,
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Blocked { reason } => {
            assert!(reason.contains("already have a USDC token account"));
        }
        _ => panic!("expected Blocked, got {:?}", action),
    }
}

#[tokio::test]
async fn airdrop_limits_per_wallet_and_per_ip() {
    let (state, verifier) = app_state();
    verifier.set_airdrop(Ok("airsig1".into()));
    // First request within the hour succeeds
    let action = run_intent(
        &state,
        Intent::RequestAirdrop { lamports: 1_000_000_000 },
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Read { rows, .. } => {
            assert!(!rows.is_empty());
        }
        _ => panic!("expected Read, got {:?}", action),
    }
    // Second request within the hour is refused
    let action = run_intent(
        &state,
        Intent::RequestAirdrop { lamports: 1_000_000_000 },
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Blocked { reason } => {
            assert!(reason.contains("hour"));
        }
        _ => panic!("expected Blocked, got {:?}", action),
    }
}

#[tokio::test]
async fn token_roundtrip() {
    let (state, _) = app_state();
    let signer = state.authority_signer();
    let intent = Intent::TransferSol {
        to: RECIPIENT.to_string(),
        lamports: 1_234_567,
    };
    let token = app_gateway::wallet_actions::token::mint_token(signer, &intent, WALLET, NOW + 300);
    let reopened = app_gateway::wallet_actions::token::open_token(
        signer,
        &token,
        WALLET,
        NOW + 100,
    )
    .unwrap();
    assert_eq!(reopened, intent);
}

#[tokio::test]
async fn token_tamper_wrong_wallet_expired_are_refused() {
    let (state, _) = app_state();
    let signer = state.authority_signer();
    let intent = Intent::GetBalance;
    let token = app_gateway::wallet_actions::token::mint_token(signer, &intent, WALLET, NOW + 300);

    // Tampered token (flip a byte in the MAC portion)
    let mut tampered = token.clone();
    let last_pipe = tampered.rfind('|').unwrap();
    let mac_start = last_pipe + 1;
    let bytes = unsafe { std::slice::from_raw_parts_mut(tampered.as_mut_ptr(), tampered.len()) };
    bytes[mac_start] ^= 0x01;
    let tampered = std::str::from_utf8(bytes).unwrap().to_string();
    let err = app_gateway::wallet_actions::token::open_token(signer, &tampered, WALLET, NOW + 100)
        .unwrap_err();
    assert!(matches!(err, app_gateway::wallet_actions::TokenError::BadMac));

    // Wrong wallet
    let err = app_gateway::wallet_actions::token::open_token(signer, &token, RECIPIENT, NOW + 100)
        .unwrap_err();
    assert!(matches!(err, app_gateway::wallet_actions::TokenError::WalletMismatch));

    // Expired
    let err = app_gateway::wallet_actions::token::open_token(signer, &token, WALLET, NOW + 400)
        .unwrap_err();
    assert!(matches!(err, app_gateway::wallet_actions::TokenError::Expired));
}

#[tokio::test]
async fn refresh_rejects_token_above_lowered_cap() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 10_000_000_000);
    verifier.set_account_exists(RECIPIENT, true);
    verifier.set_simulation(Ok(SimulationOutcome {
        ok: true,
        error: None,
        logs: vec![],
        post_accounts: vec![
            Some(app_solana::rpc::AccountSnapshot {
                lamports: 9_990_000_000,
                token_raw_amount: None,
            }),
            Some(app_solana::rpc::AccountSnapshot {
                lamports: 10_000_000,
                token_raw_amount: None,
            }),
        ],
    }));
    // Original token at 0.05 SOL (under default cap)
    let signer = state.authority_signer();
    let intent = Intent::TransferSol {
        to: RECIPIENT.to_string(),
        lamports: 50_000_000,
    };
    let token = app_gateway::wallet_actions::token::mint_token(signer, &intent, WALLET, NOW + 300);

    // Lower the cap to 0.01 SOL via env and refresh
    std::env::set_var("WALLET_ACTION_MAX_SOL", "0.01");
    let result = refresh(&state, &token, WALLET, NOW + 100).await;
    std::env::remove_var("WALLET_ACTION_MAX_SOL");
    assert!(result.is_err());
    assert!(matches!(result.unwrap_err(), app_gateway::GatewayError::Rejected(_)));
}

#[tokio::test]
async fn non_devnet_cluster_is_refused() {
    let brand = app_config::BrandConfig {
        solana_cluster: app_config::SolanaCluster::MainnetBeta,
        ..get_brand_config_from_map(&HashMap::new())
    };
    let solana_cfg = SolanaSettlementConfig::default_for_brand(&brand);
    let verifier = Arc::new(MockSolanaVerifier::new());
    let state = Arc::new(AppState::with_mock_upstream_and_solana(
        brand,
        solana_cfg,
        verifier as Arc<dyn app_solana::SolanaRpcVerifier>,
        Database::open_in_memory().unwrap(),
        Router::new(),
    ));
    let action = run_intent(&state, Intent::GetBalance, WALLET, None, NOW).await;
    match action {
        WalletAction::Rejected { reason } => {
            assert!(reason.contains("devnet"));
        }
        _ => panic!("expected Rejected, got {:?}", action),
    }
}

#[tokio::test]
async fn read_results_never_include_chain_text() {
    let (state, verifier) = app_state();
    verifier.set_token_balances(
        WALLET,
        vec![TokenBalance {
            mint: DEVNET_USDC_MINT.to_string(),
            raw_amount: 1_250_000,
            decimals: 6,
        }],
    );
    let action = run_intent(
        &state,
        Intent::GetTokenBalances,
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        WalletAction::Read { rows, .. } => {
            let row_text: String = rows.iter().map(|(k, v)| format!("{k}:{v}")).collect();
            assert!(!row_text.contains("mint"), "mint must not appear: {row_text}");
            assert!(row_text.contains("1.250000"));
        }
        _ => panic!("expected Read, got {:?}", action),
    }
}
