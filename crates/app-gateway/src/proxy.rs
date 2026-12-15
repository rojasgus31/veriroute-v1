use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, SocketAddr};
use std::pin::Pin;
use std::sync::{Arc, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use app_config::{micros_to_usd, BrandConfig};
use app_db::{ApiKeyRow, Database, PaymentChannelRow};
use app_providers::{
    free_demo_catalog, register_external_provider, select_best_route_from_db, ModelListingInput,
    RegisterProviderInput,
};
use app_solana::{
    apply_verified_burn, apply_verified_x402_transfer, build_usdc_topup_wire_tx,
    build_x402_challenge, decode_pubkey_32, derive_associated_token_address,
    validate_tx_signature_shape, verify_and_claim_channel_voucher, AuthoritySigner,
    ChannelAccountState, CreditActivationReceipt, JsonRpcSolanaVerifier, LocalKeypairSigner,
    SignedChannelVoucher, SolanaError, SolanaRpcVerifier, SolanaSettlementConfig,
    SPL_TOKEN_PROGRAM_ID,
};
use axum::{
    body::{to_bytes, Body},
    extract::{ConnectInfo, State},
    http::{header, HeaderMap, HeaderValue, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use bytes::{Bytes, BytesMut};
use futures_util::{future::poll_fn, stream, Stream, StreamExt};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::sync::{Mutex, Semaphore};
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
        settle_reservation_for_provider, MODEL_CREATOR_ROYALTY_BPS,
    },
    marketplace,
    verification::{
        canary_trap_handler, list_audits_handler, run_provider_audit_handler,
        solve_challenge_from_prompt,
    },
    GatewayError,
};

const DEFAULT_MAX_TOKENS_ESTIMATE: i64 = 4_096;
const MIN_VIABLE_TOKENS_HOLD: i64 = 128;
const MARKETPLACE_SESSION_SECS: i64 = 24 * 60 * 60;
pub(crate) const MARKETPLACE_HOUR_SECS: i64 = 60 * 60;
pub(crate) const MARKETPLACE_UPSTREAM_TIMEOUT: Duration = Duration::from_secs(60);
const MARKETPLACE_RESPONSE_LIMIT: usize = 2 * 1024 * 1024;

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

    fn send_marketplace_completion<'a>(
        &'a self,
        provider_id: &'a str,
        endpoint_url: &'a str,
        body: &'a Value,
        is_stream: bool,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        self.send_chat_completion(provider_id, endpoint_url, body, is_stream, None)
    }

    /// GET a small JSON document (a provider's model list or key check). The body is buffered
    /// and capped at 2 MiB; redirects are not followed; a non-success reply carries no body.
    fn get_json<'a>(
        &'a self,
        provider_id: &'a str,
        url: &'a str,
        bearer_secret: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>>;
}

pub struct ReqwestUpstream {
    client: reqwest::Client,
    response_limit: Option<usize>,
}

impl ReqwestUpstream {
    pub fn new() -> Self {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(90))
            .build()
            .expect("failed to build reqwest client");
        Self {
            client,
            response_limit: None,
        }
    }
}

impl Default for ReqwestUpstream {
    fn default() -> Self {
        Self::new()
    }
}

fn marketplace_public_ip(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => {
            let [a, b, c, _] = ip.octets();
            !ip.is_private()
                && !ip.is_loopback()
                && !ip.is_link_local()
                && !ip.is_documentation()
                && a != 0
                && a < 224
                && !(a == 100 && (64..=127).contains(&b))
                && !(a == 192 && b == 0 && c == 0)
                && !(a == 198 && matches!(b, 18 | 19))
        }
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            (0x2000..0x4000).contains(&a)
                && !(a == 0x2001 && (b < 0x0200 || b == 0x0db8))
                && !matches!(a, 0x2002 | 0x3fff)
        }
    }
}

async fn marketplace_http_client(endpoint_url: &str) -> Result<reqwest::Client, String> {
    let invalid = || "marketplace providers must use a public HTTPS endpoint".to_string();
    let url = reqwest::Url::parse(endpoint_url).map_err(|_| invalid())?;
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(invalid());
    }
    let host = url.host_str().ok_or_else(invalid)?;
    let port = url.port_or_known_default().ok_or_else(invalid)?;
    let literal = host.trim_matches(['[', ']']).parse::<IpAddr>();
    let addresses = match literal {
        Ok(ip) => vec![SocketAddr::new(ip, port)],
        Err(_) => tokio::net::lookup_host((host, port))
            .await
            .map_err(|_| invalid())?
            .collect(),
    };
    if addresses.is_empty()
        || addresses
            .iter()
            .any(|addr| !marketplace_public_ip(addr.ip()))
    {
        return Err(invalid());
    }
    reqwest::Client::builder()
        .timeout(MARKETPLACE_UPSTREAM_TIMEOUT)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        // Pin the addresses we checked so the connection cannot re-resolve the host.
        .resolve_to_addrs(host, &addresses)
        .build()
        .map_err(|err| err.to_string())
}

pub(crate) const GET_JSON_LIMIT: usize = 2 * 1024 * 1024;

