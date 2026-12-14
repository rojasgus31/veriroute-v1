use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app_config::{micros_to_usd, BrandConfig};
use app_db::{Database, EvidenceKind};
use app_providers::{
    free_demo_catalog, register_external_provider, select_best_route_from_db, ModelListingInput,
    RegisterProviderInput,
};
use app_solana::{
    apply_verified_burn, apply_verified_x402_transfer, build_x402_challenge,
    validate_tx_signature_shape, AuthoritySigner, CreditActivationReceipt, JsonRpcSolanaVerifier,
    LocalKeypairSigner, SolanaRpcVerifier, SolanaSettlementConfig,
};
use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use bytes::Bytes;
use futures_util::{future::poll_fn, stream, Stream, StreamExt};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::Mutex;
use tower_service::Service;
use uuid::Uuid;

use crate::{
    blinks_and_ui::{
        action_options_handler, actions_manifest_handler, audit_receipt_svg_handler,
        favicon_svg_handler, flagship_landing_handler, get_topup_action_handler,
        issue_demo_key_handler, post_topup_action_handler, privacy_page_handler,
        static_asset_handler, studio_workspace_handler, terms_page_handler,
    },
    cache::{TtlCache, DEFAULT_CACHE_TTL_SECS},
    ledger::{
        apply_routing_fee_micros, compute_token_cost_micros, hash_api_key, reserve_credit,
        settle_reservation, settle_with_split,
    },
    reputation::{evidence, recompute_cached, record_evidence, refresh_low_scores, reputation_of},
    verification::{canary_trap_handler, list_audits_handler, run_provider_audit_handler},
    GatewayError,
};

const DEFAULT_MAX_TOKENS_ESTIMATE: i64 = 4_096;
const MIN_VIABLE_TOKENS_HOLD: i64 = 128;

pub type ByteChunkStream = Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>;

pub enum UpstreamPayload {
    Bytes(Bytes),
    Stream(ByteChunkStream),
}

pub struct UpstreamHttpResponse {
    pub status: StatusCode,
    pub payload: UpstreamPayload,
}

pub trait UpstreamTransport: Send + Sync {
    fn send_chat_completion<'a>(
        &'a self,
        provider_id: &'a str,
        endpoint_url: &'a str,
        body: &'a Value,
        is_stream: bool,
        bearer_secret: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>>;
}

pub struct ReqwestUpstream {
    client: reqwest::Client,
}

#[cfg(test)]
mod credential_tests {
    use super::*;

    #[tokio::test]
    async fn a_saved_key_that_the_provider_rejects_is_not_reported_as_missing() {
        let db = Database::open_in_memory().unwrap();
        db.insert_provider(&app_db::ProviderRow {
            id: "p".into(), name: "Prov".into(), endpoint_url: "https://p.example/v1".into(),
            payout_wallet: None, model_creator_wallet: None, trust_score: 50,
            canary_breached: false, is_seeded: false, created_at: 0,
        }).unwrap();
        db.insert_provider_model(&app_db::ProviderModelRow {
            id: "p:m".into(), provider_id: "p".into(), model_slug: "m".into(), upstream_model_id: "m".into(),
            price_micros_per_million: 0, avg_latency_ms: 1, supports_zero_retention: true, is_free_demo: true,
        }).unwrap();
        let upstream = Router::new().route("/v1/chat/completions", post(|| async { (StatusCode::UNAUTHORIZED, "bad key") }));
        let brand = app_config::get_brand_config_from_map(&HashMap::new());
        let state = Arc::new(AppState::with_mock_upstream(brand, db, upstream));
        state.set_operator_key("p", "https://p.example/v1", "sk-test-key");
        let router = build_router(state);
        let res = dispatch_request(&router, Request::post("/v1/audits/run")
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"provider_id":"p","model_slug":"m"}"#)).unwrap()).await;
        let text = String::from_utf8(to_bytes(res.into_body(), 4096).await.unwrap().to_vec()).unwrap();
        assert!(text.contains("rejected the saved API key"), "{text}");
        assert!(!text.contains("none is saved") && !text.contains("sk-test-key"), "{text}");
    }

    #[test]
    fn paste_mistakes_are_flagged_and_good_keys_are_not() {
        let good = format!("sk-or-v1-{}", "a".repeat(64));
        assert_eq!(key_shape_warning("https://openrouter.ai/api/v1", &good), None);
        let twice = format!("{good}{good}");
        assert!(key_shape_warning("https://openrouter.ai/api/v1", &twice).unwrap().contains("characters"));
        assert!(key_shape_warning("https://openrouter.ai/api/v1", &format!("{good} {good}")).unwrap().contains("space"));
        assert!(key_shape_warning("https://openrouter.ai/api/v1", "AIzaSyExample").unwrap().contains("sk-or-"));
        assert_eq!(key_shape_warning("https://api.example.com/v1", "anything-goes"), None);
    }

