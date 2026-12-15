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

#[tokio::test]
async fn provider_management_requires_the_separate_management_secret() {
    let upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            Json(serde_json::json!({
                "choices": [{"message": {"content": body["model"]}}],
                "usage": {"total_tokens": 2}
            }))
        }),
    );
    let state = Arc::new(AppState::with_mock_upstream(
        get_brand_config_from_map(&HashMap::new()), Database::open_in_memory().unwrap(), upstream,
    ));
    let router = build_router(state.clone());
    let issue = || Request::post("/v1/marketplace/sessions")
        .extension(axum::extract::ConnectInfo("192.0.2.2:1234".parse::<std::net::SocketAddr>().unwrap()))
        .body(Body::empty()).unwrap();
    let response = dispatch_request(&router, issue()).await;
    let session: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 4096).await.unwrap(),
    ).unwrap();
    let buyer = session["api_key"].as_str().unwrap();
    let request = |method: &str, path: &str, token: &str, body: serde_json::Value| {
        Request::builder().method(method).uri(path)
            .header(header::AUTHORIZATION, format!("Bearer {token}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string())).unwrap()
    };
    let registration = dispatch_request(&router, request(
        "POST", "/v1/marketplace/providers", buyer,
        serde_json::json!({"name": "Independent", "endpoint_url": "https://provider.test/v1"}),
    )).await;
    assert_eq!(registration.status(), StatusCode::CREATED);
    let provider: serde_json::Value = serde_json::from_slice(
        &to_bytes(registration.into_body(), 4096).await.unwrap(),
    ).unwrap();
    let id = provider["provider_id"].as_str().unwrap();
    let secret = provider["management_key"].as_str().unwrap();
    let response = dispatch_request(
        &router,
        Request::get("/v1/providers/leaderboard").body(Body::empty()).unwrap(),
    ).await;
    let leaderboard: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 4096).await.unwrap(),
    ).unwrap();
    assert_eq!(leaderboard["providers"][0]["marketplace_managed"], true);
    let path = format!("/v1/marketplace/providers/{id}/models/helper");
    let listing = serde_json::json!({"upstream_model_id": "helper-v1", "enabled": true});
    assert_eq!(dispatch_request(&router, request("PUT", &path, buyer, listing.clone())).await.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(dispatch_request(&router, request("PUT", &path, secret, listing)).await.status(), StatusCode::NO_CONTENT);
    let second = format!("/v1/marketplace/providers/{id}/models/second");
    assert_eq!(dispatch_request(&router, request("PUT", &second, secret,
        serde_json::json!({"upstream_model_id": "helper-v2", "enabled": true}),
    )).await.status(), StatusCode::NO_CONTENT);
    assert_eq!(dispatch_request(&router, request("PUT", &second, secret,
        serde_json::json!({"upstream_model_id": "replacement", "enabled": true}),
    )).await.status(), StatusCode::BAD_REQUEST);
    {
        let db = state.db_mutex().lock().await;
        db.connection().execute(
            "INSERT INTO canary_runs (id, provider_id, model_slug, canary_token, fingerprint_passed,
              latency_ms, attestation_signature, triggered_ip, triggered_user_agent, created_at)
             VALUES ('test-audit', ?1, 'second', 'test-private-token', 1, 70, 'test-signature',
                     '192.0.2.25', 'private-caller', 0)",
            [id],
        ).unwrap();
    }
    for path in ["/v1/audits".to_string(), format!("/v1/marketplace/providers/{id}/evidence")] {
        let response = dispatch_request(&router, Request::get(&path).body(Body::empty()).unwrap()).await;
        let body = to_bytes(response.into_body(), 4096).await.unwrap();
        let text = std::str::from_utf8(&body).unwrap();
        assert!(!text.contains("test-private-token"));
        assert!(!text.contains("192.0.2.25"));
        assert!(!text.contains("private-caller"));
        assert_eq!(text.contains("test-audit"), path.ends_with("/evidence"));
    }
    assert_eq!(dispatch_request(&router, request("PUT", &path, secret,
        serde_json::json!({"upstream_model_id": "helper-v1", "enabled": false}),
    )).await.status(), StatusCode::NO_CONTENT);
    let response = dispatch_request(&router, Request::get("/v1/marketplace/models").body(Body::empty()).unwrap()).await;
    let models: serde_json::Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(models["data"].as_array().unwrap().len(), 1);
    assert_eq!(models["data"][0]["model_slug"], "second");

    let response = dispatch_request(&router, issue()).await;
    let another_session: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 4096).await.unwrap(),
    ).unwrap();
    let other_buyer = another_session["api_key"].as_str().unwrap();
    let other_provider = dispatch_request(&router, request(
        "POST", "/v1/marketplace/providers", other_buyer,
        serde_json::json!({"name": "Other independent", "endpoint_url": "https://other.test/v1"}),
    )).await;
    assert_eq!(other_provider.status(), StatusCode::CREATED);
    let other: serde_json::Value = serde_json::from_slice(
        &to_bytes(other_provider.into_body(), 4096).await.unwrap(),
    ).unwrap();
    let other_id = other["provider_id"].as_str().unwrap();
    let other_secret = other["management_key"].as_str().unwrap();
    let listing = serde_json::json!({"upstream_model_id": "another-model-v2", "enabled": true});
    let other_path = format!("/v1/marketplace/providers/{other_id}/models/second");
    assert_eq!(dispatch_request(&router, request("PUT", &other_path, secret, listing.clone())).await.status(),
        StatusCode::UNAUTHORIZED);
    assert_eq!(dispatch_request(&router, request("PUT", &other_path, other_secret, listing)).await.status(),
        StatusCode::NO_CONTENT);
    for (provider_id, upstream_id) in [(id, "helper-v2"), (other_id, "another-model-v2")] {
        let response = dispatch_request(&router, request(
            "POST", "/v1/marketplace/chat/completions", buyer,
            serde_json::json!({"model": format!("{provider_id}:second"), "messages": [{"role": "user", "content": "hello"}]}),
        )).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()["x-provider-id"], provider_id);
        let received: serde_json::Value = serde_json::from_slice(
            &to_bytes(response.into_body(), 4096).await.unwrap(),
        ).unwrap();
        assert_eq!(received["choices"][0]["message"]["content"], upstream_id);
    }
    let response = dispatch_request(&router, request(
        "GET", "/v1/marketplace/requests", other_buyer, serde_json::Value::Null,
    )).await;
    let history: serde_json::Value = serde_json::from_slice(&to_bytes(response.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(history["data"], serde_json::json!([]));
}

#[tokio::test]
async fn marketplace_transport_rejects_non_public_destinations_before_connecting() {
    use app_gateway::{ReqwestUpstream, UpstreamTransport};

    let transport = ReqwestUpstream::new();
    for endpoint in ["https://127.0.0.1:1/v1", "https://[::ffff:127.0.0.1]:1/v1"] {
        let result = transport
            .send_marketplace_completion("test", endpoint, &serde_json::json!({}), false)
            .await;
        assert!(matches!(result, Err(error) if error.contains("public HTTPS")), "{endpoint}");
    }
}

#[tokio::test]
async fn walletless_marketplace_sessions_are_rate_limited_and_cannot_use_legacy_chat() {
    let state = Arc::new(AppState::with_mock_upstream(
        get_brand_config_from_map(&HashMap::new()), Database::open_in_memory().unwrap(), Router::new(),
    ));
    let router = build_router(state);
    let issue = || Request::post("/v1/marketplace/sessions")
        .extension(axum::extract::ConnectInfo("192.0.2.1:1234".parse::<std::net::SocketAddr>().unwrap()))
        .body(Body::empty()).unwrap();
    let first = dispatch_request(&router, issue()).await;
    assert_eq!(first.status(), StatusCode::CREATED);
    let body = to_bytes(first.into_body(), 4096).await.unwrap();
    let session: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let bearer = session["api_key"].as_str().unwrap();
    let legacy = Request::post("/v1/chat/completions")
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"model":"anything"}"#)).unwrap();
    assert_eq!(dispatch_request(&router, legacy).await.status(), StatusCode::UNAUTHORIZED);
    for _ in 1..10 {
        assert_eq!(dispatch_request(&router, issue()).await.status(), StatusCode::CREATED);
    }
    assert_eq!(dispatch_request(&router, issue()).await.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn marketplace_request_quota_survives_router_restart_and_expiry_blocks_access() {
    let path = std::env::temp_dir().join(format!("marketplace-quota-{}.db", uuid::Uuid::new_v4()));
    let build = || {
        let db = Database::open(&path).unwrap();
        build_router(Arc::new(AppState::with_mock_upstream(
            get_brand_config_from_map(&HashMap::new()), db, Router::new(),
        )))
    };
    let router = build();
    let response = dispatch_request(&router, Request::post("/v1/marketplace/sessions")
        .extension(axum::extract::ConnectInfo("192.0.2.3:1234".parse::<std::net::SocketAddr>().unwrap()))
        .body(Body::empty()).unwrap()).await;
    assert_eq!(response.status(), StatusCode::CREATED);
    let session: serde_json::Value = serde_json::from_slice(
        &to_bytes(response.into_body(), 4096).await.unwrap(),
    ).unwrap();
    let bearer = session["api_key"].as_str().unwrap();
    let completion = || Request::post("/v1/marketplace/chat/completions")
        .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"model":"missing","messages":[{"role":"user","content":"hi"}]}"#)).unwrap();
    for _ in 0..30 {
        assert_eq!(dispatch_request(&router, completion()).await.status(), StatusCode::SERVICE_UNAVAILABLE);
    }
    drop(router);
    let router = build();
    assert_eq!(dispatch_request(&router, completion()).await.status(), StatusCode::TOO_MANY_REQUESTS);
    let db = Database::open(&path).unwrap();
    db.connection().execute("UPDATE marketplace_sessions SET issued_at = 0", []).unwrap();
    assert_eq!(dispatch_request(&router, completion()).await.status(), StatusCode::UNAUTHORIZED);
    drop(db);
    drop(router);
    std::fs::remove_file(path).unwrap();
}

#[tokio::test]
async fn marketplace_only_dispatches_enabled_keyless_free_listings() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let db = Database::open_in_memory().unwrap();
    db.connection().execute_batch(
        "INSERT INTO providers (id, name, endpoint_url, created_at)
         VALUES ('independent', 'Independent', 'https://provider.test/v1', 0);
         INSERT INTO provider_models (id, provider_id, model_slug, upstream_model_id, price_micros_per_million)
         VALUES ('independent:free', 'independent', 'free', 'upstream-free', 0),
                ('independent:paid', 'independent', 'paid', 'upstream-paid', 150),
                ('independent:unknown', 'independent', 'unknown', 'upstream-unknown', 0),
                ('independent:keyed', 'independent', 'keyed', 'upstream-keyed', 0),
                ('independent:busy', 'independent', 'busy', 'upstream-busy', 0),
                ('independent:broken', 'independent', 'broken', 'upstream-broken', 0);
         INSERT INTO marketplace_listings (model_id, price_basis, enabled)
         VALUES ('independent:free', 'provider_declared_free', 1),
                ('independent:paid', 'provider_declared_free', 1),
                ('independent:keyed', 'verified_free', 1),
                ('independent:busy', 'provider_declared_free', 0),
                ('independent:broken', 'provider_declared_free', 0);",
    ).unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    let upstream_calls = Arc::clone(&calls);
    let upstream = Router::new().route("/v1/chat/completions", post(move |headers: axum::http::HeaderMap, Json(body): Json<serde_json::Value>| {
        async move {
            assert!(!headers.contains_key(header::AUTHORIZATION));
            upstream_calls.fetch_add(1, Ordering::Relaxed);
            if body["model"] == "upstream-busy" {
                (StatusCode::TOO_MANY_REQUESTS, "provider exhausted").into_response()
            } else if body["stream"] == true {
                let text = "data: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n";
                let end = if body["model"] == "upstream-broken" { "" } else { "data: [DONE]\n\n" };
                ([(header::CONTENT_TYPE, "text/event-stream")], format!("{text}{end}")).into_response()
            } else if body["model"] == "upstream-broken" {
                Json(serde_json::json!({"choices": []})).into_response()
            } else {
                Json(serde_json::json!({"choices": [{"message": {"content": "ok"}}]})).into_response()
            }
        }
    }));
    let state = Arc::new(AppState::with_mock_upstream(
        get_brand_config_from_map(&HashMap::new()), db, upstream,
    ));
    state.set_operator_key("UPSTREAM_API_KEY", "");
    let router = build_router(state.clone());
    let issue = Request::post("/v1/marketplace/sessions")
        .extension(axum::extract::ConnectInfo("192.0.2.1:1234".parse::<std::net::SocketAddr>().unwrap()))
        .body(Body::empty()).unwrap();
    let issued = dispatch_request(&router, issue).await;
    assert_eq!(issued.status(), StatusCode::CREATED);
    let issued_body = to_bytes(issued.into_body(), 4096).await.unwrap();
    let session: serde_json::Value = serde_json::from_slice(&issued_body).unwrap();
    let bearer = session["api_key"].as_str().unwrap();
    let discover = || Request::get("/v1/marketplace/models").body(Body::empty()).unwrap();
    let response = dispatch_request(&router, discover()).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    let listings: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(listings["data"].as_array().unwrap().len(), 1);
    assert_eq!(listings["data"][0]["id"], "independent:free");
    assert_eq!(listings["data"][0]["price_basis"], "provider_declared_free");
    let request = |listing: &str, stream: bool| {
        Request::post("/v1/marketplace/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::json!({
                "model": listing, "stream": stream, "messages": [{"role": "user", "content": "hi"}]
            }).to_string()))
            .unwrap()
    };
    let response = dispatch_request(&router, request("independent:free", false)).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()["x-charged-micros"], "0");
    let history = |key: &str| Request::get("/v1/marketplace/requests")
        .header(header::AUTHORIZATION, format!("Bearer {key}"))
        .body(Body::empty()).unwrap();
    let response = dispatch_request(&router, history(bearer)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let response_body = to_bytes(response.into_body(), 4096).await.unwrap();
    let records: serde_json::Value = serde_json::from_slice(&response_body).unwrap();
    assert_eq!(records["data"][0]["outcome"], "completed");
    assert_eq!(records["data"][0]["provider_id"], "independent");
    assert_eq!(records["data"][0]["charged_micros"], 0);
    assert!(records["data"][0].get("prompt").is_none());
    assert_eq!(dispatch_request(&router, history("other-key")).await.status(), StatusCode::UNAUTHORIZED);
    for stream in [false, true] {
        for listing in ["independent:paid", "independent:unknown", "independent:keyed", "independent:busy"] {
            assert_ne!(dispatch_request(&router, request(listing, stream)).await.status(), StatusCode::OK);
        }
    }
    state.set_provider_key("independent", "operator-secret");
    assert_ne!(dispatch_request(&router, request("independent:free", false)).await.status(), StatusCode::OK);
    state.set_provider_key("independent", "");
    state.set_operator_key("UPSTREAM_API_KEY", "fallback-secret");
    assert_ne!(dispatch_request(&router, request("independent:free", true)).await.status(), StatusCode::OK);
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    state.set_operator_key("UPSTREAM_API_KEY", "");
    {
        let db = state.db_mutex().lock().await;
        db.connection().execute(
            "UPDATE marketplace_listings SET enabled = 1 WHERE model_id = 'independent:busy'", [],
        ).unwrap();
    }
    assert_eq!(dispatch_request(&router, request("independent:busy", false)).await.status(), StatusCode::TOO_MANY_REQUESTS);
    let busy_history = dispatch_request(&router, history(bearer)).await;
    let records: serde_json::Value = serde_json::from_slice(
        &to_bytes(busy_history.into_body(), 4096).await.unwrap(),
    ).unwrap();
    assert_eq!(records["data"][0]["outcome"], "upstream_rate_limited");
    assert_eq!(records["data"][0]["charged_micros"], 0);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    {
        let db = state.db_mutex().lock().await;
        db.connection().execute(
            "UPDATE marketplace_listings SET enabled = 1 WHERE model_id = 'independent:broken'", [],
        ).unwrap();
    }
    assert_eq!(dispatch_request(&router, request("independent:broken", false)).await.status(), StatusCode::BAD_GATEWAY);
    let streamed = dispatch_request(&router, request("independent:free", true)).await;
    assert_eq!(streamed.status(), StatusCode::OK);
    assert!(to_bytes(streamed.into_body(), 4096).await.unwrap().ends_with(b"data: [DONE]\n\n"));
    let truncated = dispatch_request(&router, request("independent:broken", true)).await;
    assert!(to_bytes(truncated.into_body(), 4096).await.is_err());
    let history_response = dispatch_request(&router, history(bearer)).await;
    let records: serde_json::Value = serde_json::from_slice(
        &to_bytes(history_response.into_body(), 4096).await.unwrap(),
    ).unwrap();
    assert_eq!(records["data"][0]["outcome"], "invalid_response");
    assert_eq!(records["data"][1]["outcome"], "completed");
    let db = state.db_mutex().lock().await;
    let reservations: i64 = db.connection().query_row(
        "SELECT count(*) FROM credit_reservations", [], |row| row.get(0),
    ).unwrap();
    assert_eq!(reservations, 0);
}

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

