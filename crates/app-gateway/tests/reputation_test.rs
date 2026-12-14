use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use app_config::get_brand_config_from_map;
use app_db::{ApiKeyRow, Database, EvidenceKind, EvidenceRow, ProviderModelRow, ProviderRow};
use app_gateway::reputation::{record_evidence, reputation_of};
use app_gateway::{build_router, dispatch_request, hash_api_key, AppState};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request, StatusCode},
    routing::post,
    Json, Router,
};

pub fn provider(db: &Database, id: &str) {
    db.insert_provider(&ProviderRow {
        id: id.into(),
        name: id.into(),
        endpoint_url: format!("https://{id}.test/v1"),
        payout_wallet: None,
        model_creator_wallet: None,
        trust_score: 50,
        canary_breached: false,
        is_seeded: false,
        created_at: 0,
    })
    .unwrap();
}

pub fn row(id: &str, provider: &str, kind: EvidenceKind, at: i64) -> EvidenceRow {
    EvidenceRow {
        id: id.into(),
        provider_id: provider.into(),
        model_slug: "m".into(),
        kind,
        tier: 1,
        latency_ms: 80,
        evidence_hash: None,
        created_at: at,
    }
}

fn stored(db: &Database, id: &str) -> (i64, i64) {
    db.connection()
        .query_row(
            "SELECT trust_score, canary_breached FROM providers WHERE id = ?1",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap()
}

#[test]
fn record_evidence_updates_the_cached_score_and_breach_sticks() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    for i in 0..10 {
        record_evidence(&db, row(&format!("ok{i}"), "p1", EvidenceKind::RequestOk, 1000), 1000).unwrap();
    }
    assert!(stored(&db, "p1").0 > 50);
    assert_eq!(reputation_of(&db, "p1", 1000).unwrap().samples, 10);

    record_evidence(&db, row("b", "p1", EvidenceKind::Breach, 1001), 1001).unwrap();
    assert_eq!(stored(&db, "p1"), (0, 1));
    for i in 0..20 {
        record_evidence(&db, row(&format!("late{i}"), "p1", EvidenceKind::RequestOk, 1002), 1002).unwrap();
    }
    assert_eq!(stored(&db, "p1"), (0, 1));
}

fn model(db: &Database, provider: &str) {
    db.insert_provider_model(&ProviderModelRow {
        id: format!("{provider}:m"),
        provider_id: provider.into(),
        model_slug: "m".into(),
        upstream_model_id: "m".into(),
        price_micros_per_million: 0,
        avg_latency_ms: 100,
        supports_zero_retention: true,
        is_free_demo: true,
    })
    .unwrap();
}

fn state_with(db: Database, upstream: Router) -> (Arc<AppState>, Router) {
    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(brand, db, upstream));
    let router = build_router(state.clone());
    (state, router)
}

async fn kinds(state: &AppState, provider: &str) -> Vec<EvidenceKind> {
    let db = state.db_mutex().lock().await;
    db.list_evidence(provider).unwrap().into_iter().map(|e| e.kind).collect()
}

fn fingerprint_ok() -> Router {
    Router::new().route(
        "/v1/chat/completions",
        post(|| async {
            Json(serde_json::json!({
                "choices": [{"message": {"content": "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}"}}],
                "usage": {"total_tokens": 10}
            }))
        }),
    )
}

fn audit_request() -> Request<Body> {
    Request::post("/v1/audits/run")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(r#"{"provider_id":"p1","model_slug":"m"}"#))
        .unwrap()
}

#[tokio::test]
async fn chat_success_and_upstream_failure_record_request_events() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let upstream = Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            async move {
                if n == 0 {
                    (StatusCode::OK, Json(serde_json::json!({"choices": [{"message": {"content": "hi"}}], "usage": {"total_tokens": 5}})))
                } else {
                    (StatusCode::BAD_GATEWAY, Json(serde_json::json!({})))
                }
            }
        }),
    );
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    db.insert_api_key(&ApiKeyRow {
        id: "k".into(), key_hash: hash_api_key("vr_test"), owner_wallet: "w".into(),
        balance_micros: 1_000_000, created_at: 0,
    })
    .unwrap();
    let (state, router) = state_with(db, upstream);
    for _ in 0..2 {
        dispatch_request(
            &router,
            Request::post("/v1/chat/completions")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, "Bearer vr_test")
                .body(Body::from(r#"{"model":"m","messages":[{"role":"user","content":"x"}]}"#))
                .unwrap(),
        )
        .await;
    }
    assert_eq!(kinds(&state, "p1").await, [EvidenceKind::RequestOk, EvidenceKind::RequestError]);
}

#[tokio::test]
async fn repeat_audits_within_600s_record_one_event() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    let (state, router) = state_with(db, fingerprint_ok());
    for _ in 0..3 {
        let res = dispatch_request(&router, audit_request()).await;
        assert_eq!(res.status(), StatusCode::OK);
    }
    assert_eq!(kinds(&state, "p1").await, [EvidenceKind::ProbePass]);
}

