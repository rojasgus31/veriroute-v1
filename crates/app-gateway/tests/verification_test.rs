use std::collections::HashMap;
use std::sync::Arc;

use app_config::get_brand_config_from_map;
use app_db::{Database, ProviderModelRow, ProviderRow};
use app_gateway::{build_router, dispatch_request, AppState};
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
            if model == "downgraded-quant-v1" {
                // Fails deterministic fingerprint (wrong checksum / wrong structure)
                Json(serde_json::json!({
                    "id": "cmpl-bad-fp",
                    "choices": [{
                        "index": 0,
                        "message": { "role": "assistant", "content": "approx answer: maybe 1700?" }
                    }],
                    "usage": { "total_tokens": 42 }
                }))
            } else {
                // Passes deterministic fingerprint (seed=42 canonical tokens)
                Json(serde_json::json!({
                    "id": "cmpl-good-fp",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}"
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

    // Downgraded provider (swaps weights to cheap quantized variant failing seed=42 fingerprint)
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

    // 1) Run audit against prov_leaky -> initially passes deterministic fingerprint, returns signed attestation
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
    let audit_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(audit_res.into_body(), 1024 * 1024).await.unwrap(),
    )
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
    let models_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(models_res.into_body(), 1024 * 1024).await.unwrap(),
    )
    .unwrap();
    let model_providers: Vec<&str> = models_json["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|m| m["id"] == "llama-3.3-70b")
        .map(|m| m["owned_by"].as_str().unwrap())
        .collect();
    assert_eq!(model_providers, vec!["prov_honest"]);

    // 5) Run audit against prov_spoof -> fails deterministic fingerprint, penalizing trust_score (75 -> 40, below 50 cutoff!)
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
    let spoof_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(spoof_res.into_body(), 1024 * 1024).await.unwrap(),
    )
    .unwrap();
    assert_eq!(spoof_json["fingerprint_passed"], false);
    assert_eq!(spoof_json["updated_trust_score"], 40);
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

    // 1) Built-in zero-key sandbox provider passes live canary + fingerprint probe out of the box!
    let sandbox_probe = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "seed_veriroute_sandbox",
                    "model_slug": "veriroute-demo-free"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(sandbox_probe.status(), StatusCode::OK);
    let sandbox_json: serde_json::Value = serde_json::from_slice(
        &to_bytes(sandbox_probe.into_body(), 1024 * 1024).await.unwrap(),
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
                    "model_slug": "gemini-2.5-flash"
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

    // 3) Operator can paste their Gemini API key directly via UI endpoint /v1/admin/provider-keys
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