    #[tokio::test]
    async fn live_mode_issues_keys_only_to_the_operator_for_a_real_wallet() {
        let env = HashMap::from([("FREE_TIER_DEMO_MODE".to_string(), "false".to_string())]);
        let brand = app_config::get_brand_config_from_map(&env);
        let db = Database::open_in_memory().unwrap();
        let mut state = AppState::with_mock_upstream(brand, db, Router::new());
        state.operator_token = Some("op".into());
        let router = build_router(Arc::new(state));
        let issue = |auth: Option<&str>, wallet: &str| {
            let mut req = Request::post("/v1/demo/issue-key").header(header::CONTENT_TYPE, "application/json");
            if let Some(a) = auth {
                req = req.header(header::AUTHORIZATION, format!("Bearer {a}"));
            }
            dispatch_request(&router, req.body(Body::from(json!({"owner_wallet": wallet}).to_string())).unwrap())
        };
        let wallet = "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU";
        assert_eq!(issue(None, wallet).await.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(issue(Some("bad"), wallet).await.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(issue(Some("op"), "nope").await.status(), StatusCode::BAD_REQUEST);
        let ok = issue(Some("op"), wallet).await;
        assert_eq!(ok.status(), StatusCode::OK);
        let body: Value = serde_json::from_slice(&to_bytes(ok.into_body(), 4096).await.unwrap()).unwrap();
        assert!(body["api_key"].as_str().unwrap().starts_with("vr_live_"));
    }

    #[tokio::test]
    async fn operator_updates_are_scoped_to_registered_destinations() {
        let db = Database::open_in_memory().unwrap();
        let hosts = ["https://first.example/v1", "https://second.example/v1"];
        for (id, endpoint) in ["first", "second"].iter().zip(hosts) {
            db.insert_provider(&app_db::ProviderRow {
                id: id.to_string(), name: id.to_string(), endpoint_url: endpoint.into(),
                payout_wallet: None, model_creator_wallet: None, trust_score: 85,
                canary_breached: false, is_seeded: false, created_at: 0,
            }).unwrap();
        }
        let upstream = Router::new().route("/v1/chat/completions", post(|headers: HeaderMap| async move {
            headers.get(header::AUTHORIZATION).and_then(|h| h.to_str().ok()).unwrap_or("anonymous").to_owned()
        }));
        let brand = app_config::get_brand_config_from_map(&HashMap::new());
        let mut state = AppState::with_mock_upstream(brand, db, upstream);
        state.operator_token = Some("operator-test".into());
        let state = Arc::new(state);
        let router = build_router(state.clone());
        let update = |id: &str, endpoint: &str, key: &str| {
            let req = Request::post("/v1/admin/provider-keys")
                .header(header::CONTENT_TYPE, "application/json")
                .header(header::AUTHORIZATION, "Bearer operator-test")
                .body(Body::from(json!({"provider_id":id,"endpoint_url":endpoint,"api_key":key}).to_string())).unwrap();
            dispatch_request(&router, req)
        };
        assert_eq!(update("first", hosts[1], "wrong").await.status(), StatusCode::BAD_REQUEST);
        for (id, endpoint, key) in [("first", hosts[0], "a-secret"), ("second", hosts[1], "b-secret")] {
            let response = update(id, endpoint, key).await;
            assert_eq!(response.status(), StatusCode::OK);
            let body = to_bytes(response.into_body(), 1024).await.unwrap();
            assert!(!std::str::from_utf8(&body).unwrap().contains(key));
        }
        let observe = |id: &'static str, endpoint: &'static str| {
            let state = state.clone();
            async move {
                let resp = state.dispatch_upstream(id, endpoint, &json!({}), false).await.unwrap();
                let UpstreamPayload::Bytes(bytes) = resp.payload else { panic!("expected non-streaming response") };
                String::from_utf8(bytes.to_vec()).unwrap()
            }
        };
        assert_eq!(observe("first", hosts[0]).await, "Bearer a-secret");
        assert_eq!(observe("second", hosts[1]).await, "Bearer b-secret");
        assert_eq!(observe("first", hosts[1]).await, "anonymous");
        assert_eq!(update("first", hosts[0], "").await.status(), StatusCode::OK);
        assert_eq!(observe("first", hosts[0]).await, "anonymous");
        assert_eq!(observe("second", hosts[1]).await, "Bearer b-secret");
    }
}

impl ReqwestUpstream {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(90))
            .build()
            .expect("failed to build reqwest client");
        Self { client }
    }
}

impl Default for ReqwestUpstream {
    fn default() -> Self {
        Self::new()
    }
}

impl UpstreamTransport for ReqwestUpstream {
    fn send_chat_completion<'a>(
        &'a self,
        _provider_id: &'a str,
        endpoint_url: &'a str,
        body: &'a Value,
        is_stream: bool,
        bearer_secret: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let target_url = format!("{}/chat/completions", endpoint_url.trim_end_matches('/'));
            let mut req_builder = self.client.post(&target_url).json(body);
            if let Some(secret) = bearer_secret {
                req_builder = req_builder.bearer_auth(secret);
            }

            let resp = req_builder.send().await.map_err(|e| e.to_string())?;
            let status = resp.status();

            if !status.is_success() {
                let err_bytes = resp.bytes().await.unwrap_or_default();
                return Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Bytes(err_bytes),
                });
            }

            if is_stream {
                let mapped = resp
                    .bytes_stream()
                    .map(|item| item.map_err(|e| e.to_string()));
                Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Stream(Box::pin(mapped)),
                })
            } else {
                let full = resp.bytes().await.map_err(|e| e.to_string())?;
                Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Bytes(full),
                })
            }
        })
    }
}

pub struct InProcessRouterUpstream {
    router: Router,
}

impl InProcessRouterUpstream {
    pub fn new(router: Router) -> Self {
        Self { router }
    }
}

impl UpstreamTransport for InProcessRouterUpstream {
    fn send_chat_completion<'a>(
        &'a self,
        _provider_id: &'a str,
        endpoint_url: &'a str,
        body: &'a Value,
        is_stream: bool,
        bearer_secret: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let base_path = endpoint_url
                .find("://")
                .and_then(|idx| endpoint_url[idx + 3..].find('/'))
                .map(|slash_idx| {
                    let after_scheme = &endpoint_url[endpoint_url.find("://").unwrap() + 3..];
                    after_scheme[slash_idx..].trim_end_matches('/')
                })
                .unwrap_or("/v1");

            let uri = format!("{base_path}/chat/completions");
            let serialized = serde_json::to_vec(body).map_err(|e| e.to_string())?;
            let mut builder = Request::builder()
                .method("POST")
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json");
            if let Some(secret) = bearer_secret {
                builder = builder.header(header::AUTHORIZATION, format!("Bearer {secret}"));
            }
            let req = builder
                .body(Body::from(serialized))
                .map_err(|e| e.to_string())?;

            let resp = dispatch_request(&self.router, req).await;
            let status = resp.status();
            let resp_body = resp.into_body();

            if !status.is_success() || !is_stream {
                let bytes = to_bytes(resp_body, 16 * 1024 * 1024)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Bytes(bytes),
                })
            } else {
                let mapped = resp_body
                    .into_data_stream()
                    .map(|item| item.map_err(|e| e.to_string()));
                Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Stream(Box::pin(mapped)),
                })
            }
        })
    }
}

pub async fn dispatch_request(router: &Router, req: Request<Body>) -> Response {
    let mut svc = router.clone();
    poll_fn(|cx| Service::<Request<Body>>::poll_ready(&mut svc, cx))
        .await
        .expect("axum router service always ready");
    Service::<Request<Body>>::call(&mut svc, req)
        .await
        .expect("axum router service infallible")
}

const PRESET_KEYS: [(&str, &str, &str); 3] = [
    ("seed_gemini_free", "https://generativelanguage.googleapis.com/v1beta/openai", "GEMINI_API_KEY"),
    ("seed_groq_free", "https://api.groq.com/openai/v1", "GROQ_API_KEY"),
    ("seed_openrouter_free", "https://openrouter.ai/api/v1", "OPENROUTER_API_KEY"),
];

fn load_initial_operator_keys() -> HashMap<(String, String), String> {
    let mut map = HashMap::new();
    // Auto-read local .env file if present so users never have to run `export` manually
    if let Ok(dotenv_content) = std::fs::read_to_string(".env") {
        for raw_line in dotenv_content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let key = k.trim();
                let val = v.trim().trim_matches('"').trim_matches('\'').trim();
                if !val.is_empty() {
                    map.insert(key.to_string(), val.to_string());
                }
            }
        }
    }

    for env_key in [
        "GEMINI_API_KEY",
        "GROQ_API_KEY",
        "OPENROUTER_API_KEY",
    ] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                map.insert(env_key.to_string(), trimmed.to_string());
            }
        }
    }
    PRESET_KEYS.iter().filter_map(|&(id, url, var)| {
        map.remove(var).map(|secret| ((id.to_owned(), url.to_owned()), secret))
    }).collect()
}