#[tokio::test]
async fn canary_trap_records_breach_and_zeroes_score() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    let (state, router) = state_with(db, fingerprint_ok());
    let res = dispatch_request(&router, audit_request()).await;
    let body: serde_json::Value = serde_json::from_slice(&to_bytes(res.into_body(), 1 << 20).await.unwrap()).unwrap();
    let trap = body["canary_trap_path"].as_str().unwrap().to_string();
    dispatch_request(&router, Request::get(trap).body(Body::empty()).unwrap()).await;
    assert_eq!(kinds(&state, "p1").await, [EvidenceKind::ProbePass, EvidenceKind::Breach]);
    let db = state.db_mutex().lock().await;
    assert_eq!(stored(&db, "p1"), (0, 1));
}

async fn get_json(router: &Router, uri: &str) -> serde_json::Value {
    let res = dispatch_request(router, Request::get(uri).body(Body::empty()).unwrap()).await;
    serde_json::from_slice(&to_bytes(res.into_body(), 1 << 20).await.unwrap()).unwrap()
}

#[tokio::test]
async fn leaderboard_reports_samples_and_unrated() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "fresh");
    provider(&db, "proven");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    for i in 0..10 {
        record_evidence(&db, row(&format!("ok{i}"), "proven", EvidenceKind::RequestOk, now), now).unwrap();
    }
    let (_state, router) = state_with(db, Router::new());
    let lb = get_json(&router, "/v1/providers/leaderboard").await;
    let find = |id: &str| lb["providers"].as_array().unwrap().iter().find(|p| p["provider_id"] == id).unwrap().clone();
    assert_eq!(find("fresh")["unrated"], true);
    assert_eq!(find("fresh")["samples"], 0);
    assert_eq!(find("proven")["unrated"], false);
    assert_eq!(find("proven")["samples"], 10);
    assert_eq!(find("proven")["success_rate"], 1.0);
}

#[tokio::test]
async fn evidence_endpoint_hides_network_identifiers() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    let (_state, router) = state_with(db, fingerprint_ok());
    let res = dispatch_request(&router, audit_request()).await;
    let audit: serde_json::Value = serde_json::from_slice(&to_bytes(res.into_body(), 1 << 20).await.unwrap()).unwrap();
    dispatch_request(&router, Request::get(audit["canary_trap_path"].as_str().unwrap()).header("x-forwarded-for", "203.0.113.9").body(Body::empty()).unwrap()).await;
    let body = get_json(&router, "/v1/providers/p1/evidence").await;
    let text = body.to_string();
    assert!(!text.contains("203.0.113.9") && !text.contains("triggered_ip") && !text.contains("user_agent"));
    assert_eq!(body["events"].as_array().unwrap().len(), 2);
    assert_eq!(body["events"][1]["kind"], "breach");
}

fn live_state(db: Database, upstream: Router) -> (Arc<AppState>, Router) {
    let env = HashMap::from([("FREE_TIER_DEMO_MODE".to_string(), "false".to_string())]);
    let state = Arc::new(AppState::with_mock_upstream(get_brand_config_from_map(&env), db, upstream));
    let router = build_router(state.clone());
    (state, router)
}

#[tokio::test]
async fn live_mode_never_hands_out_trap_links_or_network_identifiers() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    let (_state, router) = live_state(db, fingerprint_ok());
    let res = dispatch_request(&router, audit_request()).await;
    let run = String::from_utf8(to_bytes(res.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap();
    let listing = get_json(&router, "/v1/audits").await.to_string();
    for text in [run, listing] {
        assert!(!text.contains("canary_trap_path") && !text.contains("/v1/canary/trap/"), "{text}");
        assert!(!text.contains("triggered_ip") && !text.contains("user_agent"), "{text}");
    }
}

#[tokio::test]
async fn a_trap_hit_twice_records_one_breach() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    let (state, router) = state_with(db, fingerprint_ok());
    let res = dispatch_request(&router, audit_request()).await;
    let body: serde_json::Value = serde_json::from_slice(&to_bytes(res.into_body(), 1 << 20).await.unwrap()).unwrap();
    let trap = body["canary_trap_path"].as_str().unwrap().to_string();
    for _ in 0..2 {
        dispatch_request(&router, Request::get(trap.clone()).body(Body::empty()).unwrap()).await;
    }
    assert_eq!(kinds(&state, "p1").await, [EvidenceKind::ProbePass, EvidenceKind::Breach]);
}