impl UpstreamTransport for ReqwestUpstream {
    fn get_json<'a>(
        &'a self,
        _provider_id: &'a str,
        url: &'a str,
        bearer_secret: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            // Never follow a redirect: it could carry the key to another host.
            let client = reqwest::Client::builder()
                .timeout(Duration::from_secs(30))
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(|_| "could not build the HTTP client".to_string())?;
            let mut request = client.get(url).header(header::ACCEPT, "application/json");
            if let Some(secret) = bearer_secret {
                request = request.bearer_auth(secret);
            }
            // reqwest errors can quote the URL; they never contain the key, but stay generic.
            let response = request
                .send()
                .await
                .map_err(|_| "the provider could not be reached".to_string())?;
            let status = response.status();
            if !status.is_success() {
                return Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Bytes(Bytes::new()),
                });
            }
            let mut chunks = response.bytes_stream();
            let mut collected = BytesMut::new();
            while let Some(chunk) = chunks.next().await {
                let chunk =
                    chunk.map_err(|_| "the provider response was interrupted".to_string())?;
                if collected.len() + chunk.len() > GET_JSON_LIMIT {
                    return Err("the provider response was too large".to_string());
                }
                collected.extend_from_slice(&chunk);
            }
            Ok(UpstreamHttpResponse {
                status,
                payload: UpstreamPayload::Bytes(collected.freeze()),
            })
        })
    }

    fn send_marketplace_completion<'a>(
        &'a self,
        provider_id: &'a str,
        endpoint_url: &'a str,
        body: &'a Value,
        is_stream: bool,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let client = marketplace_http_client(endpoint_url).await?;
            Self {
                client,
                response_limit: Some(MARKETPLACE_RESPONSE_LIMIT),
            }
            .send_chat_completion(provider_id, endpoint_url, body, is_stream, None)
            .await
        })
    }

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

            if let Some(limit) = self.response_limit {
                if !status.is_success() {
                    // Marketplace errors expose status only, never an arbitrary upstream body.
                    return Ok(UpstreamHttpResponse {
                        status,
                        payload: UpstreamPayload::Bytes(Bytes::new()),
                    });
                }
                let chunks = resp
                    .bytes_stream()
                    .map(|item| item.map_err(|e| e.to_string()));
                let bounded = stream::unfold(
                    (Box::pin(chunks), Some(limit)),
                    |(mut chunks, remaining)| async move {
                        let remaining = remaining?;
                        let chunk = chunks.next().await?;
                        match chunk {
                            Ok(bytes) if bytes.len() <= remaining => {
                                let left = remaining - bytes.len();
                                Some((Ok(bytes), (chunks, Some(left))))
                            }
                            Ok(_) => Some((
                                Err("free upstream response exceeded size limit".into()),
                                (chunks, None),
                            )),
                            Err(err) => Some((Err(err), (chunks, None))),
                        }
                    },
                );
                let payload = if is_stream {
                    UpstreamPayload::Stream(Box::pin(bounded))
                } else {
                    let mut bounded = Box::pin(bounded);
                    let mut collected = BytesMut::new();
                    while let Some(chunk) = bounded.next().await {
                        collected.extend_from_slice(&chunk?);
                    }
                    UpstreamPayload::Bytes(collected.freeze())
                };
                return Ok(UpstreamHttpResponse { status, payload });
            }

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
    fn get_json<'a>(
        &'a self,
        _provider_id: &'a str,
        url: &'a str,
        bearer_secret: Option<String>,
    ) -> Pin<Box<dyn Future<Output = Result<UpstreamHttpResponse, String>> + Send + 'a>> {
        Box::pin(async move {
            let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
            let (authority, path) = match after_scheme.find('/') {
                Some(idx) => (&after_scheme[..idx], &after_scheme[idx..]),
                None => (after_scheme, "/"),
            };
            let mut builder = Request::builder()
                .method("GET")
                .uri(path)
                .header(header::HOST, authority);
            if let Some(secret) = bearer_secret {
                builder = builder.header(header::AUTHORIZATION, format!("Bearer {secret}"));
            }
            let req = builder.body(Body::empty()).map_err(|e| e.to_string())?;
            let resp = dispatch_request(&self.router, req).await;
            let status = resp.status();
            let bytes = to_bytes(resp.into_body(), GET_JSON_LIMIT)
                .await
                .map_err(|_| "the provider response was too large".to_string())?;
            if !status.is_success() {
                return Ok(UpstreamHttpResponse {
                    status,
                    payload: UpstreamPayload::Bytes(Bytes::new()),
                });
            }
            Ok(UpstreamHttpResponse {
                status,
                payload: UpstreamPayload::Bytes(bytes),
            })
        })
    }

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

fn load_initial_operator_keys() -> HashMap<String, String> {
    let mut map = HashMap::new();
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
        "UPSTREAM_API_KEY",
    ] {
        if let Ok(val) = std::env::var(env_key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                map.insert(env_key.to_string(), trimmed.to_string());
            }
        }
    }
    map
}

/// The operator token that guards the Studio: `ADMIN_API_TOKEN`, or `SUNROUTE_OPERATOR_TOKEN` when that is unset.
/// Says why a provider refused a request. A 401 or 403 points at the key; any other status
/// carries the provider's own reason (first 200 characters of its reply), e.g. an unknown model ID.
fn describe_upstream_refusal(
    state: &AppState,
    provider_id: &str,
    provider_name: &str,
    status: StatusCode,
    payload: &UpstreamPayload,
) -> GatewayError {
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        let message = if state.resolve_operator_key(provider_id).is_some() {
            format!(
                "{provider_name} rejected the saved API key (HTTP {}). Check it is valid, active and for {provider_name}, then save it again under Provider keys.",
                status.as_u16()
            )
        } else {
            format!(
                "{provider_name} needs an API key and none is saved. Open Provider keys in the Studio and save one."
            )
        };
        return GatewayError::InvalidRequest(message);
    }
    let reason = match payload {
        UpstreamPayload::Bytes(bytes) => serde_json::from_slice::<Value>(bytes)
            .ok()
            .and_then(|v| {
                v["error"]["metadata"]["raw"]
                    .as_str()
                    .or_else(|| v["error"]["message"].as_str())
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned())
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" "),
        UpstreamPayload::Stream(_) => String::new(),
    };
    let reason: String = reason.chars().take(200).collect();
    if status == StatusCode::TOO_MANY_REQUESTS {
        let message = if reason.is_empty() {
            format!("{provider_name} rate-limited this request (HTTP 429). Try another model or retry in a minute.")
        } else {
            format!("{provider_name} rate-limited this request (HTTP 429): {reason}")
        };
        return GatewayError::UpstreamRateLimited(message);
    }
    let message = if reason.is_empty() {
        format!("{provider_name} returned HTTP {}", status.as_u16())
    } else {
        format!(
            "{provider_name} returned HTTP {}: {reason}",
            status.as_u16()
        )
    };
    GatewayError::UpstreamFailure(message)
}

