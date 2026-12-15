use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use app_config::get_brand_config_from_map;
use app_db::Database;
use app_gateway::{build_router, dispatch_request, AppState};
use axum::{
    body::{to_bytes, Body},
    http::{header, HeaderMap, Request, StatusCode},
    routing::get,
    Json, Router,
};
use serde_json::{json, Value};

const KEY: &str = "sk-test-SECRET-key-123";
const BAD_HTML: &str = "<html>SECRET-RAW-PROVIDER-BODY</html>";

type Seen = Arc<Mutex<Vec<(String, String, String)>>>; // (path, host, authorization)

fn record(seen: &Seen, uri: &axum::http::Uri, headers: &HeaderMap) {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let auth = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    seen.lock()
        .unwrap()
        .push((uri.path().to_string(), host, auth));
}

fn upstream(base_path: &'static str, models: Value, seen: Seen) -> Router {
    let s1 = seen.clone();
    let s2 = seen;
    Router::new()
        .route(
            &format!("{base_path}/models"),
            get(move |uri: axum::http::Uri, headers: HeaderMap| {
                let s = s1.clone();
                let models = models.clone();
                async move {
                    record(&s, &uri, &headers);
                    Json(models)
                }
            }),
        )
        .route(
            &format!("{base_path}/key"),
            get(move |uri: axum::http::Uri, headers: HeaderMap| {
                let s = s2.clone();
                async move {
                    record(&s, &uri, &headers);
                    Json(json!({"data": {"label": "k"}}))
                }
            }),
        )
}

fn rejecting_upstream(base_path: &'static str, status: StatusCode, body: &'static str) -> Router {
    Router::new()
        .route(
            &format!("{base_path}/models"),
            get(move || async move { (status, body) }),
        )
        .route(
            &format!("{base_path}/key"),
            get(move || async move { (status, body) }),
        )
}

fn gateway(router: Router) -> (Arc<AppState>, Router) {
    let brand = get_brand_config_from_map(&HashMap::new());
    let db = Database::open_in_memory().unwrap();
    app_providers::seed_database(&db, &brand).unwrap();
    let state = Arc::new(AppState::with_mock_upstream(brand, db, router));
    let app = build_router(state.clone());
    (state, app)
}

async fn post(app: &Router, uri: &str, body: Value) -> (StatusCode, String) {
    let res = dispatch_request(
        app,
        Request::post(uri)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap(),
    )
    .await;
    let status = res.status();
    let bytes = to_bytes(res.into_body(), 1 << 20).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).to_string())
}

async fn model_count(state: &AppState, provider_id: &str) -> i64 {
    let db = state.db_mutex().lock().await;
    db.connection()
        .query_row(
            "SELECT COUNT(*) FROM provider_models WHERE provider_id = ?1",
            [provider_id],
            |r| r.get(0),
        )
        .unwrap()
}

fn openai_list() -> Value {
    json!({"data": [{"id": "gpt-a"}, {"id": "gpt-b"}, {"id": "gpt-c"}]})
}

#[tokio::test]
async fn discover_lists_models_with_free_first_and_checks_the_openrouter_key() {
    let seen: Seen = Default::default();
    let list = json!({"data": [
        {"id": "paid/one", "name": "Paid One", "pricing": {"prompt": "0.001", "completion": "0.002"}},
        {"id": "free/one:free", "name": "Free One", "pricing": {"prompt": "0", "completion": "0"}},
    ]});
    let (_state, app) = gateway(upstream("/api/v1", list, seen.clone()));
    let (status, body) = post(
        &app,
        "/v1/providers/discover",
        json!({"provider": "openrouter", "api_key": KEY}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["provider"], "openrouter");
    assert_eq!(v["truncated"], false);
    assert_eq!(v["models"][0]["id"], "free/one:free");
    assert_eq!(v["models"][0]["free"], true);
    assert_eq!(v["models"][1]["id"], "paid/one");
    assert_eq!(v["models"][1]["free"], false);
    assert!(!body.contains(KEY));
    let paths: Vec<String> = seen.lock().unwrap().iter().map(|s| s.0.clone()).collect();
    assert!(paths.contains(&"/api/v1/key".to_string()), "{paths:?}");
    assert!(paths.contains(&"/api/v1/models".to_string()), "{paths:?}");
    assert!(seen
        .lock()
        .unwrap()
        .iter()
        .all(|s| s.2 == format!("Bearer {KEY}")));
}

#[tokio::test]
async fn discover_caps_the_list_at_500_and_flags_truncation() {
    let data: Vec<Value> = (0..620).map(|i| json!({"id": format!("m{i}")})).collect();
    let (_state, app) = gateway(upstream("/v1", json!({ "data": data }), Default::default()));
    let (status, body) = post(
        &app,
        "/v1/providers/discover",
        json!({"provider": "openai", "api_key": KEY}),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["models"].as_array().unwrap().len(), 500);
    assert_eq!(v["truncated"], true);
    assert!(v["models"][0]["free"].is_null());
}

#[tokio::test]
async fn discover_with_a_rejected_key_is_400_and_leaks_nothing() {
    for status in [StatusCode::UNAUTHORIZED, StatusCode::FORBIDDEN] {
        let (_state, app) = gateway(rejecting_upstream("/v1", status, BAD_HTML));
        let (code, body) = post(
            &app,
            "/v1/providers/discover",
            json!({"provider": "openai", "api_key": KEY}),
        )
        .await;
        assert_eq!(code, StatusCode::BAD_REQUEST);
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["error"]["message"], "The provider rejected this API key");
        assert!(!body.contains(KEY));
        assert!(!body.contains("SECRET-RAW-PROVIDER-BODY"));
    }
}

