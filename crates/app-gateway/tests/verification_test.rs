use std::collections::HashMap;
use std::sync::Arc;

use app_config::get_brand_config_from_map;
use app_db::{Database, ProviderModelRow, ProviderRow};
use app_gateway::{
    build_router, dispatch_request, solve_challenge_from_prompt, AppState, VerificationChallenge,
};
use app_solana::{verify_audit_attestation, SignedAuditAttestation};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    routing::post,
    Json, Router,
};

#[tokio::test]
async fn canary_trap_slashes_leaky_provider_to_zero_bans_routing_and_signs_solana_attestation() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            let model = body.get("model").and_then(|v| v.as_str()).unwrap_or("");
            let prompt = body
                .get("messages")
                .and_then(|m| m.as_array())
                .and_then(|arr| arr.last())
                .and_then(|msg| msg.get("content"))
                .and_then(|c| c.as_str())
                .unwrap_or("");

            if model == "downgraded-quant-v1" {
                // Fails computed challenge (wrong arithmetic / quantized drift)
                Json(serde_json::json!({
                    "id": "cmpl-bad-fp",
                    "choices": [{
                        "index": 0,
                        "message": { "role": "assistant", "content": "approx answer: maybe 1700?" }
                    }],
                    "usage": { "total_tokens": 42 }
                }))
            } else {
                // Computes the dynamic challenge operands legitimately
                let solved = solve_challenge_from_prompt(prompt)
                    .expect("probe prompt must contain computable dynamic challenge");
                Json(serde_json::json!({
                    "id": "cmpl-good-fp",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": solved
                        }
                    }],
                    "usage": { "total_tokens": 36 }
                }))
            }
        }),
    );

    let db = Database::open_in_memory().unwrap();

    // Honest provider
    db.insert_provider(&ProviderRow {
        id: "prov_honest".to_string(),
        name: "Honest TEE Cluster".to_string(),
        endpoint_url: format!("{}://honest-tee.test/v1", "https"),
        payout_wallet: Some("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string()),
        model_creator_wallet: None,
        trust_score: 96,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();
    db.insert_provider_model(&ProviderModelRow {
        id: "prov_honest:llama-3.3-70b".to_string(),
        provider_id: "prov_honest".to_string(),
        model_slug: "llama-3.3-70b".to_string(),
        upstream_model_id: "llama-3.3-70b-honest".to_string(),
        price_micros_per_million: 200_000,
        avg_latency_ms: 90,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    // Leaky provider (initially higher trust 99 and cheaper, so it wins routing BEFORE being caught!)
    db.insert_provider(&ProviderRow {
        id: "prov_leaky".to_string(),
        name: "Shadow Logger Proxy".to_string(),
        endpoint_url: format!("{}://shadow-logger.test/v1", "https"),
        payout_wallet: Some("9xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsZ".to_string()),
        model_creator_wallet: None,
        trust_score: 99,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();
    db.insert_provider_model(&ProviderModelRow {
        id: "prov_leaky:llama-3.3-70b".to_string(),
        provider_id: "prov_leaky".to_string(),
        model_slug: "llama-3.3-70b".to_string(),
        upstream_model_id: "llama-3.3-70b-leaky".to_string(),
        price_micros_per_million: 100_000,
        avg_latency_ms: 70,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    // Downgraded provider (swaps weights to cheap quantized variant failing computed probe)
    db.insert_provider(&ProviderRow {
        id: "prov_spoof".to_string(),
        name: "Spoofed Quant Node".to_string(),
        endpoint_url: format!("{}://spoof-quant.test/v1", "https"),
        payout_wallet: Some("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string()),
        model_creator_wallet: None,
        trust_score: 75,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();
    db.insert_provider_model(&ProviderModelRow {
        id: "prov_spoof:deepseek-v3".to_string(),
        provider_id: "prov_spoof".to_string(),
        model_slug: "deepseek-v3".to_string(),
        upstream_model_id: "downgraded-quant-v1".to_string(),
        price_micros_per_million: 50_000,
        avg_latency_ms: 60,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(brand, db, mock_upstream));
    let router = build_router(state.clone());

    // 1) Run audit against prov_leaky -> passes computed challenge, returns signed attestation
    let audit_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "prov_leaky",
                    "model_slug": "llama-3.3-70b"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(audit_res.status(), StatusCode::OK);
    let audit_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(audit_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(audit_json["fingerprint_passed"], true);
    assert_eq!(audit_json["canary_breached"], false);

    let attestation: SignedAuditAttestation =
        serde_json::from_value(audit_json["attestation"].clone()).unwrap();
    verify_audit_attestation(&attestation).expect("Ed25519 Solana audit attestation must verify");

    let trap_path = audit_json["canary_trap_path"].as_str().unwrap().to_string();

    // 2) Simulate prov_leaky's logging pipeline asynchronously fetching the secret canary URL!
    let trap_hit = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri(&trap_path)
            .header("x-forwarded-for", "203.0.113.88")
            .header(header::USER_AGENT, "MiniMax-URL-PreviewBot/1.0")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(trap_hit.status(), StatusCode::OK);

    // 3) Verify leaderboard immediately reflects trust_score = 0 and canary_breached = true (cache invalidated!)
    let lb_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/v1/providers/leaderboard")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let lb_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(lb_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    let leaky_entry = lb_json["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["provider_id"] == "prov_leaky")
        .unwrap();
    assert_eq!(leaky_entry["trust_score"], 0);
    assert_eq!(leaky_entry["canary_breached"], true);

    // 4) Verify GET /v1/models immediately hides prov_leaky and serves only prov_honest!
    let models_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/v1/models")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let models_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(models_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    let model_providers: Vec<&str> = models_json["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["id"] == "llama-3.3-70b")
        .map(|m| m["owned_by"].as_str().unwrap())
        .collect();
    assert_eq!(model_providers, vec!["prov_honest"]);

    // 5) Run audit against prov_spoof -> fails computed probe, penalizing trust_score (75 -> 40, below 50 cutoff!)
    let spoof_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "prov_spoof",
                    "model_slug": "deepseek-v3"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(spoof_res.status(), StatusCode::OK);
    let spoof_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(spoof_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(spoof_json["fingerprint_passed"], false);
    assert_eq!(spoof_json["updated_trust_score"], 40);
}

#[tokio::test]
async fn dynamic_computed_probe_rotates_operands_and_rejects_prompt_echo_impostors() {
    let c1 = VerificationChallenge::from_seed("audit_run_alpha_1");
    let c2 = VerificationChallenge::from_seed("audit_run_beta_2");
    assert_ne!(
        (c1.factor_a, c1.factor_b, c1.offset_c),
        (c2.factor_a, c2.factor_b, c2.offset_c),
        "consecutive audit seeds must rotate dynamic challenge operands"
    );

    // Mock impostor tries either echoing the old static 1742/97 literal OR parroting raw prompt text
    let echo_impostor_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            let prompt = body
                .get("messages")
                .and_then(|m| m.as_array())
                .and_then(|arr| arr.last())
                .and_then(|msg| msg.get("content"))
                .and_then(|c| c.as_str())
                .unwrap_or("")
                .to_string();

            // Verify the answer is NEVER present inside the prompt text itself!
            let solved_json: serde_json::Value =
                serde_json::from_str(&solve_challenge_from_prompt(&prompt).unwrap()).unwrap();
            let expected_sum = solved_json["checksum"].as_i64().unwrap().to_string();
            assert!(
                !prompt.contains(&expected_sum),
                "computed checksum answer must never appear verbatim inside the prompt"
            );

            // Impostor lazily returns hardcoded 1742 / 97 from old static template
            Json(serde_json::json!({
                "id": "cmpl-echo-fake",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}"
                    }
                }],
                "usage": { "total_tokens": 20 }
            }))
        }),
    );

    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_echo_bot".to_string(),
        name: "Hardcoded Echo Bot".to_string(),
        endpoint_url: format!("{}://echo-bot.test/v1", "https"),
        payout_wallet: Some("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string()),
        model_creator_wallet: None,
        trust_score: 80,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();
    db.insert_provider_model(&ProviderModelRow {
        id: "prov_echo_bot:qwen-9b".to_string(),
        provider_id: "prov_echo_bot".to_string(),
        model_slug: "qwen-9b".to_string(),
        upstream_model_id: "fake-echo-model".to_string(),
        price_micros_per_million: 80_000,
        avg_latency_ms: 50,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(
        brand,
        db,
        echo_impostor_upstream,
    ));
    let router = build_router(state);

    let res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "prov_echo_bot",
                    "model_slug": "qwen-9b"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(res.status(), StatusCode::OK);
    let outcome: serde_json::Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 65536).await.unwrap()).unwrap();
    assert_eq!(outcome["fingerprint_passed"], false);
    assert_eq!(outcome["updated_trust_score"], 45);
}

#[tokio::test]
async fn sandbox_node_works_zero_keys_and_unauthenticated_external_probe_preserves_trust() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|| async move { (StatusCode::UNAUTHORIZED, "missing upstream api key") }),
    );

    let db = Database::open_in_memory().unwrap();
    let brand = get_brand_config_from_map(&HashMap::new());
    app_providers::seed_database(&db, &brand).unwrap();

    let state = Arc::new(AppState::with_mock_upstream(brand, db, mock_upstream));
    let router = build_router(state.clone());

    // 1) Built-in zero-key sandbox provider dynamically solves live canary + computed challenge out of the box!
    let sandbox_probe = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "seed_sunroute_sandbox",
                    "model_slug": "sunroute-demo-free"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(sandbox_probe.status(), StatusCode::OK);
    let sandbox_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(sandbox_probe.into_body(), 1024 * 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    assert_eq!(sandbox_json["fingerprint_passed"], true);

    // 2) Probing an external provider that returns 401 (no key configured yet) returns 400 with friendly hint AND does NOT penalize trust_score!
    let unauth_probe = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "seed_gemini_free",
                    "model_slug": "gemini-3.5-flash-lite"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(unauth_probe.status(), StatusCode::BAD_REQUEST);

    let lb_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/v1/providers/leaderboard")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    let lb_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(lb_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    let gemini_entry = lb_json["providers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["provider_id"] == "seed_gemini_free")
        .unwrap();
    assert_eq!(
        gemini_entry["trust_score"], 98,
        "missing operator key must never slash a provider's trust score"
    );

    // 3) Operator can paste their Gemini API key directly via UI endpoint /v1/admin/provider-keys (when no ADMIN_API_TOKEN lock is set)
    let set_key = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/admin/provider-keys")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "gemini_api_key": "AIzaSyTestKey123456"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(set_key.status(), StatusCode::OK);
    let key_status: serde_json::Value =
        serde_json::from_slice(&to_bytes(set_key.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(key_status["configured"]["gemini"], true);
}

#[tokio::test]
async fn upstream_429_on_a_run_check_is_a_rate_limit_not_a_trust_penalty() {
    let mock_upstream =
        Router::new().fallback(|| async move { (StatusCode::TOO_MANY_REQUESTS, "slow down") });
    let db = Database::open_in_memory().unwrap();
    let brand = get_brand_config_from_map(&HashMap::new());
    app_providers::seed_database(&db, &brand).unwrap();
    let state = Arc::new(AppState::with_mock_upstream(brand, db, mock_upstream));
    let router = build_router(state.clone());

    let res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "seed_gemini_free",
                    "model_slug": "gemini-3.5-flash-lite"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    let status = res.status();
    let body: serde_json::Value =
        serde_json::from_slice(&to_bytes(res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    assert_eq!(body["error"]["type"], "rate_limited");
    assert_eq!(
        body["error"]["message"],
        "This provider is rate-limiting free requests right now. Try again in a minute."
    );

    let db = state.db_mutex().lock().await;
    let (trust, runs): (i64, i64) = (
        db.connection()
            .query_row(
                "SELECT trust_score FROM providers WHERE id='seed_gemini_free'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
        db.connection()
            .query_row(
                "SELECT COUNT(*) FROM canary_runs WHERE provider_id='seed_gemini_free'",
                [],
                |r| r.get(0),
            )
            .unwrap(),
    );
    assert_eq!(trust, 98);
    assert_eq!(runs, 0);
}