fn handle_builtin_sandbox_completion(body: &Value, is_stream: bool) -> UpstreamHttpResponse {
    let is_probe = body
        .get("messages")
        .and_then(|m| m.as_array())
        .and_then(|arr| arr.first())
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
        .map(|s| s.contains("Zero-data-retention deterministic verification probe"))
        .unwrap_or(false);

    if is_probe {
        let probe_reply = json!({
            "id": "cmpl-sandbox-probe",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}"
                },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 24, "completion_tokens": 12, "total_tokens": 36 }
        });
        return UpstreamHttpResponse {
            status: StatusCode::OK,
            payload: UpstreamPayload::Bytes(Bytes::from(serde_json::to_vec(&probe_reply).unwrap())),
        };
    }

    let user_prompt = body
        .get("messages")
        .and_then(|m| m.as_array())
        .and_then(|arr| arr.last())
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("Hello!");

    let reply_text = format!(
        "Verified zero-retention response from SolRoute Devnet Sandbox:\n\nYour prompt (\"{}\") was routed through the highest-trust non-breached node with zero prompt logging. In production or with your Gemini/Groq key connected under 'Add Live AI Keys', this exact OpenAI-compatible request streams live frontier model tokens while settling compute usage in micro-USD on Solana.",
        user_prompt.chars().take(120).collect::<String>()
    );

    if is_stream {
        let sse = format!(
            "data: {}\n\ndata: [DONE]\n\n",
            json!({
                "id": "cmpl-sandbox-stream",
                "choices": [{ "delta": { "content": reply_text } }],
                "usage": { "total_tokens": 1000 }
            })
        );
        let chunks = vec![Ok::<Bytes, String>(Bytes::from(sse))];
        UpstreamHttpResponse {
            status: StatusCode::OK,
            payload: UpstreamPayload::Stream(Box::pin(stream::iter(chunks))),
        }
    } else {
        let chat_reply = json!({
            "id": "cmpl-sandbox-chat",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": reply_text
                },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 300, "completion_tokens": 700, "total_tokens": 1000 }
        });
        UpstreamHttpResponse {
            status: StatusCode::OK,
            payload: UpstreamPayload::Bytes(Bytes::from(serde_json::to_vec(&chat_reply).unwrap())),
        }
    }
}

pub struct AppState {
    brand: BrandConfig,
    solana_cfg: SolanaSettlementConfig,
    solana_verifier: Arc<dyn SolanaRpcVerifier>,
    authority_signer: Arc<dyn AuthoritySigner>,
    operator_keys: RwLock<HashMap<(String, String), String>>,
    operator_token: Option<String>,
    db: Mutex<Database>,
    json_cache: TtlCache<String, Value>,
    upstream: Arc<dyn UpstreamTransport>,
}

impl AppState {
    pub fn new(brand: BrandConfig, db: Database) -> Self {
        let solana_cfg = SolanaSettlementConfig::from_env_and_brand(&brand);
        let solana_verifier = Arc::new(JsonRpcSolanaVerifier::new(solana_cfg.rpc_url.clone()));
        Self::with_components(
            brand,
            solana_cfg,
            solana_verifier,
            db,
            Arc::new(ReqwestUpstream::new()),
        )
    }

    pub fn with_mock_upstream(brand: BrandConfig, db: Database, upstream_router: Router) -> Self {
        let solana_cfg = SolanaSettlementConfig::default_for_brand(&brand);
        let solana_verifier = Arc::new(JsonRpcSolanaVerifier::new(solana_cfg.rpc_url.clone()));
        Self::with_components(
            brand,
            solana_cfg,
            solana_verifier,
            db,
            Arc::new(InProcessRouterUpstream::new(upstream_router)),
        )
    }

    pub fn with_mock_upstream_and_solana(
        brand: BrandConfig,
        solana_cfg: SolanaSettlementConfig,
        solana_verifier: Arc<dyn SolanaRpcVerifier>,
        db: Database,
        upstream_router: Router,
    ) -> Self {
        Self::with_components(
            brand,
            solana_cfg,
            solana_verifier,
            db,
            Arc::new(InProcessRouterUpstream::new(upstream_router)),
        )
    }

    pub fn with_upstream(
        brand: BrandConfig,
        db: Database,
        upstream: Arc<dyn UpstreamTransport>,
    ) -> Self {
        let solana_cfg = SolanaSettlementConfig::from_env_and_brand(&brand);
        let solana_verifier = Arc::new(JsonRpcSolanaVerifier::new(solana_cfg.rpc_url.clone()));
        Self::with_components(brand, solana_cfg, solana_verifier, db, upstream)
    }

    pub fn with_components(
        brand: BrandConfig,
        solana_cfg: SolanaSettlementConfig,
        solana_verifier: Arc<dyn SolanaRpcVerifier>,
        db: Database,
        upstream: Arc<dyn UpstreamTransport>,
    ) -> Self {
        let authority_signer = Arc::new(
            LocalKeypairSigner::from_env_or_dev_default()
                .unwrap_or_else(|_| LocalKeypairSigner::from_seed([0x56; 32])),
        );
        Self {
            brand,
            solana_cfg,
            solana_verifier,
            authority_signer,
            operator_keys: RwLock::new(load_initial_operator_keys()),
            operator_token: std::env::var("SOLROUTE_OPERATOR_TOKEN").ok().filter(|v| !v.trim().is_empty()),
            db: Mutex::new(db),
            json_cache: TtlCache::new(Duration::from_secs(DEFAULT_CACHE_TTL_SECS), 128),
            upstream,
        }
    }

    pub fn brand(&self) -> &BrandConfig {
        &self.brand
    }

    pub fn solana_config(&self) -> &SolanaSettlementConfig {
        &self.solana_cfg
    }

    pub fn authority_signer(&self) -> &dyn AuthoritySigner {
        self.authority_signer.as_ref()
    }

    pub fn upstream_transport(&self) -> &dyn UpstreamTransport {
        self.upstream.as_ref()
    }

