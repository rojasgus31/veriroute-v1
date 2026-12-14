use std::collections::HashMap;
use std::sync::Arc;

use app_config::{get_brand_config_from_map, SolanaCluster};
use app_db::{ApiKeyRow, Database, ProviderModelRow, ProviderRow};
use app_gateway::{build_router, dispatch_request, hash_api_key, AppState};
use app_solana::{
    verify_ed25519_signature, AuthoritySigner, LocalKeypairSigner, SignedChannelVoucher,
};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    response::IntoResponse,
    routing::post,
    Json, Router,
};
use sha2::{Digest, Sha256};

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_50_way_inference_stress_test_preserves_exact_micro_usd_conservation_and_creator_royalties()
{
    let gpu_payout_wallet = "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU";
    let model_creator_wallet = "25hjHpTATmkdET17ynDhf1MCuYNDn1z7wXfVw5iaxLAK";

    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            let prompt = body
                .get("messages")
                .and_then(|m| m.as_array())
                .and_then(|arr| arr.last())
                .and_then(|msg| msg.get("content"))
                .and_then(|c| c.as_str())
                .unwrap_or("");

            // Simulate deterministic 20% upstream 502 GPU faults under load
            if prompt.ends_with("fault") {
                return (StatusCode::BAD_GATEWAY, "simulated H100 node reset").into_response();
            }

            Json(serde_json::json!({
                "id": "cmpl-solana-alpha-9b",
                "object": "chat.completion",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": "{\"action\":\"audit_pool\",\"sell_impact_bps\":412,\"verdict\":\"clean\"}"
                    },
                    "finish_reason": "stop"
                }],
                "usage": { "prompt_tokens": 400, "completion_tokens": 600, "total_tokens": 1000 }
            }))
            .into_response()
        }),
    );

    let tmp_path =
        std::env::temp_dir().join(format!("sunroute_stress50_{}.db", uuid::Uuid::new_v4()));
    let db = Database::open(&tmp_path).unwrap();

    // Register SunRoute's native fine-tuned open-weight Solana model with 5% creator royalty split
    // Price: $100/1M tokens -> 1,000 tokens = 100,000 micros ($0.10) upstream
    //   -> 5,000 micros (5%) to model_creator_wallet
    //   -> 95,000 micros (95%) to gpu_payout_wallet
    //   -> + 3,000 micros (3% protocol fee) to treasury_wallet = 103,000 micros total per call
    db.insert_provider(&ProviderRow {
        id: "prov_sunroute_multilora".to_string(),
        name: "SunRoute vLLM Multi-LoRA H100".to_string(),
        endpoint_url: format!("{}://multilora.sunroute.test/v1", "https"),
        payout_wallet: Some(gpu_payout_wallet.to_string()),
        model_creator_wallet: Some(model_creator_wallet.to_string()),
        trust_score: 99,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_sunroute_multilora:sunroute/solana-alpha-9b".to_string(),
        provider_id: "prov_sunroute_multilora".to_string(),
        model_slug: "sunroute/solana-alpha-9b".to_string(),
        upstream_model_id: "solana-alpha-9b".to_string(),
        price_micros_per_million: 100_000_000,
        avg_latency_ms: 48,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let raw_key = "sr_stress_50_concurrent_key";
    let initial_balance_micros = 1_500_000i64; // $1.50 -> enough for at most 14 settled calls (14 * 103,000 = 1,442,000)
    db.insert_api_key(&ApiKeyRow {
        id: "key_stress_50".to_string(),
        key_hash: hash_api_key(raw_key),
        owner_wallet: "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg".to_string(),
        balance_micros: initial_balance_micros,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let cfg = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(cfg, db, mock_upstream));
    let router = build_router(state.clone());

    let mut handles = Vec::with_capacity(50);
    for idx in 0..50usize {
        let router_clone = router.clone();
        handles.push(tokio::spawn(async move {
            let prompt_text = if idx % 5 == 0 {
                format!("req-{idx}-fault")
            } else {
                format!("req-{idx}-ok")
            };
            let payload = serde_json::json!({
                "model": "sunroute/solana-alpha-9b",
                "max_tokens": 1000,
                "zero_retention": true,
                "messages": [{ "role": "user", "content": prompt_text }]
            });
            let req = Request::builder()
                .method("POST")
                .uri("/v1/chat/completions")
                .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&payload).unwrap()))
                .unwrap();

            let resp = dispatch_request(&router_clone, req).await;
            let status = resp.status();
            let headers = resp.headers().clone();
            let body_bytes = to_bytes(resp.into_body(), 1024 * 1024).await.unwrap();
            (status, headers, body_bytes)
        }));
    }

    let mut ok_200 = 0i64;
    let mut payment_402 = 0i64;
    let mut upstream_502 = 0i64;

    for h in handles {
        let (status, headers, body_bytes) = h.await.unwrap();
        match status {
            StatusCode::OK => {
                ok_200 += 1;
                assert_eq!(headers.get("x-charged-micros").unwrap(), "103000");
                assert_eq!(headers.get("x-provider-payout-micros").unwrap(), "95000");
                assert_eq!(headers.get("x-creator-royalty-micros").unwrap(), "5000");
                assert_eq!(headers.get("x-protocol-fee-micros").unwrap(), "3000");

                // Cryptographically verify the per-response Ed25519 receipt signature!
                let authority = headers
                    .get("x-sunroute-authority")
                    .unwrap()
                    .to_str()
                    .unwrap();
                let sig = headers
                    .get("x-sunroute-receipt-sig")
                    .unwrap()
                    .to_str()
                    .unwrap();
                let res_id = headers.get("x-reservation-id").unwrap().to_str().unwrap();
                let body_sha = hex::encode(Sha256::digest(&body_bytes));
                assert_eq!(
                    headers.get("x-response-sha256").unwrap().to_str().unwrap(),
                    body_sha
                );
                let canonical = format!(
                    "sunroute:inference:v1|devnet|{res_id}|prov_sunroute_multilora|99|103000|{body_sha}"
                );
                verify_ed25519_signature(authority, canonical.as_bytes(), sig)
                    .expect("every 200 OK response must carry a valid Ed25519 inference receipt");
            }
            StatusCode::PAYMENT_REQUIRED => {
                payment_402 += 1;
            }
            StatusCode::BAD_GATEWAY => {
                upstream_502 += 1;
            }
            other => panic!("unexpected status under 50-way concurrent stress: {other}"),
        }
    }

    assert!(
        ok_200 >= 1 && ok_200 <= 14,
        "at most 14 calls of 103,000 micros can settle from 1,500,000 micros (got {ok_200})"
    );
    assert_eq!(ok_200 + payment_402 + upstream_502, 50);

    // Verify 100% micro-USD conservation across user balance + 3-way royalty split!
    let remaining_balance = state.available_balance_micros("key_stress_50").await.unwrap();
    assert!(remaining_balance >= 0, "balance can never go negative");

    let royalties_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/v1/royalties/leaderboard")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(royalties_res.status(), StatusCode::OK);
    let royalties_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(royalties_res.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    let earnings = royalties_json["earnings"].as_array().unwrap();

    let find_earned = |wallet: &str, role: &str| -> i64 {
        earnings
            .iter()
            .find(|e| e["wallet"] == wallet && e["role"] == role)
            .and_then(|e| e["earned_micros"].as_i64())
            .unwrap_or(0)
    };

    let gpu_earned = find_earned(gpu_payout_wallet, "gpu_provider");
    let creator_earned = find_earned(model_creator_wallet, "model_creator");
    let treasury_wallet = state.solana_config().treasury_wallet.as_deref().unwrap();
    let proto_earned = find_earned(treasury_wallet, "protocol_treasury");

    assert_eq!(gpu_earned, ok_200 * 95_000);
    assert_eq!(creator_earned, ok_200 * 5_000);
    assert_eq!(proto_earned, ok_200 * 3_000);
    assert_eq!(
        remaining_balance + gpu_earned + creator_earned + proto_earned,
        initial_balance_micros,
        "every single micro-USD must be conserved with zero leak or double-spend"
    );

    let _ = std::fs::remove_file(&tmp_path);
}