fn load_initial_admin_token() -> Option<String> {
    ["ADMIN_API_TOKEN", "SUNROUTE_OPERATOR_TOKEN"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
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

    let user_prompt = body
        .get("messages")
        .and_then(|m| m.as_array())
        .and_then(|arr| arr.last())
        .and_then(|msg| msg.get("content"))
        .and_then(|c| c.as_str())
        .unwrap_or("Hello!");

    if is_probe {
        let computed_content = solve_challenge_from_prompt(user_prompt).unwrap_or_else(|| {
            "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}".to_string()
        });
        let probe_reply = json!({
            "id": "cmpl-sandbox-probe",
            "object": "chat.completion",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": computed_content
                },
                "finish_reason": "stop"
            }],
            "usage": { "prompt_tokens": 28, "completion_tokens": 14, "total_tokens": 42 }
        });
        return UpstreamHttpResponse {
            status: StatusCode::OK,
            payload: UpstreamPayload::Bytes(Bytes::from(serde_json::to_vec(&probe_reply).unwrap())),
        };
    }

    let reply_text = format!(
        "Verified zero-retention response from SunRoute Devnet Sandbox:\n\nYour prompt (\"{}\") was routed through the highest-trust non-breached node with zero prompt logging. In production or with your Gemini/Groq key connected under 'Provider keys', this exact OpenAI-compatible request streams live frontier model tokens while settling compute usage in micro-USD on Solana.",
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
    pub(crate) marketplace_slots: Arc<Semaphore>,
    /// Receipt verify/anchor RPC work. Separate from chat so unauthenticated receipt calls can't
    /// starve marketplace replies.
    pub(crate) receipt_slots: Arc<Semaphore>,
    /// Wallet-action RPC work (reads, simulation, airdrops). Separate from receipts so a burst of
    /// checks can't starve action previews.
    pub(crate) wallet_action_slots: Arc<Semaphore>,
    pub(crate) marketplace_trusted_proxies: Vec<IpAddr>,
    brand: BrandConfig,
    solana_cfg: SolanaSettlementConfig,
    solana_verifier: Arc<dyn SolanaRpcVerifier>,
    authority_signer: Arc<dyn AuthoritySigner>,
    operator_keys: RwLock<HashMap<String, String>>,
    /// Where keys entered in the Studio are kept, encrypted, so a restart does not lose them.
    secret_vault: Option<crate::secrets::SecretVault>,
    admin_token: RwLock<Option<String>>,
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
            LocalKeypairSigner::from_env_or_dev_default().unwrap_or_else(|_| {
                // An unusable configured seed falls back to the public dev seed, flagged as such.
                LocalKeypairSigner::from_optional_seed_hex(None)
                    .expect("the built-in development seed is valid")
            }),
        );
        Self {
            brand,
            solana_cfg,
            solana_verifier,
            authority_signer,
            operator_keys: RwLock::new(load_initial_operator_keys()),
            secret_vault: None,
            admin_token: RwLock::new(load_initial_admin_token()),
            db: Mutex::new(db),
            json_cache: TtlCache::new(Duration::from_secs(DEFAULT_CACHE_TTL_SECS), 128),
            upstream,
            marketplace_slots: Arc::new(Semaphore::new(10)),
            receipt_slots: Arc::new(Semaphore::new(4)),
            wallet_action_slots: Arc::new(Semaphore::new(4)),
            marketplace_trusted_proxies: std::env::var("MARKETPLACE_TRUSTED_PROXY_IPS")
                .unwrap_or_default()
                .split(',')
                .filter_map(|address| address.trim().parse::<IpAddr>().ok())
                .map(|address| address.to_canonical())
                .collect(),
        }
    }

    /// Restores saved keys (they win over the environment, being the newer choice) and saves
    /// every key set from now on.
    pub fn with_secret_vault(mut self, vault: crate::secrets::SecretVault) -> Self {
        let (restored, undecryptable) = vault.load_report();
        if undecryptable > 0 {
            eprintln!(
                "{undecryptable} saved key(s) could not be decrypted with {}; re-enter them",
                vault.key_path().display()
            );
        }
        let map = self.operator_keys.get_mut().expect("operator keys lock");
        for (name, value) in restored {
            map.insert(name, value);
        }
        self.secret_vault = Some(vault);
        self
    }

    /// The receipt and marketplace slot pools, so tests can hold or inspect them.
    #[doc(hidden)]
    pub fn slots_for_test(&self) -> (Arc<Semaphore>, Arc<Semaphore>) {
        (self.receipt_slots.clone(), self.marketplace_slots.clone())
    }

    pub fn brand(&self) -> &BrandConfig {
        &self.brand
    }

    pub fn solana_config(&self) -> &SolanaSettlementConfig {
        &self.solana_cfg
    }

    pub(crate) fn solana_verifier(&self) -> &dyn SolanaRpcVerifier {
        self.solana_verifier.as_ref()
    }

    pub fn authority_signer(&self) -> &dyn AuthoritySigner {
        self.authority_signer.as_ref()
    }

    pub fn upstream_transport(&self) -> &dyn UpstreamTransport {
        self.upstream.as_ref()
    }

    pub fn set_admin_token(&self, token: Option<String>) {
        let normalized = token
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let mut guard = self.admin_token.write().expect("admin token lock");
        *guard = normalized;
    }

    pub fn has_admin_token(&self) -> bool {
        self.admin_token.read().expect("admin token lock").is_some()
    }

    /// Gate for operator actions (the Studio's session and key editor). Live mode always needs a token.
    pub(crate) fn require_operator(&self, headers: &HeaderMap) -> Result<(), GatewayError> {
        if !self.has_admin_token() && !self.brand.free_tier_demo_mode {
            return Err(GatewayError::Unauthorized(
                "Set SUNROUTE_OPERATOR_TOKEN before starting the gateway.".into(),
            ));
        }
        self.verify_admin_headers(headers)
    }

    pub fn verify_admin_headers(&self, headers: &HeaderMap) -> Result<(), GatewayError> {
        let guard = self.admin_token.read().expect("admin token lock");
        let Some(ref expected) = *guard else {
            return Ok(());
        };

        let supplied = headers
            .get("x-admin-token")
            .and_then(|v| v.to_str().ok())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(ToOwned::to_owned)
            .or_else(|| extract_bearer_token(headers).ok());

        match supplied {
            Some(tok) if tok == *expected => Ok(()),
            _ => Err(GatewayError::Unauthorized(
                "valid ADMIN_API_TOKEN required via x-admin-token or Bearer header".to_string(),
            )),
        }
    }

    /// A key saved for this exact provider wins; otherwise the preset's environment key applies.
    pub fn resolve_operator_key(&self, provider_id: &str) -> Option<String> {
        let env_name = match provider_id {
            "seed_openrouter_free" | "openrouter-free" => "OPENROUTER_API_KEY",
            "seed_groq_free" | "groq-free" => "GROQ_API_KEY",
            "seed_gemini_free" | "gemini-free" => "GEMINI_API_KEY",
            _ => "UPSTREAM_API_KEY",
        };
        let guard = self.operator_keys.read().expect("operator keys lock");
        guard
            .get(&format!("provider:{provider_id}"))
            .or_else(|| guard.get(env_name))
            .cloned()
    }

    /// Saves (or, with an empty value, clears) the key for one registered provider.
    pub fn set_provider_key(&self, provider_id: &str, value: &str) {
        self.set_operator_key(&format!("provider:{provider_id}"), value);
    }

    pub fn is_provider_ready(&self, provider_id: &str, is_seeded: bool) -> bool {
        if provider_id == "seed_sunroute_sandbox" || !is_seeded {
            return true;
        }
        self.resolve_operator_key(provider_id).is_some()
    }

    pub fn set_operator_key(&self, env_name: &str, value: &str) {
        let mut guard = self.operator_keys.write().expect("operator keys lock");
        let trimmed = value.trim();
        if trimmed.is_empty() {
            guard.remove(env_name);
        } else {
            guard.insert(env_name.to_string(), trimmed.to_string());
        }
        drop(guard);
        if let Some(vault) = &self.secret_vault {
            if let Err(error) = vault.save(env_name, trimmed) {
                // The key still works until restart; the next entry tries again.
                eprintln!("could not save {env_name} for the next restart: {error}");
            }
        }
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
        if provider_id == "seed_sunroute_sandbox" {
            return Ok(handle_builtin_sandbox_completion(body, is_stream));
        }
        let managed = {
            let db = self.db.lock().await;
            crate::marketplace::is_managed(&db, provider_id).map_err(|err| err.to_string())?
        };
        if managed {
            return Err("marketplace providers require the marketplace route".into());
        }
        let secret = self.resolve_operator_key(provider_id);
        self.upstream
            .send_chat_completion(provider_id, endpoint_url, body, is_stream, secret)
            .await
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
        .route(
            "/_next/*next_path",
            get(crate::studio_ui::next_static_handler),
        )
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
        .route(
            "/v1/receipts/anchor",
            post(crate::receipts::anchor).layer(axum::extract::DefaultBodyLimit::max(
                crate::receipts::MAX_BODY_BYTES,
            )),
        )
        .route(
            "/v1/receipts/verify",
            post(crate::receipts::verify).layer(axum::extract::DefaultBodyLimit::max(
                crate::receipts::MAX_BODY_BYTES,
            )),
        )
        .route("/v1/models", get(list_models_handler))
        .route(
            "/v1/studio/openrouter/models",
            get(crate::openrouter::models),
        )
        .route("/v1/studio/openrouter/chat", post(crate::openrouter::chat))
        .route("/v1/marketplace/models", get(marketplace_models_handler))
        .route(
            "/v1/marketplace/providers/:id/evidence",
            get(marketplace::provider_evidence),
        )
        .route(
            "/v1/marketplace/providers/:id/checks",
            post(marketplace::run_check),
        )
        .route("/v1/marketplace/sessions", post(issue_marketplace_session))
        .route(
            "/v1/marketplace/requests",
            get(marketplace::request_history),
        )
        .route(
            "/v1/marketplace/requests/:id",
            axum::routing::delete(marketplace::delete_request),
        )
        .route(
            "/v1/marketplace/providers",
            post(crate::marketplace::register),
        )
        .route(
            "/v1/marketplace/providers/:id/models/:slug",
            put(crate::marketplace::save_listing),
        )
        .route(
            "/v1/marketplace/providers/:id/manage",
            get(crate::marketplace::managed_listings)
                .post(crate::marketplace::rotate_key)
                .delete(crate::marketplace::revoke_key),
        )
        .route("/v1/providers/leaderboard", get(leaderboard_handler))
        .route("/v1/providers/register", post(register_provider_handler))
        .route(
            "/v1/providers/discover",
            post(crate::provider_connect::discover)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024)),
        )
        .route(
            "/v1/providers/connect",
            post(crate::provider_connect::connect)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024)),
        )
        .route(
            "/v1/royalties/leaderboard",
            get(royalties_leaderboard_handler),
        )
        .route("/v1/audits", get(list_audits_handler))
        .route("/v1/audits/run", post(run_provider_audit_handler))
        .route(
            "/v1/receipts/:audit_id/og.svg",
            get(audit_receipt_svg_handler),
        )
        .route("/v1/canary/trap/:token", get(canary_trap_handler))
        .route(
            "/v1/wallet-actions/refresh",
            post(crate::wallet_actions::refresh_handler)
                .layer(axum::extract::DefaultBodyLimit::max(16 * 1024)),
        )
        .route("/v1/demo/issue-key", post(issue_demo_key_handler))
        .route("/v1/demo/faucet-credit", post(demo_faucet_credit_handler))
        .route(
            "/v1/demo/reset-providers",
            post(reset_demo_providers_handler),
        )
        .route(
            "/v1/admin/provider-keys",
            get(get_provider_keys_status_handler).post(set_provider_keys_handler),
        )
        .route("/v1/credits/balance", get(get_credit_balance_handler))
        .route("/v1/credits/activate-burn", post(activate_burn_handler))
        .route("/v1/credits/x402-prepare", post(x402_prepare_handler))
        .route("/v1/credits/x402-settle", post(x402_settle_handler))
        .route("/v1/credits/channels", get(list_payment_channels_handler))
        .route(
            "/v1/credits/channel-open",
            post(open_payment_channel_handler),
        )
        .route(
            "/v1/credits/channel-claim",
            post(claim_payment_channel_handler),
        )
        .route("/v1/chat/completions", post(chat_completions_handler))
        .route(
            "/v1/marketplace/chat/completions",
            post(marketplace_chat_handler),
        )
        .with_state(state)
}

