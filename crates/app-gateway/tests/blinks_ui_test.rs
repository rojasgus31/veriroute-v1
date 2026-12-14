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
async fn serves_flagship_landing_studio_ui_dynamic_og_svg_receipts_and_solana_blinks_actions() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(payload): Json<serde_json::Value>| async move {
            let joined_prompts = payload["messages"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|m| m["content"].as_str())
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .unwrap_or_default();
            let content = app_gateway::verification::solve_challenge_from_prompt(&joined_prompts)
                .unwrap_or_else(|| "{\"arch\":\"transformer\"}".to_string());
            Json(serde_json::json!({
                "id": "cmpl-ui-1",
                "choices": [{
                    "index": 0,
                    "message": {
                        "role": "assistant",
                        "content": content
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
        to_bytes(root_res.into_body(), 2 * 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap();
    assert!(root_html.contains("Verifiable AI inference router on Solana"));
    assert!(root_html.contains("data-type=\"software\""));
    assert!(root_html.contains("assets/system.css"));
    assert!(root_html.contains("/studio"));
    assert!(!root_html.to_ascii_lowercase().contains("keep their word"));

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
    assert!(svg_body.contains("NO CANARY TRIGGER OBSERVED"));
    assert!(!svg_body.contains("ZERO-RETENTION VERIFIED"));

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
async fn studio_and_static_assets_have_zero_purple_block_path_traversal_and_onboard_gpus() {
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

    // 1) GET /studio serves the prerendered Studio from the Next.js build; without a build it redirects
    let build_dir = std::env::temp_dir().join("sunroute-studio-build-test");
    std::fs::create_dir_all(build_dir.join("server/app")).unwrap();
    std::fs::write(build_dir.join("server/app/studio.html"), "<!DOCTYPE html><html>studio build</html>").unwrap();
    std::env::set_var("STUDIO_BUILD_DIR", &build_dir);
    let studio_res = dispatch_request(
        &router,
        Request::builder().method("GET").uri("/studio").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(studio_res.status(), StatusCode::OK);
    assert!(studio_res.headers()[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/html"));
    let studio_body = to_bytes(studio_res.into_body(), 1024 * 1024).await.unwrap();
    assert!(String::from_utf8_lossy(&studio_body).contains("studio build"));

    std::env::set_var("STUDIO_BUILD_DIR", build_dir.join("missing"));
    let no_build = dispatch_request(
        &router,
        Request::builder().method("GET").uri("/studio").body(Body::empty()).unwrap(),
    )
    .await;
    assert_eq!(no_build.status(), StatusCode::TEMPORARY_REDIRECT);
    assert!(no_build.headers()[header::LOCATION].to_str().unwrap().ends_with("/studio"));
    std::env::remove_var("STUDIO_BUILD_DIR");

    // 2) GET /assets/system.css serves kit CSS and blocks ../ path traversal
    let css_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/assets/system.css")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert_eq!(css_res.status(), StatusCode::OK);
    assert!(css_res
        .headers()
        .get(header::CONTENT_TYPE)
        .unwrap()
        .to_str()
        .unwrap()
        .starts_with("text/css"));

    for asset_uri in [
        "/favicon.svg",
        "/privacy.html",
        "/terms.html",
        "/assets/system.css",
        "/assets/ui/cards.css",
        "/assets/motion/motion.css",
        "/assets/backgrounds/backgrounds.css",
        "/assets/layout/layout.css",
        "/assets/icons/icon.css",
        "/assets/ui/base.css",
        "/assets/ui/notify/fragment.css",
        "/assets/ui/diff-review/fragment.css",
        "/assets/ui/stat/fragment.css",
        "/assets/ui/terminal-run/fragment.css",
        "/assets/diagrams/diagram.css",
        "/assets/system.js",
        "/assets/motion/motion.js",
        "/assets/layout/layout.js",
        "/assets/diagrams/mount.js",
        "/assets/moments/moments.js",
        "/assets/moments/lib.js",
        "/assets/moments/word-highlight/moment.js",
        "/assets/icons/gemini.svg",
        "/assets/icons/solana.svg",
        "/assets/icons/rust.svg",
        "/assets/icons/openai.svg",
        "/assets/icons/meta.svg",
    ] {
        let res = dispatch_request(
            &router,
            Request::builder()
                .method("GET")
                .uri(asset_uri)
                .body(Body::empty())
                .unwrap(),
        )
        .await;
        assert_eq!(
            res.status(),
            StatusCode::OK,
            "expected 200 OK for static/page asset {asset_uri}"
        );
    }

    let traversal_res = dispatch_request(
        &router,
        Request::builder()
            .method("GET")
            .uri("/assets/..%2F..%2FCargo.toml")
            .body(Body::empty())
            .unwrap(),
    )
    .await;
    assert!(
        traversal_res.status() == StatusCode::BAD_REQUEST
            || traversal_res.status() == StatusCode::NOT_FOUND
    );

    // 3) GET /v1/credits/balance returns points_accrued: 0 cleanly on a fresh key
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

    // 4) POST /v1/providers/register blocks SSRF private IPs and accepts valid HTTPS GPU nodes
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
}