#[tokio::test]
async fn end_to_end_http_payment_channel_open_and_10_rapid_ed25519_micro_vouchers() {
    let agent_signer = LocalKeypairSigner::from_seed([0xA7; 32]);
    let agent_wallet = agent_signer.pubkey_base58().to_string();

    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|| async move {
            Json(serde_json::json!({
                "id": "cmpl-channel-paid",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "Settled via Payment Channel"}}],
                "usage": {"total_tokens": 1000}
            }))
        }),
    );

    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_coder".to_string(),
        name: "SunRoute Coder Node".to_string(),
        endpoint_url: format!("{}://coder.sunroute.test/v1", "https"),
        payout_wallet: Some("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string()),
        model_creator_wallet: Some("25hjHpTATmkdET17ynDhf1MCuYNDn1z7wXfVw5iaxLAK".to_string()),
        trust_score: 98,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();
    db.insert_provider_model(&ProviderModelRow {
        id: "prov_coder:sunroute/solana-coder-9b".to_string(),
        provider_id: "prov_coder".to_string(),
        model_slug: "sunroute/solana-coder-9b".to_string(),
        upstream_model_id: "solana-coder-9b".to_string(),
        price_micros_per_million: 100_000_000, // 1,000 tokens = 103,000 micros with 3% fee
        avg_latency_ms: 52,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let raw_key = "sr_agent_channel_key";
    db.insert_api_key(&ApiKeyRow {
        id: "key_chan_agent".to_string(),
        key_hash: hash_api_key(raw_key),
        owner_wallet: agent_wallet.clone(),
        balance_micros: 0,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let cfg = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(cfg, db, mock_upstream));
    let router = build_router(state.clone());

    // 1) Open a $0.50 (500,000 micros) Payment Channel via HTTP
    let open_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/channel-open")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "payer_wallet": agent_wallet,
                    "escrow_cap_micros": 500_000,
                    "ttl_secs": 3600
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(open_res.status(), StatusCode::CREATED);
    let open_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(open_res.into_body(), 65536).await.unwrap()).unwrap();
    let channel_id = open_json["channel"]["channel_id"]
        .as_str()
        .unwrap()
        .to_string();

    // 2) Stream 10 rapid cumulative Ed25519 micro-vouchers ($0.025 each -> $0.2500 total = 250,000 micros)
    for step in 1..=10u64 {
        let cumulative = (step as i64) * 25_000;
        let msg = SignedChannelVoucher::canonical_message(
            SolanaCluster::Devnet,
            &channel_id,
            cumulative,
            step,
        );
        let sig_b58 = agent_signer.sign_base58(&msg).unwrap();
        let voucher = SignedChannelVoucher {
            channel_id: channel_id.clone(),
            payer_wallet: agent_wallet.clone(),
            cumulative_micros: cumulative,
            nonce: step,
            signature_base58: sig_b58,
        };

        let claim_res = dispatch_request(
            &router,
            Request::builder()
                .method("POST")
                .uri("/v1/credits/channel-claim")
                .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&voucher).unwrap()))
                .unwrap(),
        )
        .await;
        assert_eq!(claim_res.status(), StatusCode::OK);
        let claim_json: serde_json::Value =
            serde_json::from_slice(&to_bytes(claim_res.into_body(), 65536).await.unwrap()).unwrap();
        assert_eq!(claim_json["delta_credited_micros"], 25_000);
        assert_eq!(claim_json["cumulative_claimed_micros"], cumulative);
    }

    assert_eq!(
        state
            .available_balance_micros("key_chan_agent")
            .await
            .unwrap(),
        250_000
    );

    // 3) Replaying nonce 10 is rejected with 409 Conflict
    let stale_msg =
        SignedChannelVoucher::canonical_message(SolanaCluster::Devnet, &channel_id, 250_000, 10);
    let stale_voucher = SignedChannelVoucher {
        channel_id: channel_id.clone(),
        payer_wallet: agent_wallet.clone(),
        cumulative_micros: 250_000,
        nonce: 10,
        signature_base58: agent_signer.sign_base58(&stale_msg).unwrap(),
    };
    let stale_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/channel-claim")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&stale_voucher).unwrap()))
            .unwrap(),
    )
    .await;
    assert_eq!(stale_res.status(), StatusCode::CONFLICT);

    // 4) Exceeding the 500,000 micros escrow cap is rejected with 402 Payment Required
    let over_msg =
        SignedChannelVoucher::canonical_message(SolanaCluster::Devnet, &channel_id, 600_000, 11);
    let over_voucher = SignedChannelVoucher {
        channel_id: channel_id.clone(),
        payer_wallet: agent_wallet,
        cumulative_micros: 600_000,
        nonce: 11,
        signature_base58: agent_signer.sign_base58(&over_msg).unwrap(),
    };
    let over_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/channel-claim")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&over_voucher).unwrap()))
            .unwrap(),
    )
    .await;
    assert_eq!(over_res.status(), StatusCode::PAYMENT_REQUIRED);

    // 5) Route a live completion on sunroute/solana-coder-9b funded by the Payment Channel vouchers!
    let chat_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "sunroute/solana-coder-9b",
                    "max_tokens": 1000,
                    "messages": [{"role": "user", "content": "Build SPL Token-2022 TransferChecked ix"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(chat_res.status(), StatusCode::OK);
    assert_eq!(
        state
            .available_balance_micros("key_chan_agent")
            .await
            .unwrap(),
        250_000 - 103_000
    );
}

#[tokio::test]
async fn admin_api_token_locks_runtime_operator_key_endpoint_in_production() {
    let db = Database::open_in_memory().unwrap();
    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(brand, db, Router::new()));
    state.set_admin_token(Some("sr_prod_admin_secret_99".to_string()));
    let router = build_router(state);

    // 1) Anonymous caller cannot overwrite operator keys when ADMIN_API_TOKEN is set
    let unauth_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/admin/provider-keys")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "gemini_api_key": "hijack_key" })).unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(unauth_res.status(), StatusCode::UNAUTHORIZED);

    // 2) Authenticated operator passing x-admin-token succeeds
    let auth_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/admin/provider-keys")
            .header(header::CONTENT_TYPE, "application/json")
            .header("x-admin-token", "sr_prod_admin_secret_99")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "gemini_api_key": "AIzaRealOperatorKey" }))
                    .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(auth_res.status(), StatusCode::OK);
    let status_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(auth_res.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(status_json["admin_token_required"], true);
    assert_eq!(status_json["configured"]["gemini"], true);
}