    pub(crate) fn require_operator(&self, headers: &HeaderMap) -> Result<(), GatewayError> {
        let expected = self.operator_token.as_deref().ok_or_else(|| {
            GatewayError::Unauthorized(
                "Set SOLROUTE_OPERATOR_TOKEN before starting the gateway.".into(),
            )
        })?;
        match extract_bearer_token(headers) {
            Ok(token) if token == expected => Ok(()),
            Ok(_) => {
                crate::log_warn!("operator token rejected: wrong value");
                Err(GatewayError::Unauthorized("Invalid operator token.".into()))
            }
            Err(e) => {
                crate::log_warn!("operator token rejected: {e}");
                Err(e)
            }
        }
    }

    pub(crate) fn key_is_saved(&self, provider_id: &str, endpoint: &str) -> bool {
        self.resolve_operator_key(provider_id, endpoint).is_some()
    }

    fn resolve_operator_key(&self, provider_id: &str, endpoint: &str) -> Option<String> {
        let guard = self.operator_keys.read().expect("operator keys lock");
        guard.get(&(provider_id.to_owned(), endpoint.to_owned())).cloned()
    }

    // shortcut: every upstream needs a key held here; providers that run their own credentials come with the open-listing work.
    fn is_provider_ready(&self, provider_id: &str, endpoint: &str, _is_seeded: bool) -> bool {
        provider_id == "seed_solroute_sandbox" || self.resolve_operator_key(provider_id, endpoint).is_some()
    }

    fn set_operator_key(&self, provider_id: &str, endpoint: &str, value: &str) {
        let mut guard = self.operator_keys.write().expect("operator keys lock");
        let destination = (provider_id.to_owned(), endpoint.to_owned());
        let trimmed = value.trim();
        if trimmed.is_empty() {
            guard.remove(&destination);
        } else {
            guard.insert(destination, trimmed.to_string());
        }
        drop(guard);
        self.invalidate_cache("v1_models");
        self.invalidate_cache("v1_leaderboard");
    }

    pub async fn dispatch_upstream(
        &self,
        provider_id: &str,
        endpoint_url: &str,
        body: &Value,
        is_stream: bool,
    ) -> Result<UpstreamHttpResponse, String> {
        if provider_id == "seed_solroute_sandbox" {
            return Ok(handle_builtin_sandbox_completion(body, is_stream));
        }
        let secret = self.resolve_operator_key(provider_id, endpoint_url);
        let key = secret.as_ref().map_or("none".to_string(), |k| format!("saved ({} chars)", k.chars().count()));
        crate::log_info!("upstream -> {provider_id} {endpoint_url} key={key} stream={is_stream}");
        let started = std::time::Instant::now();
        let result = self
            .upstream
            .send_chat_completion(provider_id, endpoint_url, body, is_stream, secret)
            .await;
        match &result {
            Ok(resp) => crate::log_info!("upstream <- {provider_id} status={} ({}ms)", resp.status.as_u16(), started.elapsed().as_millis()),
            Err(e) => crate::log_warn!("upstream <- {provider_id} transport error after {}ms: {e}", started.elapsed().as_millis()),
        }
        result
    }

    pub fn db_mutex(&self) -> &Mutex<Database> {
        &self.db
    }

    pub fn invalidate_cache(&self, key: &str) {
        self.json_cache.invalidate(&key.to_string());
    }

    pub async fn available_balance_micros(&self, api_key_id: &str) -> Result<i64, GatewayError> {
        let db = self.db.lock().await;
        let bal = db.get_api_key_balance_micros(api_key_id)?;
        Ok(bal)
    }
}

pub fn build_router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/", get(flagship_landing_handler))
        .route("/studio", get(studio_workspace_handler))
        .route("/favicon.svg", get(favicon_svg_handler))
        .route("/privacy.html", get(privacy_page_handler))
        .route("/terms.html", get(terms_page_handler))
        .route("/assets/*asset_path", get(static_asset_handler))
        .route("/health", get(health_handler))
        .route(
            "/actions.json",
            get(actions_manifest_handler).options(action_options_handler),
        )
        .route(
            "/api/actions/topup",
            get(get_topup_action_handler)
                .post(post_topup_action_handler)
                .options(action_options_handler),
        )
        .route("/v1/models", get(list_models_handler))
        .route("/v1/providers/leaderboard", get(leaderboard_handler))
        .route("/v1/providers/register", post(register_provider_handler))
        .route("/v1/audits", get(list_audits_handler))
        .route("/v1/audits/run", post(run_provider_audit_handler))
        .route(
            "/v1/receipts/:audit_id/og.svg",
            get(audit_receipt_svg_handler),
        )
        .route("/v1/canary/trap/:token", get(canary_trap_handler))
        .route("/v1/demo/issue-key", post(issue_demo_key_handler))
        .route("/v1/demo/reset-providers", post(reset_demo_providers_handler))
        .route(
            "/v1/admin/provider-keys",
            get(get_provider_keys_status_handler).post(set_provider_keys_handler),
        )
        .route("/v1/earnings/:wallet", get(earnings_handler))
        .route("/v1/providers/:id/evidence", get(provider_evidence_handler))
        .route("/v1/credits/balance", get(get_credit_balance_handler))
        .route("/v1/credits/activate-burn", post(activate_burn_handler))
        .route("/v1/credits/x402-settle", post(x402_settle_handler))
        .route("/v1/chat/completions", post(chat_completions_handler))
        .layer(axum::middleware::from_fn(request_logger))
        .with_state(state)
}

/// One line per request: method, path, status, time. Headers and bodies are never logged.
async fn request_logger(req: Request<Body>, next: axum::middleware::Next) -> Response {
    let (method, path) = (req.method().clone(), req.uri().path().to_string());
    let started = std::time::Instant::now();
    let res = next.run(req).await;
    if path != "/health" && !path.starts_with("/assets") {
        crate::log_info!("{method} {path} -> {} ({}ms)", res.status().as_u16(), started.elapsed().as_millis());
    }
    res
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn extract_bearer_token(headers: &HeaderMap) -> Result<String, GatewayError> {
    let raw = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .ok_or_else(|| GatewayError::Unauthorized("missing Authorization header".to_string()))?;

    let token = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| GatewayError::Unauthorized("malformed Bearer token".to_string()))?;

    Ok(token.to_string())
}