#[tokio::test]
async fn caller_errors_do_not_count_against_the_provider_but_server_errors_do() {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let upstream = Router::new().route(
        "/v1/chat/completions",
        post(move || {
            let n = counter.fetch_add(1, Ordering::SeqCst);
            async move {
                if n == 0 { (StatusCode::UNPROCESSABLE_ENTITY, Json(serde_json::json!({}))) }
                else { (StatusCode::SERVICE_UNAVAILABLE, Json(serde_json::json!({}))) }
            }
        }),
    );
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    db.insert_api_key(&ApiKeyRow { id: "k".into(), key_hash: hash_api_key("vr_test"), owner_wallet: "w".into(), balance_micros: 1_000_000, created_at: 0 }).unwrap();
    let (state, router) = state_with(db, upstream);
    for _ in 0..2 {
        dispatch_request(&router, Request::post("/v1/chat/completions")
            .header(header::CONTENT_TYPE, "application/json")
            .header(header::AUTHORIZATION, "Bearer vr_test")
            .body(Body::from(r#"{"model":"m","messages":[{"role":"user","content":"x"}]}"#)).unwrap()).await;
    }
    assert_eq!(kinds(&state, "p1").await, [EvidenceKind::RequestError]);
}

#[tokio::test]
async fn a_provider_below_the_floor_recovers_once_old_failures_fade() {
    let day = 86_400;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    for i in 0..10 {
        db.insert_evidence(&row(&format!("old{i}"), "p1", EvidenceKind::RequestError, now - 60 * day)).unwrap();
    }
    db.connection().execute("UPDATE providers SET trust_score = 3 WHERE id = 'p1'", []).unwrap();
    db.insert_api_key(&ApiKeyRow { id: "k".into(), key_hash: hash_api_key("vr_test"), owner_wallet: "w".into(), balance_micros: 1_000_000, created_at: 0 }).unwrap();
    let (_state, router) = state_with(db, fingerprint_ok());
    let res = dispatch_request(&router, Request::post("/v1/chat/completions")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::AUTHORIZATION, "Bearer vr_test")
        .body(Body::from(r#"{"model":"m","messages":[{"role":"user","content":"x"}]}"#)).unwrap()).await;
    assert_eq!(res.status(), StatusCode::OK);
}

#[test]
fn evidence_older_than_the_window_is_ignored_but_a_breach_never_is() {
    let day = 86_400;
    let now = 400 * day;
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    provider(&db, "p2");
    for i in 0..6 {
        db.insert_evidence(&row(&format!("a{i}"), "p1", EvidenceKind::RequestOk, now - 120 * day)).unwrap();
    }
    assert_eq!(reputation_of(&db, "p1", now).unwrap().samples, 0);
    db.insert_evidence(&row("b", "p2", EvidenceKind::Breach, now - 300 * day)).unwrap();
    assert_eq!(reputation_of(&db, "p2", now).unwrap().score, 0);
}

#[tokio::test]
async fn demo_reset_leaves_registered_providers_alone() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "mine");
    db.connection().execute("UPDATE providers SET is_seeded = 0", []).unwrap();
    record_evidence(&db, row("br", "mine", EvidenceKind::Breach, 1000), 1000).unwrap();
    let (state, router) = state_with(db, Router::new());
    dispatch_request(&router, Request::post("/v1/demo/reset-providers").body(Body::empty()).unwrap()).await;
    assert_eq!(kinds(&state, "mine").await, [EvidenceKind::Breach]);
    let db = state.db_mutex().lock().await;
    assert_eq!(stored(&db, "mine"), (0, 1));
}

#[test]
fn recompute_all_replaces_hand_set_scores_with_computed_ones() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "legacy");
    db.connection().execute("UPDATE providers SET trust_score = 97", []).unwrap();
    app_gateway::reputation::recompute_all(&db, 1000).unwrap();
    assert_eq!(stored(&db, "legacy").0, 50);
}

#[tokio::test]
async fn a_registered_provider_without_a_key_is_not_ready() {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "nokey");
    model(&db, "nokey");
    let (_state, router) = state_with(db, Router::new());
    let lb = get_json(&router, "/v1/providers/leaderboard").await;
    assert_eq!(lb["providers"][0]["ready"], false);
    let models = get_json(&router, "/v1/models").await;
    assert_eq!(models["data"][0]["ready"], false);
}

fn failing_upstream(status: StatusCode, body: &'static str) -> Router {
    Router::new().route("/v1/chat/completions", post(move || async move { (status, body) }))
}

async fn audit_error(upstream: Router) -> String {
    let db = Database::open_in_memory().unwrap();
    provider(&db, "p1");
    model(&db, "p1");
    let (_state, router) = state_with(db, upstream);
    let res = dispatch_request(&router, audit_request()).await;
    assert!(res.status().is_client_error(), "{}", res.status());
    String::from_utf8(to_bytes(res.into_body(), 1 << 20).await.unwrap().to_vec()).unwrap()
}

#[tokio::test]
async fn a_bad_model_id_shows_the_providers_reason_not_a_key_hint() {
    let msg = audit_error(failing_upstream(StatusCode::BAD_REQUEST, r#"{"error":{"message":"OpenRouter is not a valid model ID"}}"#)).await;
    assert!(msg.contains("HTTP 400") && msg.contains("not a valid model ID"), "{msg}");
    assert!(!msg.contains("API key"), "{msg}");
}

#[tokio::test]
async fn a_rejected_key_still_says_so() {
    let msg = audit_error(failing_upstream(StatusCode::UNAUTHORIZED, "no auth")).await;
    assert!(msg.contains("none is saved"), "{msg}");
}
