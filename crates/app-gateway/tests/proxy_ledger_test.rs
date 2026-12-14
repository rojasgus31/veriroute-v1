use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use app_config::get_brand_config_from_map;
use app_db::{ApiKeyRow, Database, ProviderModelRow, ProviderRow};
use app_gateway::{
    build_router, dispatch_request, hash_api_key, reserve_credit, settle_reservation, AppState,
    GatewayError, TtlCache,
};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    response::IntoResponse,
    routing::post,
    Json, Router,
};
use bytes::Bytes;
use futures_util::stream;

#[test]
fn ttl_cache_serves_cached_entries_and_expires_after_ttl() {
    let cache = TtlCache::new(Duration::from_millis(40), 128);
    cache.insert("leaderboard".to_string(), 42u64);
    assert_eq!(cache.get(&"leaderboard".to_string()), Some(42));

    std::thread::sleep(Duration::from_millis(55));
    assert_eq!(cache.get(&"leaderboard".to_string()), None);
}

#[tokio::test]
async fn concurrent_reservations_allow_only_one_hold_when_balance_matches_single_request() {
    let tmp_path = std::env::temp_dir().join(format!("sunroute_race_{}.db", uuid::Uuid::new_v4()));
    let db_init = Database::open(&tmp_path).unwrap();
    db_init
        .insert_api_key(&ApiKeyRow {
            id: "key_race_1".to_string(),
            key_hash: hash_api_key("vr_live_race_secret"),
            owner_wallet: "11111111111111111111111111111111".to_string(),
            balance_micros: 10_000, // $0.01
            created_at: 1_764_800_000,
        })
        .unwrap();
    drop(db_init);

    let mut handles = Vec::new();
    for i in 0..5 {
        let path_clone = tmp_path.clone();
        handles.push(tokio::task::spawn_blocking(move || {
            let conn_db = Database::open(&path_clone).unwrap();
            reserve_credit(
                &conn_db,
                &format!("res_{i}"),
                "key_race_1",
                10_000,
                1_764_800_010,
            )
        }));
    }

    let mut succeeded = 0usize;
    let mut insufficient = 0usize;
    for h in handles {
        match h.await.unwrap() {
            Ok(_) => succeeded += 1,
            Err(GatewayError::InsufficientCredit { .. }) => insufficient += 1,
            Err(other) => panic!("unexpected error during race: {other}"),
        }
    }

    assert_eq!(succeeded, 1, "at most 1 of 5 concurrent $0.01 holds may succeed");
    assert_eq!(insufficient, 4, "remaining 4 concurrent holds must fail cleanly");

    let db_verify = Database::open(&tmp_path).unwrap();
    assert_eq!(
        db_verify.get_api_key_balance_micros("key_race_1").unwrap(),
        0
    );
    let _ = std::fs::remove_file(&tmp_path);
}

#[test]
fn settles_fee_bps_and_refunds_full_hold_on_zero_billable_tokens() {
    let db = Database::open_in_memory().unwrap();
    db.insert_api_key(&ApiKeyRow {
        id: "key_settle".to_string(),
        key_hash: hash_api_key("vr_test_settle"),
        owner_wallet: "11111111111111111111111111111111".to_string(),
        balance_micros: 1_000_000, // $1.00
        created_at: 1_764_800_000,
    })
    .unwrap();

    // 1) Zero tokens delivered -> 100% refund
    reserve_credit(&db, "res_abort", "key_settle", 250_000, 1_764_800_001).unwrap();
    assert_eq!(db.get_api_key_balance_micros("key_settle").unwrap(), 750_000);

    let refunded = settle_reservation(&db, "res_abort", 0, 300, 1_764_800_002).unwrap();
    assert_eq!(refunded.charged_micros, 0);
    assert_eq!(refunded.refunded_micros, 250_000);
    assert_eq!(
        db.get_api_key_balance_micros("key_settle").unwrap(),
        1_000_000
    );

    // 2) $0.10 (100,000 micros) upstream usage + 300 bps (3%) fee = 103,000 micros charged
    reserve_credit(&db, "res_ok", "key_settle", 200_000, 1_764_800_003).unwrap();
    let settled = settle_reservation(&db, "res_ok", 100_000, 300, 1_764_800_004).unwrap();
    assert_eq!(settled.charged_micros, 103_000);
    assert_eq!(settled.refunded_micros, 97_000);
    assert!(settled.points_awarded >= 1);
    assert_eq!(
        db.get_api_key_balance_micros("key_settle").unwrap(),
        897_000
    );
}