mod marketplace_receipts {
    use super::*;
    use app_solana::{verify_receipt, PrivacyLevel, ReceiptSource, SignedReceipt};

    const WALLET: &str = "6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg";

    fn now() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64
    }

    async fn fixture() -> (Router, Arc<AppState>, String) {
        let db = Database::open_in_memory().unwrap();
        db.connection()
            .execute_batch(
                "INSERT INTO providers (id, name, endpoint_url, created_at)
                 VALUES ('independent', 'Independent', 'https://provider.test/v1', 0);
                 INSERT INTO provider_models (id, provider_id, model_slug, upstream_model_id, price_micros_per_million)
                 VALUES ('independent:free', 'independent', 'free', 'upstream-free', 0);
                 INSERT INTO marketplace_listings (model_id, price_basis, enabled)
                 VALUES ('independent:free', 'provider_declared_free', 1);",
            )
            .unwrap();
        let upstream = Router::new().route(
            "/v1/chat/completions",
            post(|Json(body): Json<serde_json::Value>| async move {
                if body["stream"] == true {
                    let sse = "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\ndata: [DONE]\n\n";
                    return ([(header::CONTENT_TYPE, "text/event-stream")], sse).into_response();
                }
                Json(serde_json::json!({
                    "id": "gen-m1", "model": "upstream-free",
                    "usage": {"prompt_tokens": 3, "completion_tokens": 4},
                    "choices": [{"message": {"content": "ok"}}]
                }))
                .into_response()
            }),
        );
        let state = Arc::new(AppState::with_mock_upstream(
            get_brand_config_from_map(&HashMap::new()),
            db,
            upstream,
        ));
        let router = build_router(state.clone());
        let issued = dispatch_request(
            &router,
            Request::post("/v1/marketplace/sessions")
                .extension(axum::extract::ConnectInfo(
                    "192.0.2.40:1234".parse::<std::net::SocketAddr>().unwrap(),
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        let session: serde_json::Value =
            serde_json::from_slice(&to_bytes(issued.into_body(), 4096).await.unwrap()).unwrap();
        let bearer = session["api_key"].as_str().unwrap().to_string();
        (router, state, bearer)
    }

    async fn ask(router: &Router, bearer: &str, stream: bool) -> (StatusCode, Vec<u8>) {
        let response = dispatch_request(
            router,
            Request::post("/v1/marketplace/chat/completions")
                .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "model": "independent:free", "stream": stream, "wallet": WALLET,
                        "messages": [{"role": "user", "content": "PROMPT-TEXT"}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await;
        let status = response.status();
        (status, to_bytes(response.into_body(), 1 << 20).await.unwrap().to_vec())
    }

    async fn add_canary(state: &AppState, id: &str, age_secs: i64, triggered: bool) {
        let db = state.db_mutex().lock().await;
        db.connection()
            .execute(
                "INSERT INTO canary_runs (id, provider_id, model_slug, canary_token, fingerprint_passed,
                    canary_triggered, attestation_signature, latency_ms, created_at)
                 VALUES (?1, 'independent', 'free', ?2, 1, ?3, 'sig', 50, ?4)",
                rusqlite::params![id, format!("tok_{id}"), triggered, now() - age_secs],
            )
            .unwrap();
    }

    fn receipt_of(body: &[u8]) -> SignedReceipt {
        let value: serde_json::Value = serde_json::from_slice(body).unwrap();
        serde_json::from_value(value["signed_receipt"]["receipt"].clone()).unwrap()
    }

    #[tokio::test]
    async fn marketplace_reply_includes_a_verifiable_receipt() {
        let (router, _state, bearer) = fixture().await;
        let (status, body) = ask(&router, &bearer, false).await;
        assert_eq!(status, StatusCode::OK);
        let receipt = receipt_of(&body);
        verify_receipt(&receipt).unwrap();
        let payload = &receipt.payload;
        assert_eq!(payload.source, ReceiptSource::MarketplaceDeclared);
        assert_eq!(payload.requested_model, "independent:free");
        assert_eq!(payload.generation_id.as_deref(), Some("gen-m1"));
        assert_eq!(payload.prompt_tokens, Some(3));
        assert_eq!(payload.wallet.as_deref(), Some(WALLET));
        assert!(!String::from_utf8_lossy(&body).contains("PROMPT-TEXT"));
        let value: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(value["choices"][0]["message"]["content"], "ok", "the reply is unchanged");
    }

    #[tokio::test]
    async fn marketplace_receipt_verifies_through_the_http_route() {
        let (router, _state, bearer) = fixture().await;
        let (status, body) = ask(&router, &bearer, false).await;
        assert_eq!(status, StatusCode::OK);
        let reply: serde_json::Value = serde_json::from_slice(&body).unwrap();
        let response = dispatch_request(
            &router,
            Request::post("/v1/receipts/verify")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({ "receipt": reply["signed_receipt"]["receipt"] })
                        .to_string(),
                ))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::OK);
        let verdict: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 1 << 20).await.unwrap())
                .unwrap();
        let checks = &verdict["checks"];
        assert_eq!(checks["digest"], true, "{verdict}");
        assert_eq!(checks["signature"], true, "{verdict}");
        assert_eq!(checks["issuer"]["is_this_gateway"], true, "{verdict}");
        assert_eq!(checks["anchor"]["state"], "not_anchored", "{verdict}");
    }

    #[tokio::test]
    async fn recent_clean_canary_gives_canary_checked() {
        let (router, state, bearer) = fixture().await;
        add_canary(&state, "clean", 3600, false).await;
        let (_, body) = ask(&router, &bearer, false).await;
        let privacy = receipt_of(&body).payload.privacy;
        assert_eq!(privacy.level, PrivacyLevel::CanaryChecked);
        assert!(privacy.facts.canary_checked_at.is_some());
    }

    #[tokio::test]
    async fn stale_or_triggered_canary_gives_unverified() {
        let (router, state, bearer) = fixture().await;
        let (_, none) = ask(&router, &bearer, false).await;
        assert_eq!(receipt_of(&none).payload.privacy.level, PrivacyLevel::Unverified);
        add_canary(&state, "stale", 25 * 3600, false).await;
        let (_, stale) = ask(&router, &bearer, false).await;
        assert_eq!(receipt_of(&stale).payload.privacy.level, PrivacyLevel::Unverified);
        add_canary(&state, "triggered", 3600, true).await;
        let (_, triggered) = ask(&router, &bearer, false).await;
        assert_eq!(receipt_of(&triggered).payload.privacy.level, PrivacyLevel::Unverified);
    }

    #[tokio::test]
    async fn streaming_marketplace_reply_has_no_receipt() {
        let (router, _state, bearer) = fixture().await;
        let (status, body) = ask(&router, &bearer, true).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!String::from_utf8_lossy(&body).contains("signed_receipt"));
    }

    #[tokio::test]
    async fn invalid_wallet_is_rejected_before_the_model_is_called() {
        let (router, _state, bearer) = fixture().await;
        let response = dispatch_request(
            &router,
            Request::post("/v1/marketplace/chat/completions")
                .header(header::AUTHORIZATION, format!("Bearer {bearer}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    serde_json::json!({
                        "model": "independent:free", "wallet": "garbage",
                        "messages": [{"role": "user", "content": "hi"}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await;
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
    }
}

#[tokio::test]
async fn gateway_chat_preserves_429_status_and_rejects_http_200_inbody_openrouter_errors_with_full_refund() {
    let mock_upstream = Router::new().route(
        "/api/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            let model = body.get("model").and_then(|v| v.as_str()).unwrap_or("");
            if model == "z-ai/glm-5.3:free" {
                return (
                    StatusCode::TOO_MANY_REQUESTS,
                    Json(serde_json::json!({
                        "error": {
                            "code": 429,
                            "message": "Provider returned error",
                            "metadata": {"raw": "z-ai/glm-5.3:free is temporarily rate-limited upstream."}
                        }
                    })),
                )
                    .into_response();
            }
            // OpenRouter HTTP 200 OK mid-flight provider error body (no `choices` array!)
            (
                StatusCode::OK,
                Json(serde_json::json!({
                    "error": {
                        "code": 429,
                        "message": "Provider overloaded after accepting stream"
                    }
                })),
            )
                .into_response()
        }),
    );

    let db = Database::open_in_memory().unwrap();
    let cfg = get_brand_config_from_map(&HashMap::new());
    app_providers::seed_database(&db, &cfg).unwrap();
    let raw_key = "vr_gateway_or_test_key";
    db.insert_api_key(&ApiKeyRow {
        id: "key_or_gw_1".to_string(),
        key_hash: hash_api_key(raw_key),
        owner_wallet: "11111111111111111111111111111111".to_string(),
        balance_micros: 500_000,
        created_at: 1_764_800_000,
    })
    .unwrap();

    let state = Arc::new(AppState::with_mock_upstream(cfg, db, mock_upstream));
    state.set_provider_key("seed_openrouter_free", "sk-or-v1-gateway-test");
    let gw_router = build_router(state.clone());

    // 1) HTTP 429 from OpenRouter must surface as 429 Too Many Requests (not 502 Bad Gateway!)
    let res_429 = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "glm-5.3-free",
                    "messages": [{"role": "user", "content": "hello"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(res_429.status(), StatusCode::TOO_MANY_REQUESTS);

    // 2) HTTP 200 OK with `{"error": {"code": 429, ...}}` must NOT return 200 OK "(empty response)"
    let res_inbody = dispatch_request(
        &gw_router,
        Request::builder()
            .method("POST")
            .uri("/v1/chat/completions")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "model": "gemma-4-31b-free",
                    "messages": [{"role": "user", "content": "hello"}]
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(res_inbody.status(), StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        state.available_balance_micros("key_or_gw_1").await.unwrap(),
        500_000
    );
}