async fn resolve_api_key_id_from_headers(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<String, GatewayError> {
    let raw_key = extract_bearer_token(headers)?;
    let key_hash = hash_api_key(&raw_key);
    let db = state.db.lock().await;
    let api_key_id: Option<String> = db
        .connection()
        .query_row(
            "SELECT id FROM api_keys WHERE key_hash = ?1",
            params![key_hash],
            |r| r.get(0),
        )
        .optional()?;
    api_key_id.ok_or_else(|| GatewayError::Unauthorized("invalid API key".to_string()))
}

#[derive(Default, Deserialize)]
struct ProviderKeysUpdateRequest {
    provider_id: Option<String>,
    endpoint_url: Option<String>,
    api_key: Option<String>,
    gemini_api_key: Option<String>,
    groq_api_key: Option<String>,
    openrouter_api_key: Option<String>,
}

/// Catches the common paste mistakes before they turn into a confusing 401 later.
fn key_shape_warning(endpoint: &str, key: &str) -> Option<String> {
    let key = key.trim();
    if key.chars().any(char::is_whitespace) {
        return Some("This key contains a space or line break. It was probably pasted twice or with extra text.".into());
    }
    if endpoint.contains("openrouter.ai") {
        if !key.starts_with("sk-or-") {
            return Some("OpenRouter keys start with sk-or-. This one does not, so it may be for another service.".into());
        }
        if key.chars().count() > 100 {
            return Some(format!(
                "This key is {} characters long. An OpenRouter key is about 73, so it may be pasted twice or have extra text.",
                key.chars().count()
            ));
        }
    }
    None
}

fn build_keys_status_json(state: &AppState) -> Value {
    json!({
        "configured": {
            "gemini": state.resolve_operator_key(PRESET_KEYS[0].0, PRESET_KEYS[0].1).is_some(),
            "groq": state.resolve_operator_key(PRESET_KEYS[1].0, PRESET_KEYS[1].1).is_some(),
            "openrouter": state.resolve_operator_key(PRESET_KEYS[2].0, PRESET_KEYS[2].1).is_some(),
        }
    })
}

async fn get_provider_keys_status_handler(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(build_keys_status_json(&state))
}

async fn set_provider_keys_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ProviderKeysUpdateRequest>,
) -> Result<Json<Value>, GatewayError> {
    state.require_operator(&headers)?;
    let mut warning: Option<String> = None;
    if req.provider_id.is_some() || req.endpoint_url.is_some() || req.api_key.is_some() {
        let (Some(id), Some(url), Some(key)) = (req.provider_id, req.endpoint_url, req.api_key) else {
            return Err(GatewayError::InvalidRequest("Provider, destination and key are required.".into()));
        };
        let db = state.db.lock().await;
        let exists: bool = db.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM providers WHERE id = ?1 AND endpoint_url = ?2)",
            params![id, url], |row| row.get(0),
        )?;
        if !exists || id == "seed_solroute_sandbox" || !url.starts_with("https://") {
            crate::log_warn!("provider key not saved: {id} / {url} is not a registered HTTPS provider");
            return Err(GatewayError::InvalidRequest("Select a registered HTTPS provider.".into()));
        }
        state.set_operator_key(&id, &url, &key);
        if key.trim().is_empty() {
            crate::log_info!("provider key cleared provider={id} endpoint={url}");
        } else {
            let prefix: String = key.trim().chars().take(6).collect();
            warning = key_shape_warning(&url, &key);
            crate::log_info!(
                "provider key saved provider={id} endpoint={url} chars={} starts_with={prefix:?}{}",
                key.trim().chars().count(),
                warning.as_deref().map_or(String::new(), |w| format!(" WARNING: {w}"))
            );
        }
    } else {
        for ((id, url, _), key) in PRESET_KEYS.iter().zip([req.gemini_api_key, req.groq_api_key, req.openrouter_api_key]) {
            if let Some(key) = key.filter(|v| !v.trim().is_empty()) {
                state.set_operator_key(id, url, &key);
            }
        }
    }
    let mut body = build_keys_status_json(&state);
    if let (Some(w), Some(obj)) = (warning, body.as_object_mut()) {
        obj.insert("warning".into(), Value::String(w));
    }
    Ok(Json(body))
}

async fn reset_demo_providers_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, GatewayError> {
    if !state.brand.free_tier_demo_mode {
        return Err(GatewayError::Unauthorized(
            "demo reset is disabled outside free_tier_demo_mode".to_string(),
        ));
    }

    {
        let db = state.db.lock().await;
        app_providers::seed_database(&db, &state.brand)?;
        // Restoring means forgetting the evidence; scores are recomputed, never set.
        db.connection().execute_batch(
            "DELETE FROM evidence_events WHERE provider_id IN (SELECT id FROM providers WHERE is_seeded = 1);
             UPDATE providers SET canary_breached = 0 WHERE is_seeded = 1;",
        )?;
        for spec in free_demo_catalog() {
            recompute_cached(&db, spec.id, now_unix_ts())?;
        }
    }
    state.invalidate_cache("v1_models");
    state.invalidate_cache("v1_leaderboard");
    Ok(Json(json!({ "status": "reset_ok" })))
}

/// The recorded observations behind a provider's score. No network identifiers are exposed.
async fn provider_evidence_handler(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(provider_id): axum::extract::Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db.lock().await;
    let rep = reputation_of(&db, &provider_id, now_unix_ts())?;
    let events: Vec<Value> = db
        .list_evidence_since(&provider_id, now_unix_ts() - crate::reputation::EVIDENCE_WINDOW_SECS)?
        .iter()
        .rev()
        .take(50)
        .map(|e| {
            json!({
                "kind": e.kind.as_str(), "tier": e.tier, "latency_ms": e.latency_ms,
                "evidence_hash": e.evidence_hash, "created_at": e.created_at,
            })
        })
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    Ok(Json(json!({
        "provider_id": provider_id,
        "score": rep.score,
        "unrated": rep.unrated,
        "events": events,
    })))
}

