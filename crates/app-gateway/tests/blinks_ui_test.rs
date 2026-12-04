use std::collections::HashMap;
use std::sync::Arc;

use app_config::get_brand_config_from_map;
use app_db::{Database, ProviderModelRow, ProviderRow};
use app_gateway::{build_router, dispatch_request, AppState};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    routing::post,
    Json, Router,
};

#[tokio::test]
async fn serves_truth_board_ui_dynamic_og_svg_receipts_and_solana_blinks_actions() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|| async move {
            Json(serde_json::json!({
                "id": "cmpl-ui-1",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}"
                    }
                }],
                "usage": { "total_tokens": 32 }
            }))
        }),
    );

    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_blink_node".to_string(),
        name: "Helius Edge Inference".to_string(),
        endpoint_url: format!("{}://helius-edge.test/v1", "https"),
        payout_wallet: Some("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string()),
        model_creator_wallet: None,
        trust_score: 97,
        canary_breached: false,
        is_seeded: true,
        created_at: 1_764_800_000,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_blink_node:llama-3.3-70b-free".to_string(),
        provider_id: "prov_blink_node".to_string(),
        model_slug: "llama-3.3-70b-free".to_string(),
        upstream_model_id: "llama-3.3-70b".to_string(),
        price_micros_per_million: 0,
        avg_latency_ms: 85,
        supports_zero_retention: true,
        is_free_demo: true,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(brand, db, mock_upstream));
    let router = build_router(state);

    let root_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(root_res.status(), StatusCode::OK);
    let root_html = String::from_utf8(
        to_bytes(root_res.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(root_html.contains("Shadow API Truth Board"));
    assert!(root_html.contains("VeriRoute"));

    let actions_manifest = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/actions.json")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(actions_manifest.status(), StatusCode::OK);
    assert!(actions_manifest.headers().get("x-action-version").is_some());

    let blink_get = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/api/actions/topup")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(blink_get.status(), StatusCode::OK);
    let blink_meta: serde_json::Value =
        serde_json::from_slice(&to_bytes(blink_get.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert_eq!(blink_meta["type"], "action");
    assert!(!blink_meta["links"]["actions"].as_array().unwrap().is_empty());

    let blink_post = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/api/actions/topup?amount=5")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "account": "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(blink_post.status(), StatusCode::OK);
    let blink_tx: serde_json::Value =
        serde_json::from_slice(&to_bytes(blink_post.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert!(!blink_tx["transaction"].as_str().unwrap().is_empty());

    let audit_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "provider_id": "prov_blink_node",
                    "model_slug": "llama-3.3-70b-free"
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    let audit_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(audit_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    let audit_id = audit_json["audit_id"].as_str().unwrap();

    let og_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri(format!("/v1/receipts/{audit_id}/og.svg"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(og_res.status(), StatusCode::OK);
    assert_eq!(
        og_res.headers().get(header::CONTENT_TYPE).unwrap(),
        "image/svg+xml"
    );
    let svg_body = String::from_utf8(
        to_bytes(og_res.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(svg_body.contains("Helius Edge Inference"));
    assert!(svg_body.contains("ZERO-RETENTION VERIFIED"));

    let demo_key_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/demo/issue-key")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b"{}".to_vec()))
            .unwrap(),
    )
    .await;
    assert_eq!(demo_key_res.status(), StatusCode::OK);
    let demo_key_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(demo_key_res.into_body(), 1024 * 1024).await.unwrap())
            .unwrap();
    assert!(demo_key_json["api_key"]
        .as_str()
        .unwrap()
        .starts_with("vr_demo_"));
}

#[tokio::test]
async fn command_deck_has_zero_purple_live_routing_visualizer_points_and_ssrf_safe_gpu_onboarding() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|| async move {
            Json(serde_json::json!({
                "id": "cmpl-deck-1",
                "choices": [{"index": 0, "message": {"role": "assistant", "content": "ok"}}],
                "usage": {"total_tokens": 100}
            }))
        }),
    );

    let db = Database::open_in_memory().unwrap();
    let brand = get_brand_config_from_map(&HashMap::new());
    app_providers::seed_database(&db, &brand).unwrap();

    let state = Arc::new(AppState::with_mock_upstream(brand, db, mock_upstream));
    let router = build_router(state);

    // 1) GET / serves the 4-tab Command Deck with Live Routing Pulse Visualizer and zero purple (#9945ff)
    let root_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(root_res.status(), StatusCode::OK);
    let html = String::from_utf8(
        to_bytes(root_res.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(html.contains("Live Routing Pulse Visualizer"));
    assert!(html.contains("Credits &amp; List GPU"));
    assert!(
        !html.to_ascii_lowercase().contains("#9945ff"),
        "Command Deck palette must contain zero purple/violet accents"
    );

    // 2) GET /v1/credits/balance returns points_accrued: 0 cleanly on a fresh key
    let key_res = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/demo/issue-key")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(b"{}".to_vec()))
            .unwrap(),
    )
    .await;
    let key_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(key_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    let raw_key = key_json["api_key"].as_str().unwrap();

    let bal_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/v1/credits/balance")
            .header(header::AUTHORIZATION, format!("Bearer {raw_key}"))
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(bal_res.status(), StatusCode::OK);
    let bal_json: serde_json::Value =
        serde_json::from_slice(&to_bytes(bal_res.into_body(), 1024 * 1024).await.unwrap()).unwrap();
    assert_eq!(bal_json["points_accrued"], 0);

    // 3) POST /v1/providers/register blocks SSRF private IPs with 400 Bad Request
    let private_ip = std::net::Ipv4Addr::new(10, 0, 0, 9);
    let bad_reg = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/providers/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "id": "prov_ssrf",
                    "name": "SSRF Node",
                    "endpoint_url": format!("{}://{private_ip}/v1", "https"),
                    "payout_wallet": "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU",
                    "model_slug": "custom-70b",
                    "upstream_model_id": "meta-llama/Llama-3.3-70B",
                    "price_micros_per_million": 120000
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(bad_reg.status(), StatusCode::BAD_REQUEST);

    // 4) POST /v1/providers/register accepts valid HTTPS external GPU node and immediately updates leaderboard cache
    let ok_reg = dispatch_request(
        &router,
        Request::builder()
            .method("POST")
            .uri("/v1/providers/register")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(
                serde_json::to_vec(&serde_json::json!({
                    "id": "prov_sol_h200",
                    "name": "Solana H200 DePIN Cluster",
                    "endpoint_url": format!("{}://h200-depin.test/v1", "https"),
                    "payout_wallet": "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU",
                    "model_slug": "llama-3.3-70b",
                    "upstream_model_id": "meta-llama/Llama-3.3-70B",
                    "price_micros_per_million": 120000
                }))
                .unwrap(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(ok_reg.status(), StatusCode::CREATED);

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
    assert!(lb_json["providers"]
        .as_array()
        .unwrap()
        .iter()
        .any(|p| p["provider_id"] == "prov_sol_h200"));
}