pub(crate) fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn extract_bearer_token(headers: &HeaderMap) -> Result<String, GatewayError> {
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

#[derive(Debug, Default, Deserialize)]
struct ProviderKeysUpdateRequest {
    /// Set a key for one registered provider (the Studio's key dialog).
    provider_id: Option<String>,
    endpoint_url: Option<String>,
    api_key: Option<String>,
    /// Preset keys for the three demo providers (demo mode only).
    gemini_api_key: Option<String>,
    groq_api_key: Option<String>,
    openrouter_api_key: Option<String>,
}

fn build_keys_status_json(state: &AppState) -> Value {
    json!({
        "admin_token_required": state.has_admin_token(),
        "configured": {
            "gemini": state.resolve_operator_key("seed_gemini_free").is_some(),
            "groq": state.resolve_operator_key("seed_groq_free").is_some(),
            "openrouter": state.resolve_operator_key("seed_openrouter_free").is_some(),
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

    if req.provider_id.is_some() || req.endpoint_url.is_some() || req.api_key.is_some() {
        let Some(id) = req.provider_id else {
            return Err(GatewayError::InvalidRequest("Provider is required.".into()));
        };
        // The endpoint is looked up from the registry; a request may repeat it, but a different one is refused.
        let stored: Option<String> = {
            let db = state.db.lock().await;
            db.connection()
                .query_row(
                    "SELECT endpoint_url FROM providers WHERE id = ?1",
                    params![id],
                    |row| row.get(0),
                )
                .optional()?
        };
        let url = match (stored, req.endpoint_url) {
            (Some(stored), Some(sent))
                if sent.trim_end_matches('/') == stored.trim_end_matches('/') =>
            {
                stored
            }
            (Some(stored), None) => stored,
            _ => {
                return Err(GatewayError::InvalidRequest(
                    "Select a registered HTTPS provider.".into(),
                ))
            }
        };
        if id == "seed_sunroute_sandbox" || !url.starts_with("https://") {
            return Err(GatewayError::InvalidRequest(
                "Select a registered HTTPS provider.".into(),
            ));
        }
        let managed = {
            let db = state.db.lock().await;
            marketplace::is_managed(&db, &id)?
        };
        if managed
            && req
                .api_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty())
        {
            return Err(GatewayError::InvalidRequest(
                "Marketplace providers do not use gateway keys".into(),
            ));
        }
        state.set_provider_key(&id, req.api_key.as_deref().unwrap_or(""));
        return Ok(Json(build_keys_status_json(&state)));
    }

    if !state.brand.free_tier_demo_mode {
        return Err(GatewayError::Unauthorized(
            "preset keys are edited only in demo mode; send provider_id, endpoint_url and api_key"
                .to_string(),
        ));
    }
    for (value, env_name) in [
        (req.gemini_api_key, "GEMINI_API_KEY"),
        (req.groq_api_key, "GROQ_API_KEY"),
        (req.openrouter_api_key, "OPENROUTER_API_KEY"),
    ] {
        if let Some(k) = value.filter(|v| !v.trim().is_empty()) {
            state.set_operator_key(env_name, &k);
        }
    }
    Ok(Json(build_keys_status_json(&state)))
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
        app_providers::retire_stale_seed_models(&db)?;
        for spec in free_demo_catalog() {
            db.connection().execute(
                "UPDATE providers SET trust_score = ?1, canary_breached = 0 WHERE id = ?2",
                params![spec.trust_score, spec.id],
            )?;
        }
    }
    state.invalidate_cache("v1_models");
    state.invalidate_cache("v1_leaderboard");
    Ok(Json(json!({ "status": "reset_ok" })))
}

async fn royalties_leaderboard_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, GatewayError> {
    let rows = {
        let db = state.db.lock().await;
        db.list_wallet_earnings()?
    };
    let entries: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "wallet": r.wallet,
                "role": r.role,
                "earned_micros": r.earned_micros,
                "earned_usd": micros_to_usd(r.earned_micros),
                "settled_requests": r.settled_requests,
                "updated_at": r.updated_at,
            })
        })
        .collect();

    Ok(Json(json!({
        "model_creator_royalty_bps": MODEL_CREATOR_ROYALTY_BPS,
        "routing_fee_bps": state.brand.routing_fee_bps,
        "earnings": entries,
    })))
}