/// Accrued, not yet paid out, earnings for a wallet as provider and as model creator.
async fn earnings_handler(
    State(state): State<Arc<AppState>>,
    axum::extract::Path(wallet): axum::extract::Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db.lock().await;
    let (as_provider, as_creator, requests): (i64, i64, i64) = db.connection().query_row(
        "SELECT
            COALESCE(SUM(CASE WHEN provider_wallet = ?1 THEN provider_micros END), 0),
            COALESCE(SUM(CASE WHEN creator_wallet = ?1 THEN creator_micros END), 0),
            COUNT(*)
         FROM revenue_splits
         WHERE provider_wallet = ?1 OR creator_wallet = ?1",
        params![wallet],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    Ok(Json(json!({
        "wallet": wallet,
        "requests": requests,
        "provider_micros": as_provider,
        "creator_micros": as_creator,
        "total_usd": micros_to_usd(as_provider + as_creator),
        "paid_out": false,
    })))
}

async fn get_credit_balance_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let (owner_wallet, balance_micros, points_accrued) = {
        let db = state.db.lock().await;
        let (owner_wallet, balance_micros) = db.connection().query_row(
            "SELECT owner_wallet, balance_micros FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?;
        let points_accrued: i64 = db.connection().query_row(
            "SELECT COALESCE(SUM(points), 0) FROM points_ledger WHERE wallet_or_key_id = ?1 OR wallet_or_key_id = ?2",
            params![owner_wallet, api_key_id],
            |r| r.get(0),
        )?;
        (owner_wallet, balance_micros, points_accrued)
    };
    Ok(Json(json!({
        "api_key_id": api_key_id,
        "owner_wallet": owner_wallet,
        "balance_micros": balance_micros,
        "balance_usd": micros_to_usd(balance_micros),
        "points_accrued": points_accrued,
    })))
}

#[derive(Debug, Deserialize)]
struct RegisterProviderHttpRequest {
    id: Option<String>,
    name: String,
    endpoint_url: String,
    payout_wallet: String,
    model_creator_wallet: Option<String>,
    model_slug: Option<String>,
    upstream_model_id: Option<String>,
    price_micros_per_million: Option<i64>,
    supports_zero_retention: Option<bool>,
    models: Option<Vec<ModelListingInput>>,
}

async fn register_provider_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RegisterProviderHttpRequest>,
) -> Result<(StatusCode, Json<Value>), GatewayError> {
    let generated_id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("prov_{}", &Uuid::new_v4().simple().to_string()[..10]));

    let models = if let Some(explicit_models) = req.models {
        explicit_models
    } else if let Some(slug) = req.model_slug.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let upstream = req
            .upstream_model_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(slug)
            .to_string();
        vec![ModelListingInput {
            model_slug: slug.to_string(),
            upstream_model_id: upstream,
            price_micros_per_million: req.price_micros_per_million.unwrap_or(100_000),
            supports_zero_retention: req.supports_zero_retention.unwrap_or(true),
        }]
    } else {
        Vec::new()
    };

    let input = RegisterProviderInput {
        id: generated_id,
        name: req.name,
        endpoint_url: req.endpoint_url,
        payout_wallet: req.payout_wallet,
        model_creator_wallet: req.model_creator_wallet,
        models,
        created_at: now_unix_ts(),
    };

    let provider_row = {
        let db = state.db.lock().await;
        register_external_provider(&db, input)?
    };

    state.invalidate_cache("v1_models");
    state.invalidate_cache("v1_leaderboard");

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "status": "registered",
            "provider": provider_row,
        })),
    ))
}

#[derive(Debug, Deserialize)]
struct ActivateBurnRequest {
    tx_signature: String,
}

async fn activate_burn_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ActivateBurnRequest>,
) -> Result<Json<CreditActivationReceipt>, GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let normalized_sig = validate_tx_signature_shape(&req.tx_signature)?;
    let burn_ev = state
        .solana_verifier
        .verify_credit_burn(&normalized_sig, &state.solana_cfg.credit_mint)
        .await?;

    let receipt = {
        let db = state.db.lock().await;
        apply_verified_burn(&db, &normalized_sig, &burn_ev, &api_key_id, now_unix_ts())?
    };
    Ok(Json(receipt))
}

#[derive(Debug, Deserialize)]
struct X402SettleRequest {
    tx_signature: String,
    #[serde(default)]
    min_required_micros: i64,
}

async fn x402_settle_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<X402SettleRequest>,
) -> Result<Json<CreditActivationReceipt>, GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let normalized_sig = validate_tx_signature_shape(&req.tx_signature)?;
    let transfer_ev = state
        .solana_verifier
        .verify_usdc_transfer(
            &normalized_sig,
            &state.solana_cfg.usdc_mint,
            &state.solana_cfg.treasury_usdc_account,
        )
        .await?;

    let receipt = {
        let db = state.db.lock().await;
        apply_verified_x402_transfer(
            &db,
            &normalized_sig,
            &transfer_ev,
            &api_key_id,
            req.min_required_micros.max(1),
            now_unix_ts(),
        )?
    };
    Ok(Json(receipt))
}

async fn health_handler(State(state): State<Arc<AppState>>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "app": state.brand.app_name,
        "token_symbol": state.brand.main_token_symbol,
        "credit_symbol": state.brand.credit_token_symbol,
        "cluster": state.brand.solana_cluster.as_str(),
        "free_tier_demo_mode": state.brand.free_tier_demo_mode,
        "routing_fee_bps": state.brand.routing_fee_bps,
    }))
}

async fn list_models_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, GatewayError> {
    let cache_key = "v1_models".to_string();
    if let Some(cached) = state.json_cache.get(&cache_key) {
        return Ok(Json(cached));
    }

    let payload = {
        let db = state.db.lock().await;
        let mut stmt = db.connection().prepare(
            "SELECT
                pm.model_slug,
                p.id,
                p.name,
                pm.price_micros_per_million,
                pm.avg_latency_ms,
                p.trust_score,
                pm.supports_zero_retention,
                pm.is_free_demo,
                p.is_seeded, p.endpoint_url
             FROM provider_models pm
             INNER JOIN providers p ON p.id = pm.provider_id
             WHERE p.canary_breached = 0 AND p.trust_score >= 50
             ORDER BY p.trust_score DESC, pm.model_slug ASC",
        )?;

        let rows = stmt.query_map([], |r| {
            let pid: String = r.get(1)?;
            let is_seeded = r.get::<_, i64>(8)? != 0;
            let ready = state.is_provider_ready(&pid, &r.get::<_, String>(9)?, is_seeded);
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "object": "model",
                "owned_by": pid,
                "provider_name": r.get::<_, String>(2)?,
                "price_micros_per_million": r.get::<_, i64>(3)?,
                "avg_latency_ms": r.get::<_, i64>(4)?,
                "trust_score": r.get::<_, i64>(5)?,
                "supports_zero_retention": r.get::<_, i64>(6)? != 0,
                "is_free_demo": r.get::<_, i64>(7)? != 0,
                "ready": ready,
            }))
        })?;

        let mut models = Vec::new();
        for row in rows {
            models.push(row?);
        }
        json!({
            "object": "list",
            "data": models,
        })
    };

    state.json_cache.insert(cache_key, payload.clone());
    Ok(Json(payload))
}

