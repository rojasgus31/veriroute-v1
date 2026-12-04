use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app_config::BrandConfig;
use app_db::Database;
use app_providers::select_best_route_from_db;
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
        get_topup_action_handler, issue_demo_key_handler, post_topup_action_handler,
        truth_board_index_handler,
    },
    cache::{TtlCache, DEFAULT_CACHE_TTL_SECS},
    ledger::{
        apply_routing_fee_micros, compute_token_cost_micros, hash_api_key, reserve_credit,
        settle_reservation,
    },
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
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>>;
}

pub struct ReqwestUpstream {
    client: reqwest::Client,
}

impl ReqwestUpstream {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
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
        provider_id: &'a str,
        endpoint_url: &'a str,
        body: &'a Value,
        is_stream: bool,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let target_url = format!("{}/chat/completions", endpoint_url.trim_end_matches('/'));
            let mut req_builder = self.client.post(&target_url).json(body);
            if let Some(secret) = resolve_upstream_api_key(provider_id) {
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
            let req = Request::builder()
                .method("POST")
                .uri(uri)
                .header(header::CONTENT_TYPE, "application/json")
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

pub struct AppState {
    brand: BrandConfig,
    solana_cfg: SolanaSettlementConfig,
    solana_verifier: Arc<dyn SolanaRpcVerifier>,
    authority_signer: Arc<dyn AuthoritySigner>,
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
        .route("/", get(truth_board_index_handler))
        .route("/health", get(health_handler))
        .route("/actions.json", get(actions_manifest_handler).options(action_options_handler))
        .route(
            "/api/actions/topup",
            get(get_topup_action_handler)
                .post(post_topup_action_handler)
                .options(action_options_handler),
        )
        .route("/v1/models", get(list_models_handler))
        .route("/v1/providers/leaderboard", get(leaderboard_handler))
        .route("/v1/audits", get(list_audits_handler))
        .route("/v1/audits/run", post(run_provider_audit_handler))
        .route("/v1/receipts/:audit_id/og.svg", get(audit_receipt_svg_handler))
        .route("/v1/canary/trap/:token", get(canary_trap_handler))
        .route("/v1/demo/issue-key", post(issue_demo_key_handler))
        .route("/v1/credits/activate-burn", post(activate_burn_handler))
        .route("/v1/credits/x402-settle", post(x402_settle_handler))
        .route("/v1/chat/completions", post(chat_completions_handler))
        .with_state(state)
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

fn resolve_upstream_api_key(provider_id: &str) -> Option<String> {
    let env_name = match provider_id {
        "seed_openrouter_free" | "openrouter-free" => "OPENROUTER_API_KEY",
        "seed_groq_free" | "groq-free" => "GROQ_API_KEY",
        "seed_gemini_free" | "gemini-free" => "GEMINI_API_KEY",
        _ => "UPSTREAM_API_KEY",
    };
    std::env::var(env_name)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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
                pm.is_free_demo
             FROM provider_models pm
             INNER JOIN providers p ON p.id = pm.provider_id
             WHERE p.canary_breached = 0
             ORDER BY pm.model_slug ASC, p.trust_score DESC",
        )?;

        let rows = stmt.query_map([], |r| {
            Ok(json!({
                "id": r.get::<_, String>(0)?,
                "object": "model",
                "owned_by": r.get::<_, String>(1)?,
                "provider_name": r.get::<_, String>(2)?,
                "price_micros_per_million": r.get::<_, i64>(3)?,
                "avg_latency_ms": r.get::<_, i64>(4)?,
                "trust_score": r.get::<_, i64>(5)?,
                "supports_zero_retention": r.get::<_, i64>(6)? != 0,
                "is_free_demo": r.get::<_, i64>(7)? != 0,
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
                created_at
             FROM providers
             ORDER BY canary_breached ASC, trust_score DESC, name ASC",
        )?;

        let rows = stmt.query_map([], |r| {
            Ok(json!({
                "provider_id": r.get::<_, String>(0)?,
                "name": r.get::<_, String>(1)?,
                "trust_score": r.get::<_, i64>(2)?,
                "canary_breached": r.get::<_, i64>(3)? != 0,
                "is_seeded": r.get::<_, i64>(4)? != 0,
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
        let _ = settle_reservation(
            &db,
            &self.reservation_id,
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
        let actual_micros =
            compute_token_cost_micros(self.effective_tokens(), self.price_micros_per_million);
        let fee_bps = self.fee_bps;

        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            handle.spawn(async move {
                let db = state.db.lock().await;
                let _ = settle_reservation(
                    &db,
                    &reservation_id,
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

    let upstream_resp = match state
        .upstream
        .send_chat_completion(&route.provider_id, &route.endpoint_url, &body, is_stream)
        .await
    {
        Ok(resp) => resp,
        Err(err) => {
            let db = state.db.lock().await;
            let _ = settle_reservation(&db, &reservation_id, 0, fee_bps, now_unix_ts());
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
        return Err(GatewayError::UpstreamFailure(format!(
            "provider {} returned status {upstream_status}",
            route.provider_id
        )));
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
            {
                let db = state.db.lock().await;
                settle_reservation(&db, &reservation_id, actual_micros, fee_bps, now_unix_ts())?;
            }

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
            Ok(response)
        }
        UpstreamPayload::Stream(byte_stream) => {
            let guard = StreamSettlementGuard {
                state: state.clone(),
                reservation_id,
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
