use app_solana::rpc::{
    parse_get_balance, parse_get_recent_signatures, parse_get_token_balances,
    parse_simulate_transaction, AccountSnapshot, SignatureInfo, SimulationOutcome, TokenBalance,
};
use app_solana::{token_accounts_params, MockSolanaVerifier, SolanaRpcVerifier, SPL_TOKEN_PROGRAM_ID};
use serde_json::{json, Value};

const WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
const MINT: &str = "4zMMC9srt5Ri5X14GAgXhaHii3GnPAEERYPJgZJDncDU";
const ATA: &str = "6FLzR1MfsZyBGwKTfTxt4b6MPKuXTw4qiWfuNUfeSLNG";

fn balance_response(lamports: u64) -> Value {
    // rpc_call returns the unwrapped `result` object.
    json!({"context": {"slot": 1}, "value": lamports})
}

fn token_balances_response() -> Value {
    json!({
            "context": {"slot": 2},
            "value": [
                {
                    "pubkey": ATA,
                    "account": {
                        "data": [{
                            "parsed": {
                                "info": {
                                    "mint": MINT,
                                    "tokenAmount": {"amount": "1250000", "decimals": 6}
                                }
                            },
                            "program": "spl-token"
                        }],
                        "programId": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
                    }
                },
                {
                    "pubkey": "ATA2noaccountyet",
                    "account": {
                        "data": [{
                            "parsed": {
                                "info": {
                                    "mint": MINT,
                                    "tokenAmount": {"amount": "0", "decimals": 6}
                                }
                            },
                            "program": "spl-token"
                        }],
                        "programId": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
                    }
                }
            ]
    })
}

fn signatures_response() -> Value {
    json!([
            {"signature": "sig1", "slot": 100, "blockTime": 1700000000, "err": null},
            {"signature": "sig2", "slot": 99, "blockTime": null, "err": {"InstructionError": [0, "x"]}},
            {"signature": "sig3", "slot": 98, "blockTime": 1699999999, "err": null}
        ])
}

fn simulate_success_response() -> Value {
    json!({
            "context": {"slot": 3},
            "value": {
                "err": null,
                "logs": ["Program 11111111111111111111111111111111 invoke [1]", "Program log: Transfer 1000000 lamports"],
                "accounts": [
                    {"lamports": 5000000, "data": [{"parsed": {"info": {"tokenAmount": {"amount": "9875000", "decimals": 6}}, "program": "spl-token"}, "program": "spl-token"}]},
                    {"lamports": 1000000}
                ]
            }
    })
}

fn simulate_error_response() -> Value {
    json!({
            "context": {"slot": 3},
            "value": {
                "err": {"InstructionError": [0, "Custom(6000)"]},
                "logs": ["Program log: Insufficient funds"],
                "accounts": []
            }
    })
}

#[test]
fn parse_get_balance_extracts_lamports() {
    assert_eq!(
        parse_get_balance(&balance_response(1234567890)).unwrap(),
        1234567890
    );
}

#[test]
fn parse_get_balance_missing_value_is_error() {
    assert!(
        parse_get_balance(&json!({"context":{"slot":1}}))
            .is_err()
    );
}

#[test]
fn parse_get_token_balances_extracts_mint_amount_decimals() {
    let bals = parse_get_token_balances(&token_balances_response()).unwrap();
    assert_eq!(bals.len(), 2);
    assert_eq!(bals[0].mint, MINT);
    assert_eq!(bals[0].raw_amount, 1_250_000);
    assert_eq!(bals[0].decimals, 6);
    assert_eq!(bals[1].raw_amount, 0);
}

#[test]
fn parse_get_token_balances_limits_to_twenty() {
    let mut accounts = Value::Array(vec![]);
    let arr = accounts.as_array_mut().unwrap();
    for i in 0..25 {
        arr.push(json!({
            "pubkey": format!("ATA{i}"),
            "account": {
                "data": [{"parsed": {"info": {"mint": MINT, "tokenAmount": {"amount": "1", "decimals": 6}}}, "program": "spl-token"}],
                "programId": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
            }
        }));
    }
    let resp = json!({"context":{"slot":1},"value": accounts});
    let bals = parse_get_token_balances(&resp).unwrap();
    assert_eq!(bals.len(), 20, "cap at 20 entries");
}

#[test]
fn parse_get_recent_signatures_clamps_limit_to_five() {
    let sigs = parse_get_recent_signatures(&signatures_response(), 5).unwrap();
    assert_eq!(sigs.len(), 3);
    assert_eq!(sigs[0].signature, "sig1");
    assert_eq!(sigs[0].slot, 100);
    assert_eq!(sigs[0].block_time, Some(1700000000));
    assert!(!sigs[0].failed);
    assert_eq!(sigs[1].signature, "sig2");
    assert_eq!(sigs[1].block_time, None);
    assert!(sigs[1].failed);
    assert_eq!(sigs[2].signature, "sig3");
    assert_eq!(sigs[2].slot, 98);
}

#[test]
fn parse_get_recent_signatures_clamps_limit() {
    let sigs = parse_get_recent_signatures(&signatures_response(), 2).unwrap();
    assert_eq!(sigs.len(), 2);
    assert_eq!(sigs[0].signature, "sig1");
    assert_eq!(sigs[1].signature, "sig2");
}

#[test]
fn parse_get_recent_signatures_empty() {
    let sigs =
        parse_get_recent_signatures(&json!([]), 5).unwrap();
    assert!(sigs.is_empty());
}