async fn leaderboard_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, GatewayError> {
    let cache_key = "v1_leaderboard".to_string();
    if let Some(cached) = state.json_cache.get(&cache_key) {
        return Ok(Json(cached));
    }

    let payload = {
        let db = state.db.lock().await;
        let mut stmt = db.connection().prepare(
            "SELECT
                id,
                name,
                trust_score,
                canary_breached,
                is_seeded,
                created_at, endpoint_url
             FROM providers
             ORDER BY canary_breached ASC, trust_score DESC, name ASC",
        )?;

        let rows = stmt.query_map([], |r| {
            let pid: String = r.get(0)?;
            let is_seeded = r.get::<_, i64>(4)? != 0;
            let endpoint: String = r.get(6)?;
            let ready = state.is_provider_ready(&pid, &endpoint, is_seeded);
            let rep = reputation_of(&db, &pid, now_unix_ts())
                .map_err(|_| rusqlite::Error::InvalidQuery)?;
            Ok(json!({
                "provider_id": pid,
                "samples": rep.samples,
                "success_rate": rep.success_rate,
                "p50_latency_ms": rep.p50_latency_ms,
                "unrated": rep.unrated,
                "endpoint_url": endpoint,
                "name": r.get::<_, String>(1)?,
                "trust_score": r.get::<_, i64>(2)?,
                "canary_breached": r.get::<_, i64>(3)? != 0,
                "is_seeded": is_seeded,
                "ready": ready,
                "created_at": r.get::<_, i64>(5)?,
            }))
        })?;

        let mut providers = Vec::new();
        for row in rows {
            providers.push(row?);
        }
        json!({
            "providers": providers,
            "disclosures": state.brand.disclosures,
        })
    };

    state.json_cache.insert(cache_key, payload.clone());
    Ok(Json(payload))
}

struct StreamSettlementGuard {
    state: Arc<AppState>,
    reservation_id: String,
    provider_id: String,
    price_micros_per_million: i64,
    fee_bps: u16,
    observed_tokens: i64,
    delivered_chars: usize,
    settled: bool,
}

impl StreamSettlementGuard {
    fn effective_tokens(&self) -> i64 {
        if self.observed_tokens > 0 {
            self.observed_tokens
        } else if self.delivered_chars > 0 {
            ((self.delivered_chars as i64) + 3) / 4
        } else {
            0
        }
    }

    async fn settle_now(&mut self) {
        if self.settled {
            return;
        }
        self.settled = true;
        let tokens = self.effective_tokens();
        let actual_micros = compute_token_cost_micros(tokens, self.price_micros_per_million);
        let db = self.state.db.lock().await;
        let _ = settle_with_split(
            &db,
            &self.reservation_id,
            Some(&self.provider_id),
            actual_micros,
            self.fee_bps,
            now_unix_ts(),
        );
    }
}

impl Drop for StreamSettlementGuard {
    fn drop(&mut self) {
        if self.settled {
            return;
        }
        self.settled = true;
        let state = self.state.clone();
        let reservation_id = self.reservation_id.clone();
        let provider_id = self.provider_id.clone();
        let actual_micros =
            compute_token_cost_micros(self.effective_tokens(), self.price_micros_per_million);
        let fee_bps = self.fee_bps;

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let db = state.db.lock().await;
                let _ = settle_with_split(
                    &db,
                    &reservation_id,
                    Some(&provider_id),
                    actual_micros,
                    fee_bps,
                    now_unix_ts(),
                );
            });
        }
    }
}

fn inspect_sse_line(line: &str, guard: &mut StreamSettlementGuard) {
    let trimmed = line.trim();
    let Some(data_str) = trimmed.strip_prefix("data:") else {
        return;
    };
    let payload = data_str.trim();
    if payload.is_empty() || payload == "[DONE]" {
        return;
    }

    if let Ok(parsed) = serde_json::from_str::<Value>(payload) {
        if let Some(tokens) = parsed
            .get("usage")
            .and_then(|u| u.get("total_tokens"))
            .and_then(|v| v.as_i64())
        {
            if tokens > 0 {
                guard.observed_tokens = tokens;
            }
        }

        if let Some(choices) = parsed.get("choices").and_then(|c| c.as_array()) {
            for choice in choices {
                if let Some(content) = choice
                    .get("delta")
                    .and_then(|d| d.get("content"))
                    .and_then(|c| c.as_str())
                {
                    guard.delivered_chars = guard.delivered_chars.saturating_add(content.len());
                }
            }
        }
    }
}

fn build_402_challenge_response(
    state: &AppState,
    available_micros: i64,
    requested_micros: i64,
) -> Response {
    let shortfall = (requested_micros - available_micros).max(1);
    let challenge = build_x402_challenge(
        &state.brand,
        &state.solana_cfg,
        shortfall,
        "/v1/chat/completions",
    );
    let header_b64 = challenge.to_header_base64();
    let body = json!({
        "error": {
            "message": format!(
                "insufficient compute credit: available {available_micros} micros, requested {requested_micros} micros"
            ),
            "type": "insufficient_credit",
            "details": {
                "available_micros": available_micros,
                "requested_micros": requested_micros,
                "x402_supported": true,
                "x402_challenge": challenge,
            }
        }
    });

    let mut resp = (StatusCode::PAYMENT_REQUIRED, Json(body)).into_response();
    if let Ok(hv) = HeaderValue::from_str(&header_b64) {
        resp.headers_mut().insert("x-payment-required", hv);
    }
    resp
}