#[derive(Debug, Default, Deserialize)]
struct OpenPaymentChannelRequest {
    payer_wallet: Option<String>,
    escrow_cap_micros: Option<i64>,
    ttl_secs: Option<i64>,
}

async fn open_payment_channel_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<OpenPaymentChannelRequest>,
) -> Result<(StatusCode, Json<Value>), GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let escrow_cap_micros = req
        .escrow_cap_micros
        .unwrap_or(5_000_000)
        .clamp(10_000, 100_000_000);
    let ttl_secs = req.ttl_secs.unwrap_or(86_400).clamp(60, 604_800);
    let now = now_unix_ts();

    let payer_wallet = {
        let db = state.db.lock().await;
        let current_owner: String = db.connection().query_row(
            "SELECT owner_wallet FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| r.get(0),
        )?;

        if let Some(ref requested_wallet) = req.payer_wallet {
            let trimmed = requested_wallet.trim();
            let _ = decode_pubkey_32(trimmed, "payer_wallet")?;
            if current_owner != trimmed {
                if state.brand.free_tier_demo_mode {
                    db.connection().execute(
                        "UPDATE api_keys SET owner_wallet = ?1 WHERE id = ?2",
                        params![trimmed, api_key_id],
                    )?;
                } else {
                    return Err(GatewayError::Solana(SolanaError::WalletMismatch {
                        expected: current_owner,
                        actual: trimmed.to_string(),
                    }));
                }
            }
            trimmed.to_string()
        } else {
            let _ = decode_pubkey_32(&current_owner, "owner_wallet")?;
            current_owner
        }
    };

    let channel_id = format!("chan_{}", &Uuid::new_v4().simple().to_string()[..16]);
    let row = PaymentChannelRow {
        channel_id: channel_id.clone(),
        api_key_id: api_key_id.clone(),
        payer_wallet: payer_wallet.clone(),
        escrow_cap_micros,
        claimed_micros: 0,
        last_nonce: 0,
        expiry_ts: now + ttl_secs,
        created_at: now,
    };

    {
        let db = state.db.lock().await;
        db.insert_payment_channel(&row)?;
    }

    let cluster_str = state.brand.solana_cluster.as_str();
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "channel": row,
            "cluster": cluster_str,
            "voucher_signing_template": format!(
                "sunroute:channel:v1|{cluster_str}|{channel_id}|<cumulative_micros>|<nonce>"
            ),
        })),
    ))
}

async fn claim_payment_channel_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(voucher): Json<SignedChannelVoucher>,
) -> Result<Json<Value>, GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let now = now_unix_ts();

    let (delta_micros, updated_state, new_balance_micros) = {
        let db = state.db.lock().await;
        let stored = db
            .get_payment_channel(&voucher.channel_id)?
            .ok_or_else(|| {
                GatewayError::InvalidRequest(format!(
                    "payment channel '{}' not found",
                    voucher.channel_id
                ))
            })?;

        if stored.api_key_id != api_key_id {
            return Err(GatewayError::Unauthorized(
                "payment channel belongs to a different API key".to_string(),
            ));
        }

        let mut chan_state = ChannelAccountState {
            channel_id: stored.channel_id,
            payer_wallet: stored.payer_wallet,
            escrow_cap_micros: stored.escrow_cap_micros,
            claimed_micros: stored.claimed_micros,
            last_nonce: stored.last_nonce,
            expiry_ts: stored.expiry_ts,
        };

        let delta = verify_and_claim_channel_voucher(
            &db,
            state.brand.solana_cluster,
            &mut chan_state,
            &voucher,
            &api_key_id,
            now,
        )?;

        db.update_payment_channel_claim(
            &chan_state.channel_id,
            chan_state.claimed_micros,
            chan_state.last_nonce,
        )?;
        let new_bal = db.get_api_key_balance_micros(&api_key_id)?;
        (delta, chan_state, new_bal)
    };

    Ok(Json(json!({
        "channel_id": updated_state.channel_id,
        "payer_wallet": updated_state.payer_wallet,
        "delta_credited_micros": delta_micros,
        "cumulative_claimed_micros": updated_state.claimed_micros,
        "remaining_cap_micros": updated_state.escrow_cap_micros - updated_state.claimed_micros,
        "last_nonce": updated_state.last_nonce,
        "new_balance_micros": new_balance_micros,
        "balance_usd": micros_to_usd(new_balance_micros),
    })))
}