#[tokio::test]
async fn provider_failures_and_html_bodies_never_echo_the_key_or_raw_body() {
    for (status, body_text) in [
        (StatusCode::INTERNAL_SERVER_ERROR, BAD_HTML),
        (StatusCode::OK, BAD_HTML),
    ] {
        let (_state, app) = gateway(rejecting_upstream("/v1", status, body_text));
        let (code, body) = post(
            &app,
            "/v1/providers/discover",
            json!({"provider": "openai", "api_key": KEY}),
        )
        .await;
        assert!(code.is_client_error() || code.is_server_error(), "{code}");
        assert!(!body.contains(KEY), "{body}");
        assert!(!body.contains("SECRET-RAW-PROVIDER-BODY"), "{body}");
    }
}

#[tokio::test]
async fn connect_adds_models_and_saves_the_key() {
    let (state, app) = gateway(upstream(
        "/openai/v1",
        json!({"data": [{"id": "llama-x"}, {"id": "llama-y"}]}),
        Default::default(),
    ));
    let before = model_count(&state, "seed_groq_free").await;
    let (status, body) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "groq", "api_key": KEY, "models": ["llama-x", "llama-y"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["provider_id"], "seed_groq_free");
    assert_eq!(v["added"], 2);
    assert_eq!(v["skipped"], 0);
    assert!(!body.contains(KEY));
    assert_eq!(
        state.resolve_operator_key("seed_groq_free").as_deref(),
        Some(KEY)
    );
    // Groq's seeded models are not in the mocked list, so they were pruned.
    assert_eq!(v["removed"].as_i64().unwrap(), before);
    assert_eq!(model_count(&state, "seed_groq_free").await, 2);
}

#[tokio::test]
async fn connect_with_an_unlisted_id_is_400_and_writes_nothing() {
    let (state, app) = gateway(upstream("/v1", openai_list(), Default::default()));
    let (status, body) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "openai", "api_key": KEY, "models": ["gpt-a", "gpt-zzz"]}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(!body.contains(KEY));
    assert!(state.resolve_operator_key("preset_openai").is_none());
    let db = state.db_mutex().lock().await;
    let providers: i64 = db
        .connection()
        .query_row(
            "SELECT COUNT(*) FROM providers WHERE id = 'preset_openai'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(providers, 0);
}

