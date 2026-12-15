use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use app_config::get_brand_config_from_map;
use app_db::Database;
use app_gateway::{build_router, dispatch_request, AppState};
use app_solana::{
    anchor_memo_text, commit, sign_receipt, AuthorityKind, AuthoritySigner, LocalKeypairSigner,
    MemoAnchor, MockSolanaVerifier, PrivacyLevel, ReceiptFacts, ReceiptPayload, ReceiptPrivacy,
    ReceiptSource, SignedReceipt, SolanaError, SolanaRpcVerifier, SolanaSettlementConfig,
    VerifiedBurnEvent, VerifiedTransferEvent, RECEIPT_SCHEMA,
};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    Router,
};
use serde_json::{json, Value};
use std::collections::HashMap;

const WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";
const OTHER_WALLET: &str = "9xQeWvG816bUx9EPjHmaT23yvVM2ZWbrrpZb9PusVFin";

fn anchor_sig() -> String {
    bs58::encode([1u8; 64]).into_string()
}

fn payload(wallet: Option<&str>, authority: AuthorityKind) -> ReceiptPayload {
    let salt = [3u8; 32];
    ReceiptPayload {
        schema: RECEIPT_SCHEMA.to_string(),
        receipt_id: "rcpt_test".into(),
        cluster: "devnet".into(),
        issued_at: 1_800_000_000,
        source: ReceiptSource::OpenrouterPersonal,
        requested_model: "t/model:free".into(),
        reported_model: None,
        reported_provider: None,
        generation_id: None,
        prompt_tokens: None,
        completion_tokens: None,
        latency_ms: 10,
        privacy: ReceiptPrivacy {
            level: PrivacyLevel::RetentionRoutingNotRequested,
            facts: ReceiptFacts {
                zdr_requested: false,
                zero_retention_route_listed: None,
                safety_retention: None,
                canary_checked_at: None,
            },
        },
        wallet: wallet.map(str::to_owned),
        authority,
        prompt_commitment: commit(&salt, "p"),
        reply_commitment: commit(&salt, "r"),
    }
}

fn app_with(verifier: Arc<dyn SolanaRpcVerifier>) -> (Router, Arc<AppState>) {
    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream_and_solana(
        brand.clone(),
        SolanaSettlementConfig::default_for_brand(&brand),
        verifier,
        Database::open_in_memory().unwrap(),
        Router::new(),
    ));
    (build_router(state.clone()), state)
}

fn issued_by(state: &AppState, wallet: Option<&str>, authority: AuthorityKind) -> SignedReceipt {
    sign_receipt(state.authority_signer(), payload(wallet, authority)).unwrap()
}

async fn post(router: &Router, path: &str, body: Value) -> (StatusCode, Value) {
    let response = dispatch_request(
        router,
        Request::post(path)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    let status = response.status();
    let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

async fn verify(router: &Router, receipt: &SignedReceipt) -> Value {
    let (status, body) = post(router, "/v1/receipts/verify", json!({ "receipt": receipt })).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["checks"].clone()
}

fn anchored(mut receipt: SignedReceipt) -> SignedReceipt {
    receipt.anchor_signature = Some(anchor_sig());
    receipt
}

#[tokio::test]
async fn valid_receipt_verifies_and_reports_not_anchored() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let receipt = issued_by(&state, None, AuthorityKind::Configured);
    let checks = verify(&router, &receipt).await;
    assert_eq!(checks["digest"], true);
    assert_eq!(checks["signature"], true);
    assert_eq!(checks["issuer"]["is_this_gateway"], true);
    assert_eq!(checks["anchor"]["state"], "not_anchored");
}

#[tokio::test]
async fn tampered_receipt_fails_digest_and_signature() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let mut receipt = issued_by(&state, None, AuthorityKind::Configured);
    receipt.payload.requested_model = "t/other:free".into();
    let checks = verify(&router, &receipt).await;
    assert_eq!(checks["digest"], false);
    assert_eq!(checks["signature"], false);
}

#[tokio::test]
async fn forged_receipt_signed_by_another_key_is_not_from_this_gateway() {
    let (router, _state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let forger = LocalKeypairSigner::from_seed([77u8; 32]);
    let receipt = sign_receipt(&forger, payload(None, AuthorityKind::Configured)).unwrap();
    let checks = verify(&router, &receipt).await;
    assert_eq!(checks["digest"], true);
    assert_eq!(checks["signature"], true, "valid for its own key");
    assert_eq!(checks["issuer"]["is_this_gateway"], false);
    assert_eq!(checks["issuer"]["pubkey"], forger.pubkey_base58());
}

#[tokio::test]
async fn authority_comes_from_the_gateway_signer_not_the_receipt_claim() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    assert!(
        state.authority_signer().is_dev_key(),
        "tests run on the dev key"
    );
    // A receipt signed by the dev key that claims `Configured` is still reported as dev.
    for claim in [AuthorityKind::Dev, AuthorityKind::Configured] {
        let receipt = issued_by(&state, None, claim);
        assert_eq!(verify(&router, &receipt).await["authority"], "dev");
    }
}