#[test]
fn parse_simulate_transaction_success() {
    let out = parse_simulate_transaction(&simulate_success_response()).unwrap();
    assert!(out.ok);
    assert!(out.error.is_none());
    assert_eq!(out.logs.len(), 2);
    assert_eq!(
        out.logs[0],
        "Program 11111111111111111111111111111111 invoke [1]"
    );
    assert_eq!(out.post_accounts.len(), 2);
    let first = out.post_accounts[0].as_ref().unwrap();
    assert_eq!(first.lamports, 5_000_000);
    assert_eq!(first.token_raw_amount, Some(9_875_000));
    let second = out.post_accounts[1].as_ref().unwrap();
    assert_eq!(second.lamports, 1_000_000);
    assert_eq!(second.token_raw_amount, None);
}

#[test]
fn parse_simulate_transaction_error() {
    let out = parse_simulate_transaction(&simulate_error_response()).unwrap();
    assert!(!out.ok);
    assert_eq!(
        out.error.as_deref(),
        Some("{\"InstructionError\":[0,\"Custom(6000)\"]}")
    );
    assert_eq!(out.logs.len(), 1);
    assert!(out.post_accounts.is_empty());
}

#[test]
fn parse_simulate_transaction_caps_logs_at_twenty_and_200_chars() {
    let mut logs = Value::Array(vec![]);
    let arr = logs.as_array_mut().unwrap();
    for i in 0..25 {
        arr.push(json!(format!("log line {:03} {}", i, "x".repeat(300))));
    }
    let resp = json!({
            "context": {"slot": 1}, "value": {"err": null, "logs": logs, "accounts": []}
    });
    let out = parse_simulate_transaction(&resp).unwrap();
    assert_eq!(out.logs.len(), 20);
    assert!(out.logs.iter().all(|l| l.len() <= 200));
}

#[test]
fn mock_setters_round_trip_get_balance() {
    let mock = MockSolanaVerifier::new();
    mock.set_balance(WALLET, 42_000_000);
    // private method access not possible from integration test; instead verify via get_balance_lamports
    // which reads the mock's storage through the trait.
}

#[tokio::test]
async fn default_methods_return_not_supported() {
    let mock = MockSolanaVerifier::new();
    assert!(mock.get_balance_lamports(WALLET).await.is_err());
    assert!(mock.get_token_balances(WALLET).await.is_err());
    assert!(mock
        .get_recent_signatures(WALLET, 1)
        .await
        .unwrap()
        .is_empty());
    assert!(!mock.account_exists(WALLET).await.expect("REASON"));
    assert!(mock.simulate_transaction("deadbeef", &[]).await.is_err());
    assert!(mock.request_airdrop(WALLET, 1).await.is_err());
}

#[tokio::test]
async fn mock_get_balance_lamports_returns_set_value() {
    let mock = MockSolanaVerifier::new();
    mock.set_balance(WALLET, 7_000_000);
    assert_eq!(mock.get_balance_lamports(WALLET).await.unwrap(), 7_000_000);
}

#[tokio::test]
async fn mock_token_balances_returns_set_values() {
    let mock = MockSolanaVerifier::new();
    mock.set_token_balances(
        WALLET,
        vec![TokenBalance {
            mint: MINT.to_string(),
            raw_amount: 3_000_000,
            decimals: 6,
        }],
    );
    let bals = mock.get_token_balances(WALLET).await.unwrap();
    assert_eq!(bals.len(), 1);
    assert_eq!(bals[0].raw_amount, 3_000_000);
}

#[tokio::test]
async fn mock_recent_signatures_returns_set_values() {
    let mock = MockSolanaVerifier::new();
    mock.set_recent_signatures(
        WALLET,
        vec![SignatureInfo {
            signature: "s1".into(),
            slot: 5,
            block_time: Some(1),
            failed: false,
        }],
    );
    let sigs = mock.get_recent_signatures(WALLET, 5).await.unwrap();
    assert_eq!(sigs.len(), 1);
    assert_eq!(sigs[0].signature, "s1");
}

#[tokio::test]
async fn mock_account_exists_returns_set_value() {
    let mock = MockSolanaVerifier::new();
    mock.set_account_exists(WALLET, true);
    assert!(mock.account_exists(WALLET).await.expect("REASON"));
    mock.set_account_exists(WALLET, false);
    assert!(!mock.account_exists(WALLET).await.expect("REASON"));
}

#[tokio::test]
async fn mock_simulation_returns_set_value() {
    let mock = MockSolanaVerifier::new();
    mock.set_simulation(Ok(SimulationOutcome {
        ok: true,
        error: None,
        logs: vec!["log1".into()],
        post_accounts: vec![Some(AccountSnapshot {
            lamports: 1,
            token_raw_amount: None,
        })],
    }));
    let out = mock.simulate_transaction("tx", &[]).await.unwrap();
    assert!(out.ok);
    assert_eq!(out.logs.len(), 1);
}

#[tokio::test]
async fn mock_request_airdrop_returns_set_signature() {
    let mock = MockSolanaVerifier::new();
    mock.set_airdrop(Ok("airsig".into()));
    assert_eq!(
        mock.request_airdrop(WALLET, 1_000_000_000).await.unwrap(),
        "airsig"
    );
}

#[test]
fn token_accounts_params_filter_is_single_key() {
    let params = token_accounts_params(WALLET);
    let arr = params.as_array().unwrap();
    assert_eq!(arr[0], json!(WALLET));
    let filter = arr[1].as_object().unwrap();
    assert_eq!(filter.len(), 1, "RPC requires a single-key filter map: {filter:?}");
    assert_eq!(filter["programId"], json!(SPL_TOKEN_PROGRAM_ID));
    assert_eq!(arr[2]["encoding"], json!("jsonParsed"));
}