#[tokio::test]
async fn connect_openai_registers_once_then_skips_existing_models() {
    let (state, app) = gateway(upstream("/v1", openai_list(), Default::default()));
    let body = json!({"provider": "openai", "api_key": KEY, "models": ["gpt-a", "gpt-b"]});
    let (status, first) = post(&app, "/v1/providers/connect", body.clone()).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let first: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(first["provider_id"], "preset_openai");
    assert_eq!(first["added"], 2);

    let (status, second) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "openai", "api_key": KEY, "models": ["gpt-a", "gpt-b", "gpt-c", "gpt-c"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    let second: Value = serde_json::from_str(&second).unwrap();
    assert_eq!(second["added"], 1);
    assert_eq!(second["skipped"], 2);
    assert_eq!(second["removed"], 0);
    assert_eq!(model_count(&state, "preset_openai").await, 3);
    let db = state.db_mutex().lock().await;
    let (retention, price): (i64, i64) = db
        .connection()
        .query_row(
            "SELECT supports_zero_retention, price_micros_per_million
             FROM provider_models WHERE id = 'preset_openai:gpt-a'",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!((retention, price), (0, 0));
}

#[tokio::test]
async fn connecting_openrouter_prunes_the_stale_seeded_ids() {
    let (state, app) = gateway(upstream(
        "/api/v1",
        json!({"data": [{"id": "good/model:free", "pricing": {"prompt": "0", "completion": "0"}}]}),
        Default::default(),
    ));
    let before = model_count(&state, "seed_openrouter_free").await;
    assert!(before >= 3);
    let (status, body) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "openrouter", "api_key": KEY, "models": ["good/model:free"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["added"], 1);
    assert_eq!(v["removed"].as_i64().unwrap(), before);
    assert_eq!(model_count(&state, "seed_openrouter_free").await, 1);
}

#[tokio::test]
async fn bad_requests_are_400() {
    let (_state, app) = gateway(upstream("/v1", openai_list(), Default::default()));
    for (uri, body) in [
        (
            "/v1/providers/discover",
            json!({"provider": "nope", "api_key": KEY}),
        ),
        (
            "/v1/providers/connect",
            json!({"provider": "nope", "api_key": KEY, "models": ["a"]}),
        ),
        (
            "/v1/providers/connect",
            json!({"provider": "openai", "api_key": KEY, "models": []}),
        ),
        (
            "/v1/providers/discover",
            json!({"provider": "openai", "api_key": "  "}),
        ),
        (
            "/v1/providers/discover",
            json!({"provider": "openai", "api_key": "bad key\nx"}),
        ),
    ] {
        let (status, text) = post(&app, uri, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}: {text}");
        assert!(!text.contains(KEY));
    }
    let many: Vec<String> = (0..51).map(|i| format!("m{i}")).collect();
    let (status, _) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "openai", "api_key": KEY, "models": many}),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_client_supplied_endpoint_url_is_ignored() {
    let seen: Seen = Default::default();
    let (_state, app) = gateway(upstream("/v1", openai_list(), seen.clone()));
    let (status, body) = post(
        &app,
        "/v1/providers/discover",
        json!({"provider": "openai", "api_key": KEY, "endpoint_url": "https://evil.example/v1"}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let seen = seen.lock().unwrap();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|s| s.1 == "api.openai.com"), "{seen:?}");
}

#[tokio::test]
async fn operator_token_is_required_when_set() {
    let brand = get_brand_config_from_map(&HashMap::new());
    let db = Database::open_in_memory().unwrap();
    let state = Arc::new(AppState::with_mock_upstream(
        brand,
        db,
        upstream("/v1", openai_list(), Default::default()),
    ));
    state.set_admin_token(Some("op-token".into()));
    let app = build_router(state);
    let (status, _) = post(
        &app,
        "/v1/providers/discover",
        json!({"provider": "openai", "api_key": KEY}),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

fn empty_gateway(router: Router) -> (Arc<AppState>, Router) {
    let brand = get_brand_config_from_map(&HashMap::new());
    let db = Database::open_in_memory().unwrap();
    let state = Arc::new(AppState::with_mock_upstream(brand, db, router));
    let app = build_router(state.clone());
    (state, app)
}

#[tokio::test]
async fn connect_registers_openrouter_when_the_seeded_provider_is_absent() {
    let (state, app) = empty_gateway(upstream(
        "/api/v1",
        json!({"data": [{"id": "a/free:free"}, {"id": "b/free:free"}]}),
        Default::default(),
    ));
    let (status, body) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "openrouter", "api_key": KEY, "models": ["a/free:free"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["provider_id"], "seed_openrouter_free");
    assert_eq!(
        (v["added"].as_i64(), v["skipped"].as_i64()),
        (Some(1), Some(0))
    );
    assert_eq!(model_count(&state, "seed_openrouter_free").await, 1);
    assert_eq!(
        state
            .resolve_operator_key("seed_openrouter_free")
            .as_deref(),
        Some(KEY)
    );

    let (status, body) = post(
        &app,
        "/v1/providers/connect",
        json!({"provider": "openrouter", "api_key": KEY, "models": ["a/free:free", "b/free:free"]}),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        (v["added"].as_i64(), v["skipped"].as_i64()),
        (Some(1), Some(1))
    );
    assert_eq!(model_count(&state, "seed_openrouter_free").await, 2);
}

#[tokio::test]
async fn connect_registers_groq_when_the_seeded_provider_is_absent() {
    let (state, app) = empty_gateway(upstream(
        "/openai/v1",
        json!({"data": [{"id": "llama-x"}]}),
        Default::default(),
    ));
    for expected_added in [1, 0] {
        let (status, body) = post(
            &app,
            "/v1/providers/connect",
            json!({"provider": "groq", "api_key": KEY, "models": ["llama-x"]}),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let v: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["added"], expected_added);
        assert_eq!(v["skipped"], 1 - expected_added);
        assert_eq!(model_count(&state, "seed_groq_free").await, 1);
    }
    assert_eq!(
        state.resolve_operator_key("seed_groq_free").as_deref(),
        Some(KEY)
    );
}