async fn list_payment_channels_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let channels = {
        let db = state.db.lock().await;
        db.list_payment_channels_for_key(&api_key_id)?
    };
    Ok(Json(json!({
        "api_key_id": api_key_id,
        "channels": channels,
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
    } else if let Some(slug) = req
        .model_slug
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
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

    let normalized_creator = req
        .model_creator_wallet
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty());

    let input = RegisterProviderInput {
        id: generated_id,
        name: req.name,
        endpoint_url: req.endpoint_url,
        payout_wallet: req.payout_wallet,
        model_creator_wallet: normalized_creator,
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

#[derive(Debug, Default, Deserialize)]
struct DemoFaucetCreditRequest {
    amount_micros: Option<i64>,
}

async fn demo_faucet_credit_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<DemoFaucetCreditRequest>,
) -> Result<Json<Value>, GatewayError> {
    if !state.brand.free_tier_demo_mode {
        return Err(GatewayError::Unauthorized(
            "testnet sandbox credit grant is disabled outside free_tier_demo_mode".to_string(),
        ));
    }
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let grant_micros = req
        .amount_micros
        .unwrap_or(2_000_000)
        .clamp(100_000, 10_000_000);

    let (owner_wallet, new_balance_micros) = {
        let db = state.db.lock().await;
        db.connection().execute(
            "UPDATE api_keys SET balance_micros = balance_micros + ?1 WHERE id = ?2",
            params![grant_micros, api_key_id],
        )?;
        db.connection().query_row(
            "SELECT owner_wallet, balance_micros FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)),
        )?
    };

    Ok(Json(json!({
        "api_key_id": api_key_id,
        "owner_wallet": owner_wallet,
        "credited_micros": grant_micros,
        "new_balance_micros": new_balance_micros,
        "balance_usd": micros_to_usd(new_balance_micros),
    })))
}

#[derive(Debug, Deserialize)]
struct X402PrepareRequest {
    payer_wallet: String,
    amount_micros: Option<u64>,
}

async fn x402_prepare_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<X402PrepareRequest>,
) -> Result<Json<Value>, GatewayError> {
    let api_key_id = resolve_api_key_id_from_headers(&state, &headers).await?;
    let payer = req.payer_wallet.trim();
    let _ = decode_pubkey_32(payer, "payer_wallet")?;
    let amount_micros = req
        .amount_micros
        .unwrap_or(1_000_000)
        .clamp(10_000, 10_000_000_000);

    {
        let db = state.db.lock().await;
        let current_owner: String = db.connection().query_row(
            "SELECT owner_wallet FROM api_keys WHERE id = ?1",
            params![api_key_id],
            |r| r.get(0),
        )?;
        if current_owner != payer {
            if state.brand.free_tier_demo_mode {
                db.connection().execute(
                    "UPDATE api_keys SET owner_wallet = ?1 WHERE id = ?2",
                    params![payer, api_key_id],
                )?;
            } else {
                return Err(GatewayError::Solana(SolanaError::WalletMismatch {
                    expected: current_owner,
                    actual: payer.to_string(),
                }));
            }
        }
    }

    let (payer_ata, _) =
        derive_associated_token_address(payer, &state.solana_cfg.usdc_mint, SPL_TOKEN_PROGRAM_ID)?;

    state
        .solana_verifier
        .preflight_usdc_topup(payer, &payer_ata, amount_micros)
        .await?;

    let recent_blockhash = state.solana_verifier.fetch_latest_blockhash().await?;
    let prepared = build_usdc_topup_wire_tx(
        payer,
        &state.solana_cfg.usdc_mint,
        state.solana_cfg.treasury_wallet.as_deref(),
        &state.solana_cfg.treasury_usdc_account,
        amount_micros,
        &recent_blockhash,
    )?;

    let cluster_str = state.brand.solana_cluster.as_str();
    Ok(Json(json!({
        "cluster": cluster_str,
        "caip2_chain": format!("solana:{cluster_str}"),
        "transaction_base64": prepared.transaction_base64,
        "message_base58": prepared.message_base58,
        "payer_wallet": prepared.payer_wallet,
        "payer_usdc_ata": prepared.payer_usdc_ata,
        "treasury_wallet": prepared.treasury_wallet,
        "treasury_usdc_ata": prepared.treasury_usdc_ata,
        "usdc_mint": prepared.usdc_mint,
        "amount_micros": prepared.amount_micros,
        "amount_usd": micros_to_usd(prepared.amount_micros as i64),
    })))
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
) -> Result<Json<Value>, GatewayError> {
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
    Ok(Json(serde_json::to_value(receipt).unwrap()))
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
        "model_creator_royalty_bps": MODEL_CREATOR_ROYALTY_BPS,
        "authority_pubkey": state.authority_signer.pubkey_base58(),
    }))
}

pub(crate) fn marketplace_session_id(
    db: &Database,
    key_hash: &str,
    now: i64,
) -> Result<Option<String>, rusqlite::Error> {
    db.connection()
        .query_row(
            "SELECT api_key_id FROM marketplace_sessions
         WHERE session_hash = ?1 AND issued_at > ?2 AND issued_at <= ?3",
            params![key_hash, now - MARKETPLACE_SESSION_SECS, now],
            |row| row.get(0),
        )
        .optional()
}

async fn issue_marketplace_session(
    State(state): State<Arc<AppState>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Result<(StatusCode, Json<Value>), GatewayError> {
    let source =
        marketplace_client_ip(peer.ip(), &headers, &state.marketplace_trusted_proxies)?.to_string();
    let now = now_unix_ts();
    let bearer = format!(
        "sr_free_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    let key_id = format!("key_free_{}", Uuid::new_v4().simple());
    let db = state.db.lock().await;
    let tx = db.connection().unchecked_transaction()?;
    tx.execute(
        "UPDATE marketplace_sessions SET source_ip = ''
         WHERE source_ip <> '' AND issued_at <= ?1",
        params![now - MARKETPLACE_HOUR_SECS],
    )?;
    let issued: i64 = tx.query_row(
        "SELECT count(*) FROM marketplace_sessions WHERE source_ip = ?1 AND issued_at > ?2",
        params![source, now - MARKETPLACE_HOUR_SECS],
        |row| row.get(0),
    )?;
    if issued >= 10 {
        return Err(GatewayError::RateLimited(
            "Free session creation limit reached",
        ));
    }
    // The internal ledger identity is not a bearer credential for any legacy endpoint.
    db.insert_api_key(&ApiKeyRow {
        id: key_id.clone(),
        key_hash: format!("internal:{key_id}"),
        owner_wallet: String::new(),
        balance_micros: 0,
        created_at: now,
    })?;
    tx.execute(
        "INSERT INTO marketplace_sessions (api_key_id, session_hash, source_ip, issued_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![key_id, hash_api_key(&bearer), source, now],
    )?;
    tx.commit()?;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "api_key": bearer, "expires_at": now + MARKETPLACE_SESSION_SECS,
        })),
    ))
}

pub(crate) fn marketplace_client_ip(
    peer: IpAddr,
    headers: &HeaderMap,
    trusted_proxies: &[IpAddr],
) -> Result<IpAddr, GatewayError> {
    let peer = peer.to_canonical();
    if !trusted_proxies.contains(&peer) {
        return Ok(peer);
    }
    let mut forwarded = headers.get_all("x-sunroute-client-ip").iter();
    let address = forwarded
        .next()
        .and_then(|value| value.to_str().ok())
        .and_then(|address| address.parse::<IpAddr>().ok());
    match (address, forwarded.next()) {
        (Some(address), None) => Ok(address.to_canonical()),
        _ => Err(GatewayError::InvalidRequest(
            "Trusted ingress did not supply one client IP".into(),
        )),
    }
}

#[cfg(test)]
mod marketplace_proxy_tests {
    use super::*;