#[tokio::test]
async fn receipt_signed_by_another_key_reports_unknown_authority() {
    let (router, _state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let forger = LocalKeypairSigner::from_seed([77u8; 32]);
    let receipt = sign_receipt(&forger, payload(None, AuthorityKind::Configured)).unwrap();
    let checks = verify(&router, &receipt).await;
    assert_eq!(checks["authority"], "unknown");
    assert_eq!(checks["issuer"]["is_this_gateway"], false);
}

#[tokio::test]
async fn verify_of_an_unanchored_receipt_needs_no_receipt_slot() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let (receipt_slots, _) = state.slots_for_test();
    let held = receipt_slots
        .clone()
        .try_acquire_many_owned(u32::try_from(receipt_slots.available_permits()).unwrap())
        .unwrap();
    let receipt = issued_by(&state, None, AuthorityKind::Configured);
    assert_eq!(
        verify(&router, &receipt).await["anchor"]["state"],
        "not_anchored"
    );
    drop(held);
}

#[tokio::test]
async fn receipt_rpc_never_takes_marketplace_slots() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let (receipt_slots, marketplace_slots) = state.slots_for_test();
    let before = marketplace_slots.available_permits();
    let receipt = anchored(issued_by(&state, Some(WALLET), AuthorityKind::Configured));
    verify(&router, &receipt).await;
    post(
        &router,
        "/v1/receipts/anchor",
        json!({"receipt": receipt, "wallet": WALLET}),
    )
    .await;
    assert_eq!(marketplace_slots.available_permits(), before);
    // With every receipt slot held, an RPC-needing verify is rate limited, not served.
    let _held = receipt_slots
        .clone()
        .try_acquire_many_owned(u32::try_from(receipt_slots.available_permits()).unwrap())
        .unwrap();
    let (status, _) = post(
        &router,
        "/v1/receipts/verify",
        json!({ "receipt": receipt }),
    )
    .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn anchor_endpoint_rejects_a_receipt_for_another_cluster() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let mut body = payload(None, AuthorityKind::Configured);
    body.cluster = "mainnet".into();
    let receipt = sign_receipt(state.authority_signer(), body).unwrap();
    let (status, _) = post(
        &router,
        "/v1/receipts/anchor",
        json!({"receipt": receipt, "wallet": WALLET}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

async fn anchor_case(
    wallet: Option<&str>,
    memo: impl Fn(&SignedReceipt) -> String,
    signer: &str,
    succeeded: bool,
) -> Value {
    let verifier = Arc::new(MockSolanaVerifier::new());
    let (router, state) = app_with(verifier.clone());
    let receipt = anchored(issued_by(&state, wallet, AuthorityKind::Configured));
    verifier.register_memo_anchor(
        &anchor_sig(),
        MemoAnchor {
            memo: memo(&receipt),
            signer: signer.into(),
            slot: 9,
            succeeded,
        },
    );
    verify(&router, &receipt).await["anchor"].clone()
}

#[tokio::test]
async fn anchor_with_matching_memo_and_signer_is_verified() {
    let anchor = anchor_case(
        Some(WALLET),
        |r| anchor_memo_text(&r.payload_sha256_hex),
        WALLET,
        true,
    )
    .await;
    assert_eq!(anchor["state"], "verified");
    assert_eq!(anchor["signer"], WALLET);
    assert_eq!(anchor["slot"], 9);
    assert_eq!(anchor["unbound"], false);
}

#[tokio::test]
async fn anchor_by_a_different_wallet_than_the_receipt_names_is_signer_mismatch() {
    let anchor = anchor_case(
        Some(WALLET),
        |r| anchor_memo_text(&r.payload_sha256_hex),
        OTHER_WALLET,
        true,
    )
    .await;
    assert_eq!(anchor["state"], "signer_mismatch");
}

#[tokio::test]
async fn anchor_with_a_different_digest_is_memo_mismatch() {
    let anchor = anchor_case(
        Some(WALLET),
        |_| anchor_memo_text(&"0".repeat(64)),
        WALLET,
        true,
    )
    .await;
    assert_eq!(anchor["state"], "memo_mismatch");
}

#[tokio::test]
async fn receipt_without_wallet_reports_unbound() {
    let anchor = anchor_case(
        None,
        |r| anchor_memo_text(&r.payload_sha256_hex),
        OTHER_WALLET,
        true,
    )
    .await;
    assert_eq!(anchor["state"], "verified");
    assert_eq!(anchor["unbound"], true);
}

#[tokio::test]
async fn failed_anchor_transaction_is_reported() {
    let anchor = anchor_case(
        Some(WALLET),
        |r| anchor_memo_text(&r.payload_sha256_hex),
        WALLET,
        false,
    )
    .await;
    assert_eq!(anchor["state"], "failed_transaction");
}

#[tokio::test]
async fn unknown_anchor_signature_is_not_found() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let receipt = anchored(issued_by(&state, None, AuthorityKind::Configured));
    assert_eq!(
        verify(&router, &receipt).await["anchor"]["state"],
        "not_found"
    );
}

struct DownVerifier;

impl SolanaRpcVerifier for DownVerifier {
    fn verify_credit_burn<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedBurnEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("down".into())) })
    }
    fn verify_usdc_transfer<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedTransferEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("down".into())) })
    }
    fn fetch_memo_anchor<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<MemoAnchor, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("down".into())) })
    }
    fn fetch_latest_blockhash<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("down".into())) })
    }
}