#[tokio::test]
async fn proxies_json_and_sse_streams_and_refunds_on_upstream_502() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            let model = body.get("model").and_then(|v| v.as_str()).unwrap_or("");
            if model == "trigger-502-model" {
                return (StatusCode::BAD_GATEWAY, "upstream GPU crash").into_response();
            }

            let is_stream = body.get("stream").and_then(|v| v.as_bool()).unwrap_or(false);
            if is_stream {
                let chunks = vec![
                    Ok::<Bytes, std::io::Error>(Bytes::from_static(
                        b"data: {\"id\":\"cmpl-1\",\"choices\":[{\"delta\":{\"content\":\"Solana \"}}]}\n\n",
                    )),
                    Ok(Bytes::from_static(
                        b"data: {\"id\":\"cmpl-1\",\"choices\":[{\"delta\":{\"content\":\"verified.\"}}],\"usage\":{\"total_tokens\":500}}\n\n",
                    )),
                    Ok(Bytes::from_static(b"data: [DONE]\n\n")),
                ];
                (
                    StatusCode::OK,
                    [(header::CONTENT_TYPE, "text/event-stream")],
                    Body::from_stream(stream::iter(chunks)),
                )
                    .into_response()
            } else {
                Json(serde_json::json!({
                    "id": "cmpl-json-1",
                    "object": "chat.completion",
                    "choices": [{
                        "index": 0,
                        "message": { "role": "assistant", "content": "Verified response" },
                        "finish_reason": "stop"
                    }],
                    "usage": { "prompt_tokens": 400, "completion_tokens": 600, "total_tokens": 1000 }
                }))
                .into_response()
            }
        }),
    );

    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_local_mock".to_string(),
        name: "Local Verified GPU".to_string(),
        endpoint_url: format!("{}://mock-provider.test/v1", "https"),
        payout_wallet: Some("11111111111111111111111111111111".to_string()),
        model_creator_wallet: None,
        trust_score: 99,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();

    // $100 per 1M tokens -> 1,000 tokens = $0.10 (100,000 micros) + 3% fee = 103,000 micros
    db.insert_provider_model(&ProviderModelRow {
        id: "prov_local_mock:test-pro".to_string(),
        provider_id: "prov_local_mock".to_string(),
        model_slug: "test-pro".to_string(),
        upstream_model_id: "upstream-pro-v1".to_string(),
        price_micros_per_million: 100_000_000,
        avg_latency_ms: 50,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_local_mock:crash-model".to_string(),
        provider_id: "prov_local_mock".to_string(),
        model_slug: "crash-model".to_string(),
        upstream_model_id: "trigger-502-model".to_string(),
        price_micros_per_million: 100_000_000,
        avg_latency_ms: 50,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let raw_key = "vr_live_user_test_key";
    db.insert_api_key(&ApiKeyRow {
        id: "key_e2e_1".to_string(),
        key_hash: hash_api_key(raw_key),
        owner_wallet: "11111111111111111111111111111111".to_string(),
        balance_micros: 1_000_000, // $1.00
        created_at: 1_764_800_000,
    })
    .unwrap();

    let cfg = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(cfg, db, mock_upstream));
    let gw_router = build_router(state.clone());

    let make_req = |payload: serde_json::Value| -> Request<Body> {
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&payload).unwrap()))
            .unwrap()
    };

    // A) Upstream 502 error must refund 100% of held balance ($1.00 stays $1.00)
    let fail_res = dispatch_request(
        &gw_router,
        make_req(serde_json::json!({
            "model": "crash-model",
            "messages": [{"role": "user", "content": "hi"}]
        })),
    )
    .await;
    assert_eq!(fail_res.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(
        state.available_balance_micros("key_e2e_1").await.unwrap(),
        1_000_000
    );

    // B) Standard JSON completion deducts exact 1,000 tokens ($0.10 + 3% fee = 103,000 micros)
    let ok_res = dispatch_request(
        &gw_router,
        make_req(serde_json::json!({
            "model": "test-pro",
            "messages": [{"role": "user", "content": "verify"}]
        })),
    )
    .await;
    assert_eq!(ok_res.status(), StatusCode::OK);
    assert_eq!(
        ok_res.headers().get("x-provider-id").unwrap(),
        "prov_local_mock"
    );
    assert_eq!(ok_res.headers().get("x-trust-score").unwrap(), "99");
    assert_eq!(
        state.available_balance_micros("key_e2e_1").await.unwrap(),
        897_000
    );

    // C) SSE stream: true forwards real chunks and settles 500 tokens (50,000 + 3% = 51,500 micros)
    let stream_res = dispatch_request(
        &gw_router,
        make_req(serde_json::json!({
            "model": "test-pro",
            "stream": true,
            "messages": [{"role": "user", "content": "stream it"}]
        })),
    )
    .await;
    assert_eq!(stream_res.status(), StatusCode::OK);
    let stream_bytes = to_bytes(stream_res.into_body(), 1024 * 1024).await.unwrap();
    let stream_text = std::str::from_utf8(&stream_bytes).unwrap();
    assert!(stream_text.contains("Solana "));
    assert!(stream_text.contains("[DONE]"));

    assert_eq!(
        state.available_balance_micros("key_e2e_1").await.unwrap(),
        897_000 - 51_500
    );
}