#[tokio::test]
async fn studio_can_save_a_key_using_the_listed_provider_destination() {
    let db = Database::open_in_memory().unwrap();
    db.connection().execute(
        "INSERT INTO providers (id, name, endpoint_url, created_at)
         VALUES ('prov_studio', 'Studio provider', 'https://provider.test/v1', 0)",
        [],
    ).unwrap();
    let state = Arc::new(AppState::with_mock_upstream(
        get_brand_config_from_map(&HashMap::new()), db, Router::new(),
    ));
    state.set_admin_token(Some("test-operator".into()));
    let router = build_router(state.clone());
    let response = dispatch_request(&router, Request::get("/v1/providers/leaderboard")
        .body(Body::empty()).unwrap()).await;
    let listings: serde_json::Value =
        serde_json::from_slice(&to_bytes(response.into_body(), 65536).await.unwrap()).unwrap();
    let provider = &listings["providers"][0];
    assert_eq!(provider["endpoint_url"], "https://provider.test/v1");
    let response = dispatch_request(&router, Request::post("/v1/admin/provider-keys")
        .header(header::AUTHORIZATION, "Bearer test-operator")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::json!({
            "provider_id": provider["provider_id"],
            "endpoint_url": provider["endpoint_url"],
            "api_key": "test-upstream-key",
        }).to_string())).unwrap()).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(state.resolve_operator_key("prov_studio").as_deref(), Some("test-upstream-key"));
}