struct GarbledVerifier;

impl SolanaRpcVerifier for GarbledVerifier {
    fn verify_credit_burn<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedBurnEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("x".into())) })
    }
    fn verify_usdc_transfer<'a>(
        &'a self,
        _: &'a str,
        _: &'a str,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<VerifiedTransferEvent, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("x".into())) })
    }
    fn fetch_memo_anchor<'a>(
        &'a self,
        _: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<MemoAnchor, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::InvalidSignature("garbled".into())) })
    }
    fn fetch_latest_blockhash<'a>(
        &'a self,
    ) -> Pin<Box<dyn Future<Output = Result<String, SolanaError>> + Send + 'a>> {
        Box::pin(async { Err(SolanaError::RpcError("x".into())) })
    }
}

#[tokio::test]
async fn an_unparseable_transaction_is_unreadable_not_a_memo_mismatch() {
    let (router, state) = app_with(Arc::new(GarbledVerifier));
    let receipt = anchored(issued_by(&state, None, AuthorityKind::Configured));
    assert_eq!(
        verify(&router, &receipt).await["anchor"]["state"],
        "unreadable_transaction"
    );
}

#[tokio::test]
async fn rpc_failure_reports_rpc_unavailable_not_an_error() {
    let (router, state) = app_with(Arc::new(DownVerifier));
    let receipt = anchored(issued_by(&state, None, AuthorityKind::Configured));
    let checks = verify(&router, &receipt).await;
    assert_eq!(checks["digest"], true, "off-chain checks still run");
    assert_eq!(checks["anchor"]["state"], "rpc_unavailable");
}

#[tokio::test]
async fn anchor_endpoint_builds_a_memo_transaction_for_a_valid_receipt() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let receipt = issued_by(&state, Some(WALLET), AuthorityKind::Configured);
    let (status, body) = post(
        &router,
        "/v1/receipts/anchor",
        json!({"receipt": receipt, "wallet": WALLET}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["memo"], anchor_memo_text(&receipt.payload_sha256_hex));
    assert_eq!(body["caip2_chain"], "solana:devnet");
    assert!(body["transaction_base64"]
        .as_str()
        .is_some_and(|t| !t.is_empty()));
}

#[tokio::test]
async fn anchor_endpoint_rejects_wallet_that_differs_from_the_receipt_wallet() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let receipt = issued_by(&state, Some(WALLET), AuthorityKind::Configured);
    let (status, _) = post(
        &router,
        "/v1/receipts/anchor",
        json!({"receipt": receipt, "wallet": OTHER_WALLET}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = post(
        &router,
        "/v1/receipts/anchor",
        json!({"receipt": receipt, "wallet": "garbage"}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn anchor_endpoint_rejects_a_tampered_receipt() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let mut receipt = issued_by(&state, None, AuthorityKind::Configured);
    receipt.payload.latency_ms += 5;
    let (status, _) = post(
        &router,
        "/v1/receipts/anchor",
        json!({"receipt": receipt, "wallet": WALLET}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn oversized_body_is_rejected() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let mut receipt = issued_by(&state, None, AuthorityKind::Configured);
    receipt.payload.requested_model = "x".repeat(20_000);
    let (status, _) = post(
        &router,
        "/v1/receipts/verify",
        json!({ "receipt": receipt }),
    )
    .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn wrong_schema_and_malformed_bodies_are_client_errors() {
    let (router, state) = app_with(Arc::new(MockSolanaVerifier::new()));
    let mut receipt = issued_by(&state, None, AuthorityKind::Configured);
    receipt.payload.schema = "other".into();
    let (status, _) = post(
        &router,
        "/v1/receipts/verify",
        json!({ "receipt": receipt }),
    )
    .await;
    assert!(status.is_client_error());
    let (status, _) = post(&router, "/v1/receipts/verify", json!({"receipt": "nope"})).await;
    assert!(status.is_client_error());
    let (status, _) = post(&router, "/v1/receipts/verify", json!({})).await;
    assert!(status.is_client_error());
}