    #[test]
    fn only_configured_ingress_can_supply_client_identity() {
        let peer = "192.0.2.1".parse().unwrap();
        let buyer: IpAddr = "192.0.2.2".parse().unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            "x-sunroute-client-ip",
            HeaderValue::from_static("192.0.2.2"),
        );
        assert_eq!(marketplace_client_ip(peer, &headers, &[]).unwrap(), peer);
        assert_eq!(
            marketplace_client_ip(peer, &headers, &[peer]).unwrap(),
            buyer
        );
        headers.append(
            "x-sunroute-client-ip",
            HeaderValue::from_static("192.0.2.3"),
        );
        assert!(marketplace_client_ip(peer, &headers, &[peer]).is_err());
    }
}

async fn marketplace_models_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db.lock().await;
    let mut stmt = db.connection().prepare(
        "SELECT listing_id, provider_id, model_slug, provider_name, trust_score,
                supports_zero_retention,
                (SELECT count(*) FROM marketplace_requests r
                 WHERE r.listing_id = l.listing_id AND r.requested_at > ?1
                   AND r.outcome NOT IN ('pending', 'disconnected')),
                (SELECT count(*) FROM marketplace_requests r
                 WHERE r.listing_id = l.listing_id AND r.requested_at > ?1 AND r.outcome = 'completed')
         FROM declared_free_listings l ORDER BY model_slug, provider_id",
    )?;
    const WINDOW_SECS: i64 = 7 * 24 * 60 * 60;
    let mut rows = stmt.query(params![now_unix_ts() - WINDOW_SECS])?;
    let mut listings = Vec::new();
    while let Some(row) = rows.next()? {
        let provider_id: String = row.get(1)?;
        if state.resolve_operator_key(&provider_id).is_none() {
            listings.push(json!({
                "id": row.get::<_, String>(0)?,
                "owned_by": provider_id,
                "model_slug": row.get::<_, String>(2)?,
                "provider_name": row.get::<_, String>(3)?,
                "trust_score": row.get::<_, i64>(4)?,
                "supports_zero_retention": row.get::<_, bool>(5)?,
                "price_basis": "provider_declared_free",
                "price_micros_per_million": 0,
                "observed_requests": row.get::<_, i64>(6)?,
                "observed_completed": row.get::<_, i64>(7)?,
                "observation_window_secs": WINDOW_SECS,
            }));
        }
    }
    Ok(Json(json!({"object": "list", "data": listings})))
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
                p.is_seeded,
                p.model_creator_wallet
             FROM provider_models pm
             INNER JOIN providers p ON p.id = pm.provider_id
              WHERE p.canary_breached = 0 AND p.trust_score >= 50
                AND NOT EXISTS (
                    SELECT 1 FROM marketplace_provider_owners WHERE provider_id = p.id
                )
             ORDER BY p.trust_score DESC, pm.model_slug ASC",
        )?;

        let rows = stmt.query_map([], |r| {
            let pid: String = r.get(1)?;
            let is_seeded = r.get::<_, i64>(8)? != 0;
            let creator_wallet: Option<String> = r.get(9)?;
            let ready = state.is_provider_ready(&pid, is_seeded);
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
                "model_creator_wallet": creator_wallet,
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
                created_at,
                payout_wallet,
                model_creator_wallet,
                endpoint_url,
                EXISTS(SELECT 1 FROM marketplace_provider_owners m WHERE m.provider_id = providers.id)
             FROM providers
             ORDER BY canary_breached ASC, trust_score DESC, name ASC",
        )?;

        let rows = stmt.query_map([], |r| {
            let pid: String = r.get(0)?;
            let is_seeded = r.get::<_, i64>(4)? != 0;
            let ready = state.is_provider_ready(&pid, is_seeded);
            Ok(json!({
                "provider_id": pid,
                "name": r.get::<_, String>(1)?,
                "trust_score": r.get::<_, i64>(2)?,
                "canary_breached": r.get::<_, i64>(3)? != 0,
                "is_seeded": is_seeded,
                "ready": ready,
                "created_at": r.get::<_, i64>(5)?,
                "payout_wallet": r.get::<_, Option<String>>(6)?,
                "model_creator_wallet": r.get::<_, Option<String>>(7)?,
                "endpoint_url": r.get::<_, String>(8)?,
                "marketplace_managed": r.get::<_, bool>(9)?,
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
        let treasury = self.state.solana_cfg.treasury_wallet.clone();
        let db = self.state.db.lock().await;
        let _ = settle_reservation_for_provider(
            &db,
            &self.reservation_id,
            actual_micros,
            self.fee_bps,
            Some(&self.provider_id),
            treasury.as_deref(),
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
                let treasury = state.solana_cfg.treasury_wallet.clone();
                let db = state.db.lock().await;
                let _ = settle_reservation_for_provider(
                    &db,
                    &reservation_id,
                    actual_micros,
                    fee_bps,
                    Some(&provider_id),
                    treasury.as_deref(),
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
    Json(body): Json<Value>,
) -> Result<Response, GatewayError> {
    chat_completion(state, headers, body, ChatRoute::Legacy).await
}

async fn marketplace_chat_handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Result<Response, GatewayError> {
    chat_completion(state, headers, body, ChatRoute::FreeMarketplace).await
}

enum ChatRoute {
    Legacy,
    FreeMarketplace,
}

async fn chat_completion(
    state: Arc<AppState>,
    headers: HeaderMap,
    mut body: Value,
    mode: ChatRoute,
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

    if matches!(mode, ChatRoute::FreeMarketplace) {
        let wallet = body_obj
            .get("wallet")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let messages = body_obj
            .remove("messages")
            .filter(|value| {
                value.as_array().is_some_and(|messages| {
                    !messages.is_empty()
                        && messages.len() <= 32
                        && messages.iter().all(|message| {
                            matches!(
                                message.get("role").and_then(Value::as_str),
                                Some("user" | "assistant" | "system")
                            ) && message
                                .get("content")
                                .and_then(Value::as_str)
                                .is_some_and(|text| !text.trim().is_empty() && text.len() <= 16_000)
                        })
                })
            })
            .ok_or_else(|| {
                GatewayError::InvalidRequest(
                    "Free inference requires plain-text chat messages".into(),
                )
            })?;
        let payload = json!({
            "messages": messages,
            "stream": is_stream,
            "max_tokens": explicit_max_tokens.unwrap_or(1024).min(2048),
        });
        return marketplace::complete(
            state,
            &key_hash,
            &model_slug,
            require_zero_retention,
            payload,
            is_stream,
            wallet,
        )
        .await;
    }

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

        let (api_key_id, available_balance) =
            key_record.ok_or_else(|| GatewayError::Unauthorized("invalid API key".to_string()))?;

        let selected_route = select_best_route_from_db(&db, &model_slug, require_zero_retention)?;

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

        match reserve_credit(
            &db,
            &reservation_id,
            &api_key_id,
            hold_micros,
            now_unix_ts(),
        ) {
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
        if route.upstream_model_id.starts_with("z-ai/glm-") && !obj.contains_key("reasoning") {
            obj.insert("reasoning".to_string(), json!({"effort": "low"}));
        }
    }

    let upstream_result = state
        .dispatch_upstream(&route.provider_id, &route.endpoint_url, &body, is_stream)
        .await;
    let upstream_resp = match upstream_result {
        Ok(resp) => resp,
        Err(err) => {
            let db = state.db.lock().await;
            let _ = settle_reservation_for_provider(
                &db,
                &reservation_id,
                0,
                fee_bps,
                Some(&route.provider_id),
                state.solana_cfg.treasury_wallet.as_deref(),
                now_unix_ts(),
            );
            return Err(GatewayError::UpstreamFailure(format!(
                "failed reaching provider {}: {err}",
                route.provider_id
            )));
        }
    };

    if !upstream_resp.status.is_success() {
        let upstream_status = upstream_resp.status;
        let db = state.db.lock().await;
        let _ = settle_reservation_for_provider(
            &db,
            &reservation_id,
            0,
            fee_bps,
            Some(&route.provider_id),
            state.solana_cfg.treasury_wallet.as_deref(),
            now_unix_ts(),
        );
        return Err(describe_upstream_refusal(
            &state,
            &route.provider_id,
            &route.provider_name,
            upstream_status,
            &upstream_resp.payload,
        ));
    }

    let provider_header = HeaderValue::from_str(&route.provider_id)
        .unwrap_or_else(|_| HeaderValue::from_static("unknown"));
    let trust_header = HeaderValue::from_str(&route.trust_score.to_string())
        .unwrap_or_else(|_| HeaderValue::from_static("0"));
    let reservation_header =
        HeaderValue::from_str(&reservation_id).unwrap_or_else(|_| HeaderValue::from_static("none"));

    match upstream_resp.payload {
        UpstreamPayload::Bytes(resp_bytes) => {
            let parsed_json: Value = serde_json::from_slice(&resp_bytes).unwrap_or(Value::Null);
            if parsed_json.get("error").is_some_and(|e| !e.is_null())
                && parsed_json.get("choices").is_none()
            {
                let err_code = parsed_json["error"]["code"]
                    .as_u64()
                    .or_else(|| parsed_json["error"]["code"].as_str()?.parse::<u64>().ok());
                let synthetic_status = match err_code {
                    Some(401) => StatusCode::UNAUTHORIZED,
                    Some(403) => StatusCode::FORBIDDEN,
                    Some(404) => StatusCode::NOT_FOUND,
                    Some(429) => StatusCode::TOO_MANY_REQUESTS,
                    Some(c) if (400..=599).contains(&c) => {
                        StatusCode::from_u16(c as u16).unwrap_or(StatusCode::BAD_GATEWAY)
                    }
                    _ => StatusCode::BAD_GATEWAY,
                };
                let db = state.db.lock().await;
                let _ = settle_reservation_for_provider(
                    &db,
                    &reservation_id,
                    0,
                    fee_bps,
                    Some(&route.provider_id),
                    state.solana_cfg.treasury_wallet.as_deref(),
                    now_unix_ts(),
                );
                return Err(describe_upstream_refusal(
                    &state,
                    &route.provider_id,
                    &route.provider_name,
                    synthetic_status,
                    &UpstreamPayload::Bytes(resp_bytes),
                ));
            }
            let total_tokens = parsed_json
                .get("usage")
                .and_then(|u| u.get("total_tokens"))
                .and_then(|v| v.as_i64())
                .unwrap_or(0);

            let actual_micros =
                compute_token_cost_micros(total_tokens, route.price_micros_per_million);
            let settled = {
                let db = state.db.lock().await;
                settle_reservation_for_provider(
                    &db,
                    &reservation_id,
                    actual_micros,
                    fee_bps,
                    Some(&route.provider_id),
                    state.solana_cfg.treasury_wallet.as_deref(),
                    now_unix_ts(),
                )?
            };

            let body_sha256 = hex::encode(Sha256::digest(&resp_bytes));
            let receipt_msg = format!(
                "sunroute:inference:v1|{}|{}|{}|{}|{}|{}",
                state.brand.solana_cluster.as_str(),
                reservation_id,
                route.provider_id,
                route.trust_score,
                settled.charged_micros,
                body_sha256
            );
            let receipt_sig = state
                .authority_signer
                .sign_base58(receipt_msg.as_bytes())
                .unwrap_or_default();

            let charged_header = HeaderValue::from_str(&settled.charged_micros.to_string())
                .unwrap_or_else(|_| HeaderValue::from_static("0"));
            let provider_cut_header =
                HeaderValue::from_str(&settled.provider_payout_micros.to_string())
                    .unwrap_or_else(|_| HeaderValue::from_static("0"));
            let creator_cut_header =
                HeaderValue::from_str(&settled.creator_royalty_micros.to_string())
                    .unwrap_or_else(|_| HeaderValue::from_static("0"));
            let proto_fee_header = HeaderValue::from_str(&settled.protocol_fee_micros.to_string())
                .unwrap_or_else(|_| HeaderValue::from_static("0"));

            let mut response = Response::new(Body::from(resp_bytes));
            *response.status_mut() = StatusCode::OK;
            response.headers_mut().insert(
                header::CONTENT_TYPE,
                HeaderValue::from_static("application/json"),
            );
            response
                .headers_mut()
                .insert("x-provider-id", provider_header);
            response.headers_mut().insert("x-trust-score", trust_header);
            response
                .headers_mut()
                .insert("x-reservation-id", reservation_header);
            response
                .headers_mut()
                .insert("x-charged-micros", charged_header);
            response
                .headers_mut()
                .insert("x-provider-payout-micros", provider_cut_header);
            response
                .headers_mut()
                .insert("x-creator-royalty-micros", creator_cut_header);
            response
                .headers_mut()
                .insert("x-protocol-fee-micros", proto_fee_header);
            if let Ok(hv) = HeaderValue::from_str(&body_sha256) {
                response.headers_mut().insert("x-response-sha256", hv);
            }
            if let Ok(hv) = HeaderValue::from_str(state.authority_signer.pubkey_base58()) {
                response.headers_mut().insert("x-sunroute-authority", hv);
            }
            if let Ok(hv) = HeaderValue::from_str(&receipt_sig) {
                response.headers_mut().insert("x-sunroute-receipt-sig", hv);
            }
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
            response
                .headers_mut()
                .insert("x-provider-id", provider_header);
            response.headers_mut().insert("x-trust-score", trust_header);
            response
                .headers_mut()
                .insert("x-reservation-id", reservation_header);
            if let Ok(hv) = HeaderValue::from_str(state.authority_signer.pubkey_base58()) {
                response.headers_mut().insert("x-sunroute-authority", hv);
            }

            Ok(response)
        }
    }
}