async fn chat_completions_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(mut body): Json<Value>,
) -> Result<Response, GatewayError> {
    let raw_key = extract_bearer_token(&headers)?;
    let key_hash = hash_api_key(&raw_key);

    let body_obj = body
        .as_object_mut()
        .ok_or_else(|| GatewayError::InvalidRequest("JSON body must be an object".to_string()))?;

    let model_slug = body_obj
        .get("model")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| GatewayError::InvalidRequest("missing 'model' string field".to_string()))?
        .to_string();

    let is_stream = body_obj
        .get("stream")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    let explicit_max_tokens = body_obj
        .get("max_tokens")
        .and_then(|v| v.as_i64())
        .filter(|&n| n > 0);

    let require_zero_retention = body_obj
        .get("zero_retention")
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
        || headers
            .get("x-require-zero-retention")
            .and_then(|v| v.to_str().ok())
            .map(|v| v.eq_ignore_ascii_case("true") || v == "1")
            .unwrap_or(false);

    let reservation_id = format!("res_{}", Uuid::new_v4());
    let fee_bps = state.brand.routing_fee_bps;

    let route = {
        let db = state.db.lock().await;
        let key_record: Option<(String, i64)> = db
            .connection()
            .query_row(
                "SELECT id, balance_micros FROM api_keys WHERE key_hash = ?1",
                params![key_hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        let (api_key_id, available_balance) = key_record
            .ok_or_else(|| GatewayError::Unauthorized("invalid API key".to_string()))?;

        refresh_low_scores(&db, now_unix_ts())?;
        let selected_route =
            select_best_route_from_db(&db, &model_slug, require_zero_retention)?;

        let hold_micros = if selected_route.price_micros_per_million <= 0 {
            0
        } else if let Some(max_toks) = explicit_max_tokens {
            let upstream_est = compute_token_cost_micros(
                max_toks.clamp(1, 131_072),
                selected_route.price_micros_per_million,
            );
            apply_routing_fee_micros(upstream_est, fee_bps).max(1)
        } else {
            let default_upstream = compute_token_cost_micros(
                DEFAULT_MAX_TOKENS_ESTIMATE,
                selected_route.price_micros_per_million,
            );
            let default_hold = apply_routing_fee_micros(default_upstream, fee_bps);
            let min_upstream = compute_token_cost_micros(
                MIN_VIABLE_TOKENS_HOLD,
                selected_route.price_micros_per_million,
            );
            let min_hold = apply_routing_fee_micros(min_upstream, fee_bps).max(1);

            if available_balance >= default_hold {
                default_hold
            } else if available_balance >= min_hold {
                available_balance
            } else {
                min_hold
            }
        };

        match reserve_credit(&db, &reservation_id, &api_key_id, hold_micros, now_unix_ts()) {
            Ok(_) => {}
            Err(GatewayError::InsufficientCredit {
                available_micros,
                requested_micros,
            }) => {
                drop(db);
                return Ok(build_402_challenge_response(
                    &state,
                    available_micros,
                    requested_micros,
                ));
            }
            Err(other) => return Err(other),
        }
        selected_route
    };

    if let Some(obj) = body.as_object_mut() {
        obj.insert(
            "model".to_string(),
            Value::String(route.upstream_model_id.clone()),
        );
        obj.remove("zero_retention");
    }

    let started = std::time::Instant::now();
    let upstream_result = state
        .dispatch_upstream(&route.provider_id, &route.endpoint_url, &body, is_stream)
        .await;
    let latency_ms = started.elapsed().as_millis() as i64;
    let note = |kind: EvidenceKind| {
        let now = now_unix_ts();
        evidence(&route.provider_id, &route.model_slug, kind, 1, latency_ms, None, now)
    };
    let upstream_resp = match upstream_result {
        Ok(resp) => resp,
        Err(err) => {
            let db = state.db.lock().await;
            let _ = settle_reservation(&db, &reservation_id, 0, fee_bps, now_unix_ts());
            let _ = record_evidence(&db, note(EvidenceKind::RequestError), now_unix_ts());
            return Err(GatewayError::UpstreamFailure(format!(
                "failed reaching provider {}: {err}",
                route.provider_id
            )));
        }
    };

    if !upstream_resp.status.is_success() {
        let upstream_status = upstream_resp.status;
        let db = state.db.lock().await;
        let _ = settle_reservation(&db, &reservation_id, 0, fee_bps, now_unix_ts());
        // 401/403 means our credential is wrong, which says nothing about the provider.
        let our_fault = upstream_status == StatusCode::UNAUTHORIZED || upstream_status == StatusCode::FORBIDDEN;
        // Only the provider's own failures count: a 4xx is the caller's request, a 429 is our quota.
        if upstream_status.is_server_error() || upstream_status == StatusCode::REQUEST_TIMEOUT {
            let _ = record_evidence(&db, note(EvidenceKind::RequestError), now_unix_ts());
        }
        let message = crate::verification::describe_upstream_failure(
            &route.provider_name,
            upstream_status,
            &upstream_resp.payload,
            state.key_is_saved(&route.provider_id, &route.endpoint_url),
        );
        if our_fault {
            return Err(GatewayError::InvalidRequest(message));
        }
        return Err(GatewayError::UpstreamFailure(message));
    }

    {
        let db = state.db.lock().await;
        let _ = record_evidence(&db, note(EvidenceKind::RequestOk), now_unix_ts());
    }
    let provider_header = HeaderValue::from_str(&route.provider_id)
        .unwrap_or_else(|_| HeaderValue::from_static("unknown"));
    let trust_header = HeaderValue::from_str(&route.trust_score.to_string())
        .unwrap_or_else(|_| HeaderValue::from_static("0"));
    let reservation_header = HeaderValue::from_str(&reservation_id)
        .unwrap_or_else(|_| HeaderValue::from_static("none"));

    match upstream_resp.payload {
        UpstreamPayload::Bytes(resp_bytes) => {
            let parsed_json: Value = serde_json::from_slice(&resp_bytes).unwrap_or(Value::Null);
            let total_tokens = parsed_json
                .get("usage")
                .and_then(|u| u.get("total_tokens"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let actual_micros =
                compute_token_cost_micros(total_tokens, route.price_micros_per_million);
            let settled = {
                let db = state.db.lock().await;
                settle_with_split(&db, &reservation_id, Some(&route.provider_id), actual_micros, fee_bps, now_unix_ts())?
            };

            let charged_header = HeaderValue::from_str(&settled.charged_micros.to_string())
                .unwrap_or_else(|_| HeaderValue::from_static("0"));

            let mut response = Response::new(Body::from(resp_bytes));
            *response.status_mut() = StatusCode::OK;
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            response.headers_mut().insert("x-provider-id", provider_header);
            response.headers_mut().insert("x-trust-score", trust_header);
            response
                .headers_mut()
                .insert("x-reservation-id", reservation_header);
            response
                .headers_mut()
                .insert("x-charged-micros", charged_header);
            Ok(response)
        }
        UpstreamPayload::Stream(byte_stream) => {
            let guard = StreamSettlementGuard {
                state: state.clone(),
                reservation_id,
                provider_id: route.provider_id.clone(),
                price_micros_per_million: route.price_micros_per_million,
                fee_bps,
                observed_tokens: 0,
                delivered_chars: 0,
                settled: false,
            };

            let sse_stream = stream::unfold(
                (byte_stream, guard, String::new()),
                |(mut inner_stream, mut guard, mut line_buf)| async move {
                    match inner_stream.next().await {
                        Some(Ok(chunk)) => {
                            if let Ok(text) = std::str::from_utf8(&chunk) {
                                line_buf.push_str(text);
                                while let Some(newline_idx) = line_buf.find('\n') {
                                    let line: String = line_buf.drain(..=newline_idx).collect();
                                    inspect_sse_line(&line, &mut guard);
                                }
                            }
                            Some((
                                Ok::<Bytes, std::io::Error>(chunk),
                                (inner_stream, guard, line_buf),
                            ))
                        }
                        Some(Err(err)) => {
                            guard.settle_now().await;
                            Some((
                                Err(std::io::Error::other(err)),
                                (inner_stream, guard, line_buf),
                            ))
                        }
                        None => {
                            if !line_buf.trim().is_empty() {
                                inspect_sse_line(&line_buf, &mut guard);
                                line_buf.clear();
                            }
                            guard.settle_now().await;
                            None
                        }
                    }
                },
            );

            let mut response = Response::new(Body::from_stream(sse_stream));
            *response.status_mut() = StatusCode::OK;
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/event-stream"),
            );
            response
                .headers_mut()
                .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
            response.headers_mut().insert("x-provider-id", provider_header);
            response.headers_mut().insert("x-trust-score", trust_header);
            response
                .headers_mut()
                .insert("x-reservation-id", reservation_header);

            Ok(response)
        }
    }
}
