use app_config::{get_brand_config_from_map, BrandConfig, SolanaCluster};
use app_db::Database;
use app_gateway::{
    build_router, dispatch_request, AppState,
    wallet_actions::{
        run_intent, refresh, wallet_action_for_reply, Intent, Proposal, TokenError, WalletAction,
    },
};
use app_solana::{
    AuthoritySigner, DEVNET_USDC_MINT, LocalKeypairSigner, MockSolanaVerifier,
    SimulationOutcome, SolanaSettlementConfig, TokenBalance,
};
use app_solana::rpc::{parse_get_balance, AccountSnapshot};
use app_gateway::GatewayError;
use axum::{
    body::Body,
    extract::{Json, State},
    http::{header, Request},
    Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;

const WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
const RECIPIENT: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";
const NOW: i64 = 1_700_000_000;

#[test]
fn wallet_action_json_uses_type_tag_and_flattens_proposal() {
    let read = serde_json::to_value(WalletAction::Read {
        title: "t".into(),
        rows: vec![("k".into(), "v".into())],
    })
    .unwrap();
    assert_eq!(read["type"], json!("read"));
    assert_eq!(read["title"], json!("t"));

    let proposal = serde_json::to_value(WalletAction::Proposal(Proposal {
        token: "tok".into(),
        expires_at: 1,
        summary: "s".into(),
        kind: "transfer_sol".into(),
        to: Some(RECIPIENT.into()),
        amount_display: "0.01 SOL".into(),
        fee_payer: WALLET.into(),
        extra_rent_lamports: 0,
        payer_lamports_change: None,
        simulation_logs: vec![],
        transaction_base64: "AAAA".into(),
        message_base58: "1111".into(),
        caip2_chain: "solana:devnet".into(),
    }))
    .unwrap();
    assert_eq!(proposal["type"], json!("proposal"));
    assert_eq!(proposal["kind"], json!("transfer_sol"));
    assert_eq!(proposal["to"], json!(RECIPIENT));
    assert!(proposal.get("proposal").is_none());

    let blocked = serde_json::to_value(WalletAction::Blocked { reason: "no".into() }).unwrap();
    assert_eq!(blocked["type"], json!("blocked"));
    assert_eq!(blocked["reason"], json!("no"));
}

fn app_state() -> (Arc<AppState>, Arc<MockSolanaVerifier>) {
    let brand = get_brand_config_from_map(&HashMap::new());
    let solana_cfg = SolanaSettlementConfig::default_for_brand(&brand);
    let verifier = Arc::new(MockSolanaVerifier::new());
    let mut upstream = Router::new();
    upstream = upstream.route(
        "/models/user",
        axum::routing::get(|_req: axum::extract::Request| async {
            axum::Json(json!({
                "data": [{
                    "id": "sunroute-demo-free",
                    "name": "SunRoute Devnet Sandbox",
                    "architecture": {
                        "input_modalities": ["text"],
                        "output_modalities": ["text"]
                    },
                    "pricing": {
                        "prompt": "0",
                        "completion": "0"
                    }
                }]
            }))
        }),
    );
    let state = Arc::new(AppState::with_mock_upstream_and_solana(
        brand.clone(),
        solana_cfg,
        verifier.clone() as Arc<dyn app_solana::SolanaRpcVerifier>,
        Database::open_in_memory().unwrap(),
        upstream,
    ));
    (state, verifier)
}

#[tokio::test]
async fn get_balance_is_rendered_by_sunroute() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 7_000_000_000);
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
            assert_eq!(rows[0].1, "7 SOL");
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
    let (ata, _) = app_solana::derive_associated_token_address(
        WALLET,
        DEVNET_USDC_MINT,
        app_solana::SPL_TOKEN_PROGRAM_ID,
    )
    .unwrap();
    verifier.set_account_exists(&ata, true);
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
            assert!(row_text.contains("1.25"), "amount with its own decimals: {row_text}");
        }
        _ => panic!("expected Read, got {:?}", action),
    }
}

/// Wallet action extraction from model replies (pure function tests).

#[tokio::test]
async fn plain_reply_has_no_wallet_action() {
    let (state, _) = app_state();
    let action = wallet_action_for_reply(
        &state,
        "The capital of France is Paris.",
        "What is the capital of France?",
        WALLET,
        None,
        NOW,
    )
    .await;
    assert!(action.is_none());
}

#[tokio::test]
async fn valid_balance_intent_returns_read() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 7_000_000_000);
    let action = wallet_action_for_reply(
        &state,
        r#"{"action":"get_balance"}"#,
        "What is my balance?",
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        Some(WalletAction::Read { title, rows }) => {
            assert_eq!(title, "Devnet balance");
            assert_eq!(rows[0].1, "7 SOL");
        }
        other => panic!("expected Read, got {:?}", other),
    }
}