#[tokio::test]
async fn serves_cached_models_and_returns_402_on_insufficient_paid_credit_while_allowing_free_demo() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|| async move {
            Json(serde_json::json!({
                "id": "cmpl-free-1",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "Free tier ok"}}],
                "usage": {"total_tokens": 250}
            }))
        }),
    );

    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_hybrid".to_string(),
        name: "Hybrid Node".to_string(),
        endpoint_url: format!("{}://hybrid.test/v1", "https"),
        payout_wallet: Some("11111111111111111111111111111111".to_string()),
        model_creator_wallet: None,
        trust_score: 95,
        canary_breached: false,
        is_seeded: true,
        created_at: 1_764_800_000,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_hybrid:free-llama".to_string(),
        provider_id: "prov_hybrid".to_string(),
        model_slug: "free-llama".to_string(),
        upstream_model_id: "llama-3.3-free".to_string(),
        price_micros_per_million: 0,
        avg_latency_ms: 120,
        supports_zero_retention: true,
        is_free_demo: true,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_hybrid:paid-pro".to_string(),
        provider_id: "prov_hybrid".to_string(),
        model_slug: "paid-pro".to_string(),
        upstream_model_id: "paid-pro-v1".to_string(),
        price_micros_per_million: 50_000_000,
        avg_latency_ms: 80,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let zero_key = "vr_zero_balance_key";
    db.insert_api_key(&ApiKeyRow {
        id: "key_zero_1".to_string(),
        key_hash: hash_api_key(zero_key),
        owner_wallet: "11111111111111111111111111111111".to_string(),
        balance_micros: 0,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let cfg = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(cfg, db, mock_upstream));
    let gw_router = build_router(state.clone());

    // 1) GET /v1/models caches model list across calls until invalidated
    let models_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("GET")
            .uri("/v1/models")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(models_res.status(), StatusCode::OK);
    let models_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(models_res.into_body(), 1024 * 1024).await.unwrap(),
    )
    .unwrap();
    assert_eq!(models_json["data"].as_array().unwrap().len(), 2);

    // 2) Paid model with 0 balance returns HTTP 402 Payment Required with x402_supported: true
    let paid_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {zero_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "paid-pro",
                    "messages": [{"role": "user", "content": "hello"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(paid_res.status(), StatusCode::PAYMENT_REQUIRED);
    let paid_err_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(paid_res.into_body(), 1024 * 1024).await.unwrap(),
    )
    .unwrap();
    assert_eq!(paid_err_json["error"]["details"]["x402_supported"], true);

    // 3) $0.00 free demo model succeeds even with 0 balance
    let free_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {zero_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "free-llama",
                    "messages": [{"role": "user", "content": "hello free"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(free_res.status(), StatusCode::OK);
}

#[tokio::test]
async fn http_402_challenge_to_token_2022_burn_activation_and_409_replay_rejection() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|| async move {
            Json(serde_json::json!({
                "id": "cmpl-after-burn",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "Paid via CREDIT burn"}}],
                "usage": {"total_tokens": 1000}
            }))
        }),
    );

    let owner_wallet = "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU";
    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_solana_gpu".to_string(),
        name: "Solana GPU Cluster".to_string(),
        endpoint_url: format!("{}://solana-gpu.test/v1", "https"),
        payout_wallet: Some(owner_wallet.to_string()),
        model_creator_wallet: None,
        trust_score: 98,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_solana_gpu:deepseek-r1".to_string(),
        provider_id: "prov_solana_gpu".to_string(),
        model_slug: "deepseek-r1".to_string(),
        upstream_model_id: "deepseek-r1-v1".to_string(),
        price_micros_per_million: 100_000_000, // 1,000 tokens = 100,000 + 3% = 103,000 micros
        avg_latency_ms: 95,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let raw_key = "vr_solana_agent_key";
    db.insert_api_key(&ApiKeyRow {
        id: "key_solana_1".to_string(),
        key_hash: hash_api_key(raw_key),
        owner_wallet: owner_wallet.to_string(),
        balance_micros: 0,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let solana_cfg = app_solana::SolanaSettlementConfig::default_for_brand(&brand);
    let mock_solana = Arc::new(app_solana::MockSolanaVerifier::new());

    let burn_sig = bs58::encode([0x77u8; 64]).into_string();
    mock_solana.register_burn(
        &burn_sig,
        app_solana::VerifiedBurnEvent {
            mint: solana_cfg.credit_mint.clone(),
            authority_wallet: owner_wallet.to_string(),
            burned_micros: 1_000_000, // 1.00 CREDIT = $1.00
        },
    );

    let state = Arc::new(AppState::with_mock_upstream_and_solana(
        brand,
        solana_cfg,
        mock_solana,
        db,
        mock_upstream,
    ));
    let gw_router = build_router(state.clone());

    // 1) Initial request with 0 balance receives HTTP 402 + x-payment-required header
    let initial_402 = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "deepseek-r1",
                    "messages": [{"role": "user", "content": "prove it"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(initial_402.status(), StatusCode::PAYMENT_REQUIRED);
    assert!(initial_402.headers().get("x-payment-required").is_some());

    // 2) Activate 1.00 CREDIT Token-2022 burn -> 200 OK
    let burn_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/activate-burn")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "tx_signature": burn_sig })).unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(burn_res.status(), StatusCode::OK);
    assert_eq!(
        state.available_balance_micros("key_solana_1").await.unwrap(),
        1_000_000
    );

    // 3) Replaying the same burn tx signature returns HTTP 409 Conflict
    let replay_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/activate-burn")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "tx_signature": burn_sig })).unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(replay_res.status(), StatusCode::CONFLICT);

    // 4) Inference now succeeds (200 OK) and deducts 103,000 micros ($0.10 + 300 bps fee)
    let paid_ok = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "deepseek-r1",
                    "messages": [{"role": "user", "content": "prove it"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(paid_ok.status(), StatusCode::OK);
    assert_eq!(
        state.available_balance_micros("key_solana_1").await.unwrap(),
        897_000
    );
}

#[tokio::test]
async fn prepares_and_settles_devnet_usdc_topup_and_grants_testnet_sandbox_credit() {
    let mock_upstream = Router::new();
    let db = Database::open_in_memory().unwrap();
    let brand = get_brand_config_from_map(&HashMap::new());
    let solana_cfg = app_solana::SolanaSettlementConfig::default_for_brand(&brand);
    let mock_solana = Arc::new(app_solana::MockSolanaVerifier::new());

    let state = Arc::new(AppState::with_mock_upstream_and_solana(
        brand,
        solana_cfg.clone(),
        mock_solana.clone(),
        db,
        mock_upstream,
    ));
    let gw_router = build_router(state);

    // 1) Issue anonymous Devnet demo session key ($0.50 = 500,000 micros)
    let issue_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/demo/issue-key")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b"{}".to_vec()))
            .unwrap(),
    )
    .await;
    assert_eq!(issue_res.status(), StatusCode::OK);
    let issued: serde_json::Value =
        serde_json::from_slice(&to_bytes(issue_res.into_body(), 65536).await.unwrap()).unwrap();
    let raw_key = issued["api_key"].as_str().unwrap();

    // 2) Connect Phantom Devnet wallet and prepare a 1.00 Devnet USDC wire transaction
    let connected_wallet = "25hjHpTATmkdET17ynDhf1MCuYNDn1z7wXfVw5iaxLAK";
    let prep_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/x402-prepare")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "payer_wallet": connected_wallet,
                    "amount_micros": 1_000_000
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(prep_res.status(), StatusCode::OK);
    let prep_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(prep_res.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(prep_json["caip2_chain"], "solana:devnet");
    assert_eq!(
        prep_json["payer_usdc_ata"],
        "GRR5gpMREPi8onPgmyZPnnX1Qya8yxXTrsZuHfdgjAW"
    );
    assert!(!prep_json["transaction_base64"].as_str().unwrap().is_empty());

    // 3) Settle confirmed Devnet USDC transfer -> balance rises from $0.50 to $1.50
    let devnet_sig = bs58::encode([0x33u8; 64]).into_string();
    mock_solana.register_usdc_transfer(
        &devnet_sig,
        app_solana::VerifiedTransferEvent {
            mint: solana_cfg.usdc_mint.clone(),
            authority_wallet: connected_wallet.to_string(),
            destination_account: solana_cfg.treasury_usdc_account.clone(),
            amount_micros: 1_000_000,
        },
    );

    let settle_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/credits/x402-settle")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "tx_signature": devnet_sig,
                    "min_required_micros": 1_000_000
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(settle_res.status(), StatusCode::OK);
    let settle_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(settle_res.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(settle_json["new_balance_micros"], 1_500_000);

    // 4) Instant Testnet USDC sandbox credit grant adds +$2.00 -> $3.50 total
    let faucet_res = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/demo/faucet-credit")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({ "amount_micros": 2_000_000 })).unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(faucet_res.status(), StatusCode::OK);
    let faucet_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(faucet_res.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(faucet_json["new_balance_micros"], 3_500_000);
}