#[tokio::test]
async fn recipient_not_in_prompt_is_rejected_not_proposed() {
    let (state, _) = app_state();
    let action = wallet_action_for_reply(
        &state,
        r#"{"action":"transfer_sol","to":"9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin","amount":"0.01"}"#,
        "Send some money to my friend",
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        Some(WalletAction::Rejected { reason }) => {
            assert!(reason.contains("does not appear"), "{reason}");
        }
        other => panic!("expected Rejected, got {:?}", other),
    }
}

#[tokio::test]
async fn two_intents_is_rejected() {
    let (state, _) = app_state();
    let action = wallet_action_for_reply(
        &state,
        r#"{"action":"get_balance"} and {"action":"get_token_balances"}"#,
        "Do both",
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        Some(WalletAction::Rejected { reason }) => {
            assert!(reason.contains("more than one action"), "{reason}");
        }
        other => panic!("expected Rejected, got {:?}", other),
    }
}

#[tokio::test]
async fn prose_around_one_intent_proposes() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 7_000_000_000);
    let action = wallet_action_for_reply(
        &state,
        "Sure! Here is your balance: {\"action\":\"get_balance\"} Hope that helps!",
        "What is my balance?",
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        Some(WalletAction::Read { .. }) => {}
        other => panic!("expected Read, got {:?}", other),
    }
}

#[tokio::test]
async fn model_text_never_reaches_transaction() {
    let (state, verifier) = app_state();
    verifier.set_balance(WALLET, 10_000_000_000);
    verifier.set_account_exists(RECIPIENT, true);
    verifier.set_simulation(Ok(SimulationOutcome {
        ok: true,
        error: None,
        logs: vec![],
        post_accounts: vec![
            Some(AccountSnapshot {
                lamports: 9_990_000_000,
                token_raw_amount: None,
            }),
            Some(AccountSnapshot {
                lamports: 10_000_000,
                token_raw_amount: None,
            }),
        ],
    }));
    // Model prose says a different amount, but the validated intent is what matters.
    let action = wallet_action_for_reply(
        &state,
        "I'll send 999999.99 SOL: {\"action\":\"transfer_sol\",\"to\":\"9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin\",\"amount\":\"0.01\"}",
        "Send 0.01 SOL to 9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin",
        WALLET,
        None,
        NOW,
    )
    .await;
    match action {
        Some(WalletAction::Proposal(p)) => {
            assert_eq!(p.amount_display, "0.01 SOL");
            assert_eq!(p.summary, "Send 0.01 SOL to 9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin");
        }
        other => panic!("expected Proposal, got {:?}", other),
    }
}

/// HTTP-level tests for the wallet_tools request field.

async fn post_studio(
    router: &Router,
    path: &str,
    body: Value,
) -> (axum::http::StatusCode, Value) {
    let response = dispatch_request(
        router,
        Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer sk-or-test123456789012345678901234567890123456789012345678901234567890123")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20).await.unwrap();
    let data: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    eprintln!("DEBUG post_studio {} {}: {:?}", path, status, data);
    (status, data)
}

#[tokio::test]
async fn wallet_tools_without_wallet_is_400() {
    let (state, _) = app_state();
    let router = build_router(state.clone());
    let body = json!({
        "model": "sunroute-demo-free",
        "prompt": "hi",
        "wallet_tools": true,
    });
    let (status, _) = post_studio(&router, "/v1/studio/openrouter/chat", body).await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn airdrop_daily_limit_per_ip_across_wallets() {
    let (state, verifier) = app_state();
    verifier.set_airdrop(Ok("airsig".into()));
    let ip = "203.0.113.7";
    for i in 1..=5u8 {
        let wallet = bs58::encode([i; 32]).into_string();
        let action = run_intent(
            &state,
            Intent::RequestAirdrop { lamports: 1_000_000 },
            &wallet,
            Some(ip),
            NOW + i as i64,
        )
        .await;
        assert!(
            matches!(action, WalletAction::Read { .. }),
            "request {i} should succeed: {action:?}"
        );
    }
    let sixth = bs58::encode([99u8; 32]).into_string();
    let action = run_intent(
        &state,
        Intent::RequestAirdrop { lamports: 1_000_000 },
        &sixth,
        Some(ip),
        NOW + 60,
    )
    .await;
    match action {
        WalletAction::Blocked { reason } => assert!(reason.contains("five requests"), "{reason}"),
        other => panic!("expected Blocked, got {:?}", other),
    }
}

#[tokio::test]
async fn refresh_ignores_client_supplied_now() {
    let (state, _) = app_state();
    let router = build_router(state.clone());
    let signer = state.authority_signer();
    // Expired long ago (2023); a client claiming now=0 must not resurrect it.
    let token = app_gateway::wallet_actions::token::mint_token(
        signer,
        &Intent::GetBalance,
        WALLET,
        NOW - 10,
    );
    let body = json!({"token": token, "wallet": WALLET, "now": 0});
    let (status, _) = post_studio(&router, "/v1/wallet-actions/refresh", body).await;
    assert_eq!(status, axum::http::StatusCode::BAD_REQUEST);
}
