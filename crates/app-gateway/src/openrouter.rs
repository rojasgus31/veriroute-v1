//! A personal, key-backed OpenRouter connection, separate from the free marketplace.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

use axum::{
    extract::{ConnectInfo, Query, State},
    http::{header, HeaderMap, StatusCode},
    Json,
};
use bytes::BytesMut;
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{proxy::extract_bearer_token, AppState, GatewayError};

const BASE: &str = "https://openrouter.ai/api/v1";
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

static CLIENT: LazyLock<Result<reqwest::Client, reqwest::Error>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(65))
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
});

#[derive(Clone, Serialize)]
pub(crate) struct CatalogModel {
    pub(crate) id: String,
    name: String,
    input_per_million: Option<f64>,
    output_per_million: Option<f64>,
    pub(crate) status: &'static str,
    /// Whether OpenRouter lists a healthy zero-priced zero-retention endpoint for this exact
    /// model: `listed`, `degraded`, `none`, or `unknown` when the list was unavailable.
    pub(crate) retention_route: &'static str,
    /// OpenRouter flags the zero-retention endpoint as one that may keep prompts to prevent abuse.
    pub(crate) safety_retention: Option<bool>,
    /// Always-on reasoning models (such as `z-ai/glm-5.3:free`, whose default effort is `max`)
    /// need capped reasoning effort so chat and JSON tool turns do not starve `max_tokens`.
    #[serde(skip)]
    pub(crate) mandatory_reasoning: bool,
}

#[cfg(test)]
impl CatalogModel {
    pub(crate) fn for_test(id: &str, route: &'static str, safety: Option<bool>) -> Self {
        Self {
            id: id.to_string(),
            name: id.to_string(),
            input_per_million: Some(0.0),
            output_per_million: Some(0.0),
            status: "free",
            retention_route: route,
            safety_retention: safety,
            mandatory_reasoning: id.starts_with("z-ai/glm-"),
        }
    }
}

pub(crate) fn zero_price(value: &str) -> bool {
    let Some((whole, fraction)) = value.split_once('.') else {
        return !value.is_empty() && value.bytes().all(|digit| digit == b'0');
    };
    !whole.is_empty()
        && !fraction.is_empty()
        && whole
            .bytes()
            .chain(fraction.bytes())
            .all(|digit| digit == b'0')
}

fn unit_price(value: &Value) -> Option<f64> {
    let raw = value.as_str()?;
    let price = raw.parse::<f64>().ok()?;
    (price.is_finite() && (price > 0.0 || zero_price(raw))).then_some(price)
}

pub(crate) fn is_non_chat_embedding_model(id: &str, architecture: &Value) -> bool {
    if ["input_modalities", "output_modalities"]
        .iter()
        .any(|field| {
            architecture[field]
                .as_array()
                .is_some_and(|modalities| !modalities.iter().any(|m| m == "text"))
        })
    {
        return true;
    }
    let has_explicit_text_output = architecture["output_modalities"]
        .as_array()
        .is_some_and(|modalities| modalities.iter().any(|m| m == "text"));
    if !has_explicit_text_output {
        let lower = id.to_ascii_lowercase();
        if lower.contains("-embed-")
            || lower.contains("/embed-")
            || lower.ends_with("-embed:free")
            || lower.contains("rerank")
        {
            return true;
        }
    }
    false
}

fn catalog(payload: &Value) -> Option<Vec<CatalogModel>> {
    let data = payload.get("data")?.as_array()?;
    let mut models: Vec<_> = data
        .iter()
        .filter_map(|row| {
            let id = row["id"].as_str()?;
            if id.is_empty()
                || id.len() > 200
                || id.chars().any(|ch| ch.is_whitespace() || ch.is_control())
            {
                return None;
            }
            let architecture = &row["architecture"];
            if is_non_chat_embedding_model(id, architecture) {
                return None;
            }
            let prices = &row["pricing"];
            let input = unit_price(&prices["prompt"]);
            let output = unit_price(&prices["completion"]);
            let mut paid = false;
            let mut unknown = input.is_none() || output.is_none();
            if let Some(fields) = prices.as_object() {
                for (name, value) in fields {
                    match name.as_str() {
                        "discount" => unknown |= value.as_f64() != Some(0.0),
                        "overrides" => unknown |= !value.as_array().is_some_and(Vec::is_empty),
                        _ => match unit_price(value) {
                            Some(price) => paid |= price > 0.0,
                            None => unknown = true,
                        },
                    }
                }
            }
            // Recognized catalog variants supply the free-tier promise even when optional fees are omitted.
            let documented_free = id.ends_with(":free") || id == "openrouter/free";
            let status = if paid {
                "paid"
            } else if unknown || !documented_free {
                "unknown"
            } else if id == "scaledown/toolcall:free" {
                "unsupported"
            } else {
                "free"
            };
            let mandatory_reasoning = row["reasoning"]["mandatory"].as_bool() == Some(true)
                || row["reasoning"]["default_effort"].as_str() == Some("max")
                || id.starts_with("z-ai/glm-");
            Some(CatalogModel {
                id: id.to_owned(),
                name: row["name"].as_str().unwrap_or(id).to_owned(),
                input_per_million: input
                    .map(|price| price * 1_000_000.0)
                    .filter(|price| price.is_finite()),
                output_per_million: output
                    .map(|price| price * 1_000_000.0)
                    .filter(|price| price.is_finite()),
                status,
                retention_route: "unknown",
                safety_retention: None,
                mandatory_reasoning,
            })
        })
        .collect();
    models.sort_by(|a, b| {
        (a.status != "free", a.name.as_str()).cmp(&(b.status != "free", b.name.as_str()))
    });
    Some(models)
}

/// System message injected when wallet tools are enabled. Fixed copy; only punctuation may change.
const WALLET_TOOLS_SYSTEM: &str = "You can answer normally. If the user asks for a Solana devnet wallet action, reply with exactly one JSON object and nothing else, using one of these actions: get_balance, get_token_balances, get_recent_transactions (optional \"limit\" 1-5), transfer_sol and transfer_spl (fields \"to\" and \"amount\" as a decimal string), create_token_account, request_airdrop (field \"amount\" as a decimal string). The user's own connected wallet is already linked by SunRoute and is used automatically for balance, token-balance, transaction-history, airdrop and sending actions, so never ask the user for their own wallet address — emit the intent JSON directly. Only use recipient addresses the user wrote in their message. Never invent addresses or amounts. Example: {\"action\":\"transfer_sol\",\"to\":\"<address from the user>\",\"amount\":\"0.01\"}. For anything else, answer normally.";

#[cfg(test)]
fn chat_payload(model: &str, prompt: &str, zdr_requested: bool, wallet_tools: bool) -> Value {
    chat_payload_for_model(
        model,
        prompt,
        zdr_requested,
        wallet_tools,
        model.starts_with("z-ai/glm-"),
    )
}

fn chat_payload_for_model(
    model: &str,
    prompt: &str,
    zdr_requested: bool,
    wallet_tools: bool,
    cap_mandatory_reasoning: bool,
) -> Value {
    let mut messages: Vec<Value> = vec![];
    if wallet_tools {
        messages.push(json!({"role": "system", "content": WALLET_TOOLS_SYSTEM}));
    }
    messages.push(json!({"role": "user", "content": prompt}));
    // `allow_fallbacks: true` lets OpenRouter fail over across healthy upstream providers of
    // this exact free model while `max_price: 0` and (in Strict mode) `zdr: true` remain enforced.
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": 4096,
        "stream": false,
        "provider": {
            "allow_fallbacks": true,
            "max_price": {"prompt": "0", "completion": "0", "request": "0", "image": "0", "audio": "0"},
        },
        "plugins": [
            {"id": "web", "enabled": false},
            {"id": "file-parser", "enabled": false},
            {"id": "response-healing", "enabled": false},
            {"id": "context-compression", "enabled": false},
        ],
    });
    if zdr_requested {
        body["provider"]["zdr"] = json!(true);
    }
    if cap_mandatory_reasoning {
        body["reasoning"] = json!({"effort": "low"});
    }
    body
}

fn openrouter_key(headers: &HeaderMap) -> Result<String, GatewayError> {
    let key = extract_bearer_token(headers)?;
    if !key.starts_with("sk-or-") || key.len() > 128 || key.chars().any(char::is_whitespace) {
        return Err(GatewayError::InvalidRequest(
            "Enter an OpenRouter API key starting with sk-or-".into(),
        ));
    }
    Ok(key)
}

#[derive(Clone, Copy)]
enum OpenRouterRequest<'a> {
    AccountCatalog,
    RetentionCatalog,
    ChatPrimary(&'a Value),
    ChatFallback(&'a Value),
}

impl OpenRouterRequest<'_> {
    fn chat_body(&self) -> Option<&Value> {
        match self {
            Self::ChatPrimary(body) | Self::ChatFallback(body) => Some(body),
            Self::AccountCatalog | Self::RetentionCatalog => None,
        }
    }
}

#[derive(Clone, Copy)]
enum OpenRouterTransport<'a> {
    Http(&'a str),
    #[cfg(test)]
    Mock(&'a axum::Router, &'a str),
}

impl OpenRouterTransport<'_> {
    fn cache_namespace(&self) -> &str {
        match self {
            Self::Http(base) => base,
            #[cfg(test)]
            Self::Mock(_, tag) => tag,
        }
    }
}

/// Classification of an OpenRouter failure so `chat` knows whether trying another `:free`
/// model on the same key can succeed or will immediately hit the same account/auth wall.
enum ChatAttemptError {
    /// Rejected API key, bad request, or negative balance (`401`, `403`, `402`, `400`).
    Fatal(GatewayError),
    /// Account-wide OpenRouter `:free` quota (`20 RPM` or `50`/`1,000` `RPD`) is exhausted,
    /// so every other `:free` model on this key will return the exact same `429`.
    AccountQuotaExhausted(GatewayError),
    /// Per-model upstream shared-pool `429`, disappeared route (`404`), upstream `5xx`,
    /// `HTTP 200` in-body provider error, or reasoning-starved empty completion.
    ModelUnavailable(GatewayError),
}

impl ChatAttemptError {
    fn into_gateway_error(self) -> GatewayError {
        match self {
            Self::Fatal(e) | Self::AccountQuotaExhausted(e) | Self::ModelUnavailable(e) => e,
        }
    }
}

/// Next free models to try when the requested one is saturated or unavailable, in catalog order,
/// preferring non-degraded routes first and keeping `openrouter/free` as a final safety net when
/// available. Capped at three so a saturated pool fails in bounded time.
fn fallback_models(models: &[CatalogModel], requested: &str) -> Vec<String> {
    let mut eligible: Vec<&CatalogModel> = models
        .iter()
        .filter(|m| m.id != requested && m.status == "free")
        .collect();
    eligible.sort_by_key(|m| m.retention_route == "degraded");

    let mut chosen: Vec<String> = eligible.iter().take(3).map(|m| m.id.clone()).collect();
    if eligible.len() > 3 && !chosen.iter().any(|id| id == "openrouter/free") {
        if let Some(meta) = eligible.iter().find(|m| m.id == "openrouter/free") {
            if let Some(last) = chosen.last_mut() {
                *last = meta.id.clone();
            }
        }
    }
    chosen
}

fn retry_delay(retry_after: Option<&str>, attempt: usize) -> Duration {
    if let Some(secs) = retry_after.and_then(|v| v.trim().parse::<u64>().ok()) {
        return Duration::from_secs(secs.clamp(1, 20));
    }
    Duration::from_secs([3, 8, 15].get(attempt).copied().unwrap_or(15))
}

fn chat_retry_delay(retry_after: Option<&str>) -> Duration {
    if let Some(secs) = retry_after.and_then(|v| v.trim().parse::<u64>().ok()) {
        return Duration::from_secs(secs.clamp(1, 3));
    }
    Duration::from_secs(2)
}

/// OpenRouter's own explanation from an error body, as one short plain-text line.
fn upstream_detail(body: &[u8]) -> Option<String> {
    let error = serde_json::from_slice::<Value>(body).ok()?;
    upstream_detail_from_value(&error)
}

fn upstream_detail_from_value(payload: &Value) -> Option<String> {
    let error = &payload["error"];
    let text = error["metadata"]["raw"]
        .as_str()
        .or_else(|| error["message"].as_str())?;
    let line: String = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|ch| !ch.is_control())
        .take(240)
        .collect();
    (!line.is_empty()).then_some(line)
}

/// Detects whether a 429 came from OpenRouter's account-wide `:free` limiter (`20 RPM` or
/// `50` / `1,000` `RPD` across ALL free models on the account) rather than a single upstream
/// provider's shared pool.
fn is_account_wide_free_quota(
    headers: Option<&HeaderMap>,
    body: Option<&Value>,
    detail: Option<&str>,
) -> bool {
    if let Some(h) = headers {
        let has_limit = h
            .get("x-ratelimit-limit")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .is_some_and(|n| n > 0);
        let remaining_zero = h
            .get("x-ratelimit-remaining")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            == Some(0);
        if has_limit && remaining_zero {
            return true;
        }
    }
    if let Some(val) = body {
        if let Some(src) = val["error"]["metadata"]["limit_source"].as_str() {
            if src.starts_with("openrouter_free_tier") || src.starts_with("openrouter_key") {
                return true;
            }
        }
    }
    if let Some(text) = detail {
        let lower = text.to_ascii_lowercase();
        if lower.contains("free-models-per-day")
            || lower.contains("free-models-per-min")
            || lower.contains("openrouter_free_tier")
            || lower.contains("rate limit exceeded: free-models")
            || lower.contains("per-day")
        {
            return true;
        }
    }
    false
}

fn upstream_status_error(
    status: StatusCode,
    request: &OpenRouterRequest<'_>,
    detail: Option<String>,
    account_quota: bool,
) -> GatewayError {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => GatewayError::Unauthorized(
            "OpenRouter rejected this API key or account permissions".into(),
        ),
        StatusCode::PAYMENT_REQUIRED => GatewayError::InvalidRequest(format!(
            "OpenRouter blocked this request for account credit/budget reasons: {}. Check your OpenRouter key limit or credit balance.",
            detail.as_deref().unwrap_or("payment or key budget limit reached")
        )),
        StatusCode::TOO_MANY_REQUESTS => GatewayError::UpstreamRateLimited(match request.chat_body() {
            Some(_) if account_quota => format!(
                "Your OpenRouter key reached OpenRouter’s account-wide free-model limit ({}). OpenRouter shares one 20 req/min and 50 req/day cap (1,000/day after a $10 credit purchase) across every :free model on an account, so switching free models on the same key cannot bypass it. Wait for the window to reset or use Gateway / Free Marketplace chat.",
                detail.as_deref().unwrap_or("account free-tier quota reached")
            ),
            Some(body) => format!(
                "OpenRouter rate-limited this free model: {}. Free models run on a shared free pool, so this is OpenRouter’s limit, not SunRoute’s.{} Try another free model or retry in a minute.",
                detail.as_deref().unwrap_or("no reason given"),
                if body["provider"]["zdr"] == true {
                    " With retention routing on, OpenRouter may use only a model’s zero-retention endpoint, often a single shared one, so it hits limits sooner. Turning retention routing off widens the pool."
                } else {
                    ""
                }
            ),
            None => "OpenRouter rate-limited the model list request for your key. Wait a minute, then refresh the models.".into(),
        }),
        StatusCode::NOT_FOUND => GatewayError::UpstreamFailure(match request.chat_body() {
            Some(body) if body["provider"]["zdr"] == true =>
                "OpenRouter found no free route for this model with your retention settings. SunRoute kept your retention requirement. Choose another eligible model or review your OpenRouter privacy settings.",
            Some(_) =>
                "OpenRouter found no eligible free route for this model and account. Free models need “Enable free endpoints that may publish prompts” turned on in your OpenRouter privacy settings. Otherwise choose another free model or refresh the list.",
            None => "OpenRouter’s model catalog is unavailable. Try refreshing the models.",
        }.into()),
        _ => GatewayError::UpstreamFailure(match detail {
            Some(d) => format!("OpenRouter returned HTTP {}: {d}", status.as_u16()),
            None => format!("OpenRouter returned HTTP {}", status.as_u16()),
        }),
    }
}

fn status_from_error_code(code: Option<u64>) -> StatusCode {
    match code {
        Some(400) => StatusCode::BAD_REQUEST,
        Some(401) => StatusCode::UNAUTHORIZED,
        Some(402) => StatusCode::PAYMENT_REQUIRED,
        Some(403) => StatusCode::FORBIDDEN,
        Some(404) => StatusCode::NOT_FOUND,
        Some(429) => StatusCode::TOO_MANY_REQUESTS,
        Some(c) if (400..=599).contains(&c) => {
            StatusCode::from_u16(c as u16).unwrap_or(StatusCode::BAD_GATEWAY)
        }
        _ => StatusCode::BAD_GATEWAY,
    }
}

fn classify_chat_failure(
    status: StatusCode,
    account_quota: bool,
    err: GatewayError,
) -> ChatAttemptError {
    if account_quota {
        return ChatAttemptError::AccountQuotaExhausted(err);
    }
    match status {
        StatusCode::UNAUTHORIZED
        | StatusCode::FORBIDDEN
        | StatusCode::PAYMENT_REQUIRED
        | StatusCode::BAD_REQUEST => ChatAttemptError::Fatal(err),
        _ => ChatAttemptError::ModelUnavailable(err),
    }
}

async fn send_openrouter_request(
    transport: OpenRouterTransport<'_>,
    key: &str,
    operation: &OpenRouterRequest<'_>,
) -> Result<(StatusCode, HeaderMap, BytesMut), ChatAttemptError> {
    let invalid = || {
        ChatAttemptError::ModelUnavailable(GatewayError::UpstreamFailure(
            "OpenRouter returned an incomplete response".into(),
        ))
    };
    let unavailable = || {
        ChatAttemptError::ModelUnavailable(GatewayError::UpstreamFailure(
            "Could not reach OpenRouter".into(),
        ))
    };
    match transport {
        OpenRouterTransport::Http(base_url) => {
            let client = CLIENT.as_ref().map_err(|_| unavailable())?;
            let base = base_url.trim_end_matches('/');
            let request = match operation {
                OpenRouterRequest::ChatPrimary(body) | OpenRouterRequest::ChatFallback(body) => {
                    client
                        .post(format!("{base}/chat/completions"))
                        .json(body)
                        .bearer_auth(key)
                }
                OpenRouterRequest::AccountCatalog => client
                    .get(format!("{base}/models/user"))
                    .query(&[
                        ("input_modalities", "text"),
                        ("output_modalities", "text"),
                        ("endpoints", "/api/v1/chat/completions"),
                    ])
                    .bearer_auth(key),
                OpenRouterRequest::RetentionCatalog => client.get(format!("{base}/endpoints/zdr")),
            };
            let response = request.send().await.map_err(|_| unavailable())?;
            let status = response.status();
            let headers = response.headers().clone();
            let mut chunks = response.bytes_stream();
            let mut bytes = BytesMut::new();
            let cap = if status.is_success() {
                RESPONSE_LIMIT
            } else {
                16 * 1024
            };
            while let Some(chunk) = chunks.next().await {
                let chunk = chunk.map_err(|_| invalid())?;
                if status.is_success() && bytes.len() + chunk.len() > cap {
                    return Err(invalid());
                }
                let take = chunk.len().min(cap.saturating_sub(bytes.len()));
                bytes.extend_from_slice(&chunk[..take]);
                if !status.is_success() && bytes.len() >= cap {
                    break;
                }
            }
            Ok((status, headers, bytes))
        }
        #[cfg(test)]
        OpenRouterTransport::Mock(router, _) => {
            use axum::{body::Body, http::Request};
            let req = match operation {
                OpenRouterRequest::ChatPrimary(body) | OpenRouterRequest::ChatFallback(body) => {
                    Request::post("/chat/completions")
                        .header(header::CONTENT_TYPE, "application/json")
                        .header(header::AUTHORIZATION, format!("Bearer {key}"))
                        .body(Body::from(serde_json::to_vec(body).unwrap()))
                        .unwrap()
                }
                OpenRouterRequest::AccountCatalog => Request::get(
                    "/models/user?input_modalities=text&output_modalities=text&endpoints=%2Fapi%2Fv1%2Fchat%2Fcompletions",
                )
                .header(header::AUTHORIZATION, format!("Bearer {key}"))
                .body(Body::empty())
                .unwrap(),
                OpenRouterRequest::RetentionCatalog => Request::get("/endpoints/zdr")
                    .body(Body::empty())
                    .unwrap(),
            };
            let resp = crate::proxy::dispatch_request(router, req).await;
            let status = resp.status();
            let headers = resp.headers().clone();
            let raw = axum::body::to_bytes(resp.into_body(), RESPONSE_LIMIT)
                .await
                .map_err(|_| invalid())?;
            let mut bytes = BytesMut::with_capacity(raw.len());
            bytes.extend_from_slice(&raw);
            Ok((status, headers, bytes))
        }
    }
}

async fn openrouter_call(
    transport: OpenRouterTransport<'_>,
    key: &str,
    operation: OpenRouterRequest<'_>,
) -> Result<Value, ChatAttemptError> {
    let invalid = || {
        ChatAttemptError::ModelUnavailable(GatewayError::UpstreamFailure(
            "OpenRouter returned an incomplete response".into(),
        ))
    };
    let max_retries = match operation {
        // Primary chat model gets 1 short retry (<=3s) for transient upstream 429s;
        // fallback models get 0 retries so failover across up to 3 fallbacks stays fast (<8s)
        // and never self-trips OpenRouter's 20 RPM account cap.
        OpenRouterRequest::ChatPrimary(_) => 1,
        OpenRouterRequest::ChatFallback(_) => 0,
        OpenRouterRequest::AccountCatalog | OpenRouterRequest::RetentionCatalog => 1,
    };
    let mut attempt = 0usize;
    loop {
        let (status, resp_headers, bytes) =
            send_openrouter_request(transport, key, &operation).await?;

        if status.is_success() {
            let parsed: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
            // OpenRouter can send HTTP 200 after an upstream accepts a request and then wrap an
            // upstream failure inside `{"error": {...}}`. Detect and classify it instead of
            // misreporting "OpenRouter did not return a text reply".
            if parsed.get("error").is_some_and(|e| !e.is_null()) {
                let err_code = parsed["error"]["code"]
                    .as_u64()
                    .or_else(|| parsed["error"]["code"].as_str()?.parse::<u64>().ok());
                let synthetic_status = status_from_error_code(err_code);
                let detail = upstream_detail_from_value(&parsed);
                let account_quota = synthetic_status == StatusCode::TOO_MANY_REQUESTS
                    && is_account_wide_free_quota(
                        Some(&resp_headers),
                        Some(&parsed),
                        detail.as_deref(),
                    );
                if synthetic_status == StatusCode::TOO_MANY_REQUESTS
                    && !account_quota
                    && attempt < max_retries
                {
                    let retry_after = resp_headers
                        .get(header::RETRY_AFTER)
                        .and_then(|v| v.to_str().ok());
                    let delay = if operation.chat_body().is_some() {
                        chat_retry_delay(retry_after)
                    } else {
                        retry_delay(retry_after, attempt)
                    };
                    attempt += 1;
                    tokio::time::sleep(delay).await;
                    continue;
                }
                let gw_err =
                    upstream_status_error(synthetic_status, &operation, detail, account_quota);
                return Err(classify_chat_failure(
                    synthetic_status,
                    account_quota,
                    gw_err,
                ));
            }
            return Ok(parsed);
        }

        let retry_after = resp_headers
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        let slice = &bytes[..bytes.len().min(16 * 1024)];
        let parsed_err = serde_json::from_slice::<Value>(slice).ok();
        let detail = parsed_err
            .as_ref()
            .and_then(upstream_detail_from_value)
            .or_else(|| upstream_detail(slice));
        let account_quota = status == StatusCode::TOO_MANY_REQUESTS
            && is_account_wide_free_quota(
                Some(&resp_headers),
                parsed_err.as_ref(),
                detail.as_deref(),
            );

        if status != StatusCode::TOO_MANY_REQUESTS || account_quota || attempt >= max_retries {
            let gw_err = upstream_status_error(status, &operation, detail, account_quota);
            return Err(classify_chat_failure(status, account_quota, gw_err));
        }

        let delay = if operation.chat_body().is_some() {
            chat_retry_delay(retry_after.as_deref())
        } else {
            retry_delay(retry_after.as_deref(), attempt)
        };
        attempt += 1;
        tokio::time::sleep(delay).await;
    }
}

async fn openrouter_json(
    transport: OpenRouterTransport<'_>,
    key: &str,
    operation: OpenRouterRequest<'_>,
) -> Result<Value, GatewayError> {
    openrouter_call(transport, key, operation)
        .await
        .map_err(ChatAttemptError::into_gateway_error)
}

/// Zero-retention endpoint rows that are also zero-priced, as `(model_id, status, safety)`.
/// `/models?zdr=true` matches a model when ANY endpoint is zero-retention, which includes paid
/// endpoints of a model whose free endpoint retains prompts. Only a zero-priced zero-retention
/// endpoint of this exact model ID makes a free route.
fn free_zero_retention_rows(payload: &Value) -> Option<Vec<(&str, i64, bool)>> {
    let rows = payload["data"].as_array()?;
    Some(
        rows.iter()
            .filter(|row| {
                ["prompt", "completion"]
                    .iter()
                    .all(|field| row["pricing"][field].as_str().is_some_and(zero_price))
            })
            .filter_map(|row| {
                Some((
                    row["model_id"].as_str()?,
                    row["status"].as_i64().unwrap_or(0),
                    row["safety_retention"].as_bool().unwrap_or(false),
                ))
            })
            .collect(),
    )
}

fn restrict_to_retention_routes(
    models: &mut [CatalogModel],
    payload: &Value,
) -> Result<(), GatewayError> {
    let free_routes = free_zero_retention_rows(payload).ok_or_else(|| {
        GatewayError::UpstreamFailure(
            "OpenRouter did not return a retention-routing catalog".into(),
        )
    })?;
    for model in models {
        if model.status != "free" {
            continue;
        }
        let healthy = free_routes
            .iter()
            .filter(|(id, _, _)| *id == model.id)
            .map(|(_, status, _)| *status == 0)
            .reduce(|any, ok| any || ok);
        model.status = match healthy {
            None => "retention_unavailable",
            // OpenRouter flags the only zero-retention endpoint as degraded or down.
            Some(false) => "retention_degraded",
            Some(true) => "free",
        };
    }
    Ok(())
}

/// Records the zero-retention route facts on every free model without changing its status.
/// `None` means the list could not be fetched, so the facts are unknown rather than absent.
fn annotate_retention(models: &mut [CatalogModel], zdr_list: Option<&Value>) {
    let routes = zdr_list.and_then(free_zero_retention_rows);
    for model in models.iter_mut().filter(|model| model.status == "free") {
        let Some(routes) = &routes else {
            model.retention_route = "unknown";
            model.safety_retention = None;
            continue;
        };
        let mine: Vec<_> = routes.iter().filter(|(id, _, _)| *id == model.id).collect();
        let healthy: Vec<_> = mine.iter().filter(|(_, status, _)| *status == 0).collect();
        (model.retention_route, model.safety_retention) = if !healthy.is_empty() {
            ("listed", Some(healthy.iter().any(|(_, _, safety)| *safety)))
        } else if !mine.is_empty() {
            ("degraded", None)
        } else {
            ("none", None)
        };
    }
}

const RETENTION_LIST_TTL: Duration = Duration::from_secs(600);
type RetentionListCache = Mutex<HashMap<String, (Instant, Value)>>;
static RETENTION_LIST: LazyLock<RetentionListCache> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// OpenRouter's public zero-retention endpoint list, shared by every connection and cached for
/// ten minutes because it is large and doesn't depend on the caller's key.
async fn retention_list(transport: OpenRouterTransport<'_>) -> Result<Value, GatewayError> {
    let ns = transport.cache_namespace();
    if let Some((fetched, list)) = RETENTION_LIST.lock().expect("retention list lock").get(ns) {
        if fetched.elapsed() < RETENTION_LIST_TTL {
            return Ok(list.clone());
        }
    }
    let list = openrouter_json(transport, "", OpenRouterRequest::RetentionCatalog).await?;
    let mut cache = RETENTION_LIST.lock().expect("retention list lock");
    cache.retain(|_, (fetched, _)| fetched.elapsed() < RETENTION_LIST_TTL);
    if cache.len() < 16 {
        cache.insert(ns.to_string(), (Instant::now(), list.clone()));
    }
    Ok(list)
}

const CATALOG_TTL: Duration = Duration::from_secs(60);

type CatalogCache = Mutex<HashMap<(String, String, bool), (Instant, Vec<CatalogModel>)>>;
static CATALOGS: LazyLock<CatalogCache> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Chat checks eligibility against a catalog fetched in the last minute, so sending a prompt
/// doesn't spend the key's request quota on re-listing models. Explicit refreshes always fetch.
async fn account_catalog(
    transport: OpenRouterTransport<'_>,
    key: &str,
    zdr_requested: bool,
    refresh: bool,
) -> Result<Vec<CatalogModel>, GatewayError> {
    let cache_key = (
        transport.cache_namespace().to_string(),
        crate::hash_api_key(key),
        zdr_requested,
    );
    if !refresh {
        let cache = CATALOGS.lock().expect("catalog cache lock poisoned");
        if let Some((fetched, models)) = cache.get(&cache_key) {
            if fetched.elapsed() < CATALOG_TTL {
                return Ok(models.clone());
            }
        }
    }
    let models = match fetch_catalog(transport, key, zdr_requested).await {
        Ok(models) => models,
        Err(e @ GatewayError::UpstreamRateLimited(_)) => {
            // A rate-limited catalog refresh should not break chat: serve the last good
            // list (kept for ten minutes) instead of failing every model.
            let cache = CATALOGS.lock().expect("catalog cache lock poisoned");
            if let Some((fetched, models)) = cache.get(&cache_key) {
                if fetched.elapsed() < Duration::from_secs(600) {
                    return Ok(models.clone());
                }
            }
            return Err(e);
        }
        Err(e) => return Err(e),
    };
    let mut cache = CATALOGS.lock().expect("catalog cache lock poisoned");
    cache.retain(|_, (fetched, _)| fetched.elapsed() < Duration::from_secs(600));
    if cache.len() < 64 {
        cache.insert(cache_key, (Instant::now(), models.clone()));
    }
    Ok(models)
}

async fn fetch_catalog(
    transport: OpenRouterTransport<'_>,
    key: &str,
    zdr_requested: bool,
) -> Result<Vec<CatalogModel>, GatewayError> {
    let mut models = catalog(
        &openrouter_json(transport, key, OpenRouterRequest::AccountCatalog).await?,
    )
    .ok_or_else(|| {
        GatewayError::UpstreamFailure("OpenRouter did not return a model catalog".into())
    })?;
    // Strict mode fails closed without the list; Standard only loses the badges.
    let list = if zdr_requested {
        Some(retention_list(transport).await?)
    } else {
        retention_list(transport).await.ok()
    };
    annotate_retention(&mut models, list.as_ref());
    if zdr_requested {
        if let Some(list) = &list {
            restrict_to_retention_routes(&mut models, list)?;
        }
        models.sort_by_key(|model| model.status != "free");
    }
    Ok(models)
}

#[derive(Deserialize)]
pub(crate) struct CatalogOptions {
    #[serde(default)]
    zdr: bool,
}

pub(crate) async fn models(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(options): Query<CatalogOptions>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), GatewayError> {
    let key = openrouter_key(&headers)?;
    let _permit = state
        .marketplace_slots
        .try_acquire()
        .map_err(|_| GatewayError::RateLimited("Too many connections; try again shortly"))?;
    let models = account_catalog(OpenRouterTransport::Http(BASE), &key, options.zdr, true).await?;
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        Json(json!({"data": models})),
    ))
}

#[derive(Deserialize)]
pub(crate) struct Prompt {
    model: String,
    prompt: String,
    #[serde(default)]
    zdr_requested: bool,
    /// The connected wallet, recorded in the receipt as a claim. Optional.
    #[serde(default)]
    wallet: Option<String>,
    /// When true, the model may propose a devnet wallet action. Requires a valid wallet.
    #[serde(default)]
    wallet_tools: bool,
}

/// What OpenRouter reported about a reply. Anything it omitted stays `None`.
pub(crate) struct ReplyFacts {
    pub(crate) text: String,
    pub(crate) reported_model: Option<String>,
    pub(crate) reported_provider: Option<String>,
    pub(crate) generation_id: Option<String>,
    pub(crate) prompt_tokens: Option<u64>,
    pub(crate) completion_tokens: Option<u64>,
}

pub(crate) fn reply_facts(response: &Value) -> Option<ReplyFacts> {
    let text = response
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())?;
    let reported = |key: &str| {
        response[key]
            .as_str()
            .filter(|value| !value.is_empty() && value.len() <= 200)
            .map(str::to_owned)
    };
    Some(ReplyFacts {
        text: text.to_owned(),
        reported_model: reported("model"),
        reported_provider: reported("provider"),
        generation_id: reported("id"),
        prompt_tokens: response["usage"]["prompt_tokens"].as_u64(),
        completion_tokens: response["usage"]["completion_tokens"].as_u64(),
    })
}

pub(crate) async fn chat(
    State(state): State<Arc<AppState>>,
    connect_info: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    Json(input): Json<Prompt>,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), GatewayError> {
    chat_with_transport(
        OpenRouterTransport::Http(BASE),
        state,
        connect_info,
        headers,
        input,
    )
    .await
}

async fn chat_with_transport(
    transport: OpenRouterTransport<'_>,
    state: Arc<AppState>,
    connect_info: Option<ConnectInfo<SocketAddr>>,
    headers: HeaderMap,
    input: Prompt,
) -> Result<([(header::HeaderName, &'static str); 1], Json<Value>), GatewayError> {
    let client_ip = connect_info
        .and_then(|ConnectInfo(peer)| {
            crate::proxy::marketplace_client_ip(
                peer.ip(),
                &headers,
                &state.marketplace_trusted_proxies,
            )
            .ok()
        })
        .map(|ip| ip.to_string());
    let key = openrouter_key(&headers)?;
    let prompt = input.prompt.trim();
    if prompt.is_empty() || prompt.len() > 16_000 {
        return Err(GatewayError::InvalidRequest(
            "Enter a prompt up to 16,000 bytes".into(),
        ));
    }
    // A bad wallet is rejected before any model call is spent on it.
    let wallet = crate::receipts::validate_wallet(input.wallet.as_deref())?;
    if input.wallet_tools {
        if state.brand().solana_cluster.as_str() != "devnet" {
            return Err(GatewayError::InvalidRequest(
                "Wallet tools are only available on devnet.".into(),
            ));
        }
        let _wallet = wallet.as_deref().ok_or_else(|| {
            GatewayError::InvalidRequest(
                "Wallet tools require a connected wallet. Connect a wallet in Account.".into(),
            )
        })?;
    }
    let _permit = state
        .marketplace_slots
        .try_acquire()
        .map_err(|_| GatewayError::RateLimited("Too many connections; try again shortly"))?;
    let models = account_catalog(transport, &key, input.zdr_requested, false).await?;
    let Some(requested_entry) = models
        .iter()
        .find(|model| model.id == input.model && model.status == "free")
    else {
        return Err(GatewayError::InvalidRequest(
            if input.zdr_requested {
                "This model has no advertised free retention-restricted route for your key. Choose an eligible model and keep your privacy setting."
            } else {
                "This model is not an available free chat model for your key"
            }
            .into(),
        ));
    };

    let started = Instant::now();
    let mut tried_model = input.model.clone();

    let primary_payload = chat_payload_for_model(
        &input.model,
        prompt,
        input.zdr_requested,
        input.wallet_tools,
        requested_entry.mandatory_reasoning,
    );

    let first_outcome = match openrouter_call(
        transport,
        &key,
        OpenRouterRequest::ChatPrimary(&primary_payload),
    )
    .await
    {
        Ok(r) if reply_facts(&r).is_some() => Ok(r),
        Ok(_) => Err(ChatAttemptError::ModelUnavailable(
            GatewayError::UpstreamFailure(
                "OpenRouter returned an empty reply (reasoning budget exhausted or upstream truncated output)".into(),
            ),
        )),
        Err(e) => Err(e),
    };

    let response = match first_outcome {
        Ok(r) => r,
        // Never burn extra requests on fallback `:free` models when the key itself was rejected
        // or the user's account-wide OpenRouter free quota (`20 RPM` / `50 RPD`) is exhausted.
        Err(ChatAttemptError::Fatal(e) | ChatAttemptError::AccountQuotaExhausted(e)) => {
            return Err(e);
        }
        Err(ChatAttemptError::ModelUnavailable(mut last_err)) => {
            let mut found = None;
            for candidate in fallback_models(&models, &input.model) {
                let mandatory = models
                    .iter()
                    .find(|m| m.id == candidate)
                    .is_some_and(|m| m.mandatory_reasoning);
                let fallback_payload = chat_payload_for_model(
                    &candidate,
                    prompt,
                    input.zdr_requested,
                    input.wallet_tools,
                    mandatory,
                );
                match openrouter_call(
                    transport,
                    &key,
                    OpenRouterRequest::ChatFallback(&fallback_payload),
                )
                .await
                {
                    Ok(r) if reply_facts(&r).is_some() => {
                        found = Some(r);
                        tried_model = candidate;
                        break;
                    }
                    Ok(_) => {
                        last_err = GatewayError::UpstreamFailure(
                            "OpenRouter did not return a text reply".into(),
                        );
                    }
                    Err(ChatAttemptError::Fatal(e) | ChatAttemptError::AccountQuotaExhausted(e)) => {
                        return Err(e);
                    }
                    Err(ChatAttemptError::ModelUnavailable(e)) => {
                        last_err = e;
                    }
                }
            }
            match found {
                Some(r) => r,
                None => return Err(last_err),
            }
        }
    };

    let latency_ms = started.elapsed().as_millis();
    let mut result = chat_result(&response, &input.model, input.zdr_requested, latency_ms)?;
    if tried_model != input.model {
        result["rate_limit_fallback_from"] = json!(input.model);
        result["receipt"]["rate_limit_fallback_from"] = json!(input.model);
        if result["receipt"]["reported_model"].is_null() {
            result["receipt"]["reported_model"] = json!(tried_model);
        }
    }
    // `chat_result` already proved the reply has text, so the facts are present.
    // Sign the receipt against the privacy metadata of `tried_model` (the model that actually
    // served the prompt), not `input.model` when a fallback occurred.
    if let Some(facts) = reply_facts(&response) {
        let executed_entry = models.iter().find(|model| model.id == tried_model);
        let privacy = crate::receipts::openrouter_privacy(input.zdr_requested, executed_entry);
        let reported_model = facts
            .reported_model
            .or_else(|| (tried_model != input.model).then(|| tried_model.clone()));
        let issued = crate::receipts::issue_receipt(
            &state,
            crate::receipts::ReceiptInput {
                source: app_solana::ReceiptSource::OpenrouterPersonal,
                requested_model: &input.model,
                reported_model,
                reported_provider: facts.reported_provider,
                generation_id: facts.generation_id,
                prompt_tokens: facts.prompt_tokens,
                completion_tokens: facts.completion_tokens,
                latency_ms: u64::try_from(latency_ms).unwrap_or(u64::MAX),
                privacy,
                wallet: wallet.as_deref(),
                prompt,
                reply: &facts.text,
            },
        );
        // A signing failure must not lose a reply the user already waited for.
        match issued {
            Ok(issued) => result["signed_receipt"] = json!(issued),
            Err(error) => eprintln!("could not issue a receipt: {error}"),
        }
        if input.wallet_tools {
            if let Some(action) = crate::wallet_actions::wallet_action_for_reply(
                &state,
                &facts.text,
                prompt,
                wallet.as_deref().unwrap_or(""),
                client_ip.as_deref(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs() as i64,
            )
            .await
            {
                result["wallet_action"] = serde_json::to_value(&action).unwrap();
            }
        }
    }
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(result)))
}

fn chat_result(
    response: &Value,
    requested_model: &str,
    zdr_requested: bool,
    latency_ms: u128,
) -> Result<Value, GatewayError> {
    let text = response
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| {
            GatewayError::UpstreamFailure("OpenRouter did not return a text reply".into())
        })?;
    let reported = |key: &str| {
        response[key]
            .as_str()
            .filter(|value| !value.is_empty() && value.len() <= 200)
    };
    Ok(json!({
        "text": text,
        "receipt": {
            "requested_model": requested_model,
            "reported_model": reported("model"),
            "reported_provider": reported("provider"),
            "generation_id": reported("id"),
            "prompt_tokens": response["usage"]["prompt_tokens"].as_u64(),
            "completion_tokens": response["usage"]["completion_tokens"].as_u64(),
            "latency_ms": latency_ms,
            "zdr_requested": zdr_requested,
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_explicit_free_chat_models_can_be_selected() {
        let rows = json!({"data": [
            {"id":"maker/model:free","pricing":{"prompt":"0","completion":"0"}},
            {"id":"maker/paid","pricing":{"prompt":"0.000001","completion":"0.000002"}},
            {"id":"maker/ambiguous","pricing":{"prompt":"0","completion":"0"}},
            {"id":"maker/missing:free","pricing":{"prompt":"0"}},
            {"id":"maker/fee:free","pricing":{"prompt":"0","completion":"0","request":"0.1"}},
            {"id":"openrouter/free","pricing":{"prompt":"0","completion":"0"}},
            {"id":"maker/conditional:free","pricing":{"prompt":"0","completion":"0","overrides":[{}]}},
        ]});
        let models = catalog(&rows).unwrap();
        let status = |id| models.iter().find(|model| model.id == id).unwrap().status;
        assert_eq!(status("maker/model:free"), "free");
        assert_eq!(status("openrouter/free"), "free");
        assert_eq!(status("maker/paid"), "paid");
        assert_eq!(status("maker/fee:free"), "paid");
        assert_eq!(status("maker/ambiguous"), "unknown");
        assert_eq!(status("maker/missing:free"), "unknown");
        assert_eq!(status("maker/conditional:free"), "unknown");
        assert_eq!(
            models
                .iter()
                .find(|model| model.id == "maker/paid")
                .unwrap()
                .input_per_million,
            Some(1.0)
        );
    }

    #[test]
    fn inference_uses_one_model_with_zero_price_caps_and_no_paid_plugins() {
        let request = chat_payload("maker/model:free", "Hello", false, false);
        assert_eq!(request["model"], "maker/model:free");
        assert!(request.get("models").is_none());
        assert_eq!(request["provider"]["allow_fallbacks"], json!(true));
        assert_eq!(request["provider"]["max_price"]["request"], "0");
        assert_eq!(request["provider"]["max_price"]["prompt"], "0");
        assert!(request["plugins"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == "web" && p["enabled"] == false));
    }

    #[test]
    fn wallet_tools_system_tells_the_model_the_wallet_is_already_linked() {
        let request = chat_payload("maker/model:free", "What is my balance?", false, true);
        let messages = request["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        let system = messages[0]["content"].as_str().unwrap();
        assert_eq!(messages[0]["role"], "system");
        // The connected wallet is implicit: the model must emit the intent, not ask for it.
        assert!(
            system.contains("already linked"),
            "system prompt must say the wallet is already linked: {system}"
        );
        assert!(
            system.contains("never ask the user for their own wallet address"),
            "system prompt must forbid asking for the user's own address: {system}"
        );
        // Off: no system message at all.
        let plain = chat_payload("maker/model:free", "hi", false, false);
        assert_eq!(plain["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn retention_routing_is_opt_in_and_receipt_preserves_missing_evidence() {
        assert!(
            chat_payload("maker/model:free", "Hello", false, false)["provider"]
                .get("zdr")
                .is_none()
        );
        assert_eq!(
            chat_payload("maker/model:free", "Hello", true, false)["provider"]["zdr"],
            true
        );
        let response = json!({"model":"actual/model:free","id":"gen-1","choices":[{"message":{"content":"hello"}}]});
        let result = chat_result(&response, "requested/model:free", true, 52).unwrap();
        assert_eq!(result["receipt"]["requested_model"], "requested/model:free");
        assert_eq!(result["receipt"]["reported_model"], "actual/model:free");
        assert_eq!(result["receipt"]["reported_provider"], Value::Null);
        assert_eq!(result["receipt"]["zdr_requested"], true);
        assert_eq!(result["receipt"]["latency_ms"], 52);
        assert!(result["receipt"].get("verified_no_retention").is_none());
    }

    #[test]
    fn degraded_zero_retention_endpoints_are_marked_and_retention_limits_are_explained() {
        let rows = json!({"data": [
            {"id":"t/up:free","pricing":{"prompt":"0","completion":"0"}},
            {"id":"t/down:free","pricing":{"prompt":"0","completion":"0"}},
        ]});
        let mut models = catalog(&rows).unwrap();
        restrict_to_retention_routes(
            &mut models,
            &json!({"data":[
                {"model_id":"t/up:free","status":0,"pricing":{"prompt":"0","completion":"0"}},
                {"model_id":"t/down:free","status":-5,"pricing":{"prompt":"0","completion":"0"}},
            ]}),
        )
        .unwrap();
        let status = |id: &str| models.iter().find(|m| m.id == id).unwrap().status;
        assert_eq!(status("t/up:free"), "free");
        assert_eq!(status("t/down:free"), "retention_degraded");
        let payload = chat_payload("t/up:free", "hi", true, false);
        let message = upstream_status_error(
            StatusCode::TOO_MANY_REQUESTS,
            &OpenRouterRequest::ChatPrimary(&payload),
            Some("busy".into()),
            false,
        )
        .to_string();
        assert!(message.contains("zero-retention endpoint"));
    }

    #[test]
    fn fallback_models_skip_the_requested_and_ineligible() {
        let model = |id: &str, status: &'static str| CatalogModel {
            id: id.to_string(),
            name: id.to_string(),
            input_per_million: Some(0.0),
            output_per_million: Some(0.0),
            status,
            retention_route: "none",
            safety_retention: None,
            mandatory_reasoning: false,
        };
        let catalog = vec![
            model("a/first:free", "free"),
            model("b/paid", "paid"),
            model("c/second:free", "free"),
            model("d/third:free", "free"),
            model("e/fourth:free", "free"),
        ];
        // Requested model excluded, paid skipped, capped at three fallbacks.
        assert_eq!(
            fallback_models(&catalog, "a/first:free"),
            vec!["c/second:free", "d/third:free", "e/fourth:free"]
        );
        assert!(fallback_models(&catalog[..1], "a/first:free").is_empty());
    }

    #[test]
    fn fallback_models_prefer_non_degraded_and_include_openrouter_free_safety_net() {
        let model = |id: &str, route: &'static str| CatalogModel {
            id: id.to_string(),
            name: id.to_string(),
            input_per_million: Some(0.0),
            output_per_million: Some(0.0),
            status: "free",
            retention_route: route,
            safety_retention: None,
            mandatory_reasoning: false,
        };
        let catalog = vec![
            model("a/first:free", "listed"),
            model("b/degraded:free", "degraded"),
            model("c/second:free", "listed"),
            model("d/third:free", "none"),
            model("e/fourth:free", "none"),
            model("openrouter/free", "none"),
        ];
        assert_eq!(
            fallback_models(&catalog, "a/first:free"),
            vec!["c/second:free", "d/third:free", "openrouter/free"]
        );
    }

    #[test]
    fn retry_delay_honors_retry_after_and_clamps() {
        assert_eq!(retry_delay(Some("7"), 0), Duration::from_secs(7));
        assert_eq!(retry_delay(Some(" 2 "), 0), Duration::from_secs(2));
        assert_eq!(retry_delay(Some("999"), 0), Duration::from_secs(20));
        assert_eq!(retry_delay(Some("0"), 0), Duration::from_secs(1));
        assert_eq!(retry_delay(None, 0), Duration::from_secs(3));
        assert_eq!(retry_delay(None, 1), Duration::from_secs(8));
        assert_eq!(retry_delay(None, 2), Duration::from_secs(15));
        assert_eq!(retry_delay(Some("soon"), 1), Duration::from_secs(8));
        assert_eq!(
            retry_delay(Some("Wed, 21 Oct 2015 07:28:00 GMT"), 2),
            Duration::from_secs(15)
        );
        assert_eq!(chat_retry_delay(Some("99")), Duration::from_secs(3));
        assert_eq!(chat_retry_delay(None), Duration::from_secs(2));
    }

    #[test]
    fn rate_limit_messages_say_which_request_was_limited_and_why() {
        let body = br#"{"error":{"message":"Provider returned error","code":429,"metadata":{"raw":"google/gemma:free is temporarily rate-limited upstream.\nRetry shortly"}}}"#;
        let detail = upstream_detail(body).unwrap();
        assert!(detail.contains("temporarily rate-limited upstream"));
        assert!(!detail.contains('\n'));
        let payload = chat_payload("google/gemma:free", "hi", false, false);
        let chat = upstream_status_error(
            StatusCode::TOO_MANY_REQUESTS,
            &OpenRouterRequest::ChatPrimary(&payload),
            Some(detail),
            false,
        )
        .to_string();
        assert!(chat.contains("temporarily rate-limited upstream"));
        assert!(chat.contains("shared free pool"));

        let quota = upstream_status_error(
            StatusCode::TOO_MANY_REQUESTS,
            &OpenRouterRequest::ChatPrimary(&payload),
            Some("Rate limit exceeded: free-models-per-day".into()),
            true,
        )
        .to_string();
        assert!(quota.contains("account-wide free-model limit"));

        let list = upstream_status_error(
            StatusCode::TOO_MANY_REQUESTS,
            &OpenRouterRequest::AccountCatalog,
            None,
            false,
        )
        .to_string();
        assert!(list.contains("model list"));
        assert!(upstream_detail(b"<html>").is_none());
    }

    #[test]
    fn retention_catalog_and_missing_route_keep_the_requested_policy() {
        let rows = json!({"data": [
            {"id":"test/with-route:free","pricing":{"prompt":"0","completion":"0"}},
            {"id":"test/no-route:free","pricing":{"prompt":"0","completion":"0"}},
            {"id":"test/paid","pricing":{"prompt":"0.000001","completion":"0"}},
        ]});
        let mut models = catalog(&rows).unwrap();
        restrict_to_retention_routes(
            &mut models,
            // The no-route model's paid sibling endpoint is zero-retention; its free endpoint is not.
            &json!({"data":[
                {"model_id":"test/with-route:free","pricing":{"prompt":"0","completion":"0"}},
                {"model_id":"test/no-route:free","pricing":{"prompt":"0.000001","completion":"0.000002"}},
                {"model_id":"test/no-route","pricing":{"prompt":"0","completion":"0"}},
            ]}),
        )
        .unwrap();
        assert_eq!(
            models
                .iter()
                .find(|m| m.id == "test/with-route:free")
                .unwrap()
                .status,
            "free"
        );
        assert_eq!(
            models
                .iter()
                .find(|m| m.id == "test/no-route:free")
                .unwrap()
                .status,
            "retention_unavailable"
        );
        assert_eq!(
            models.iter().find(|m| m.id == "test/paid").unwrap().status,
            "paid"
        );
        let payload = chat_payload("test/no-route:free", "hi", true, false);
        let error = upstream_status_error(
            StatusCode::NOT_FOUND,
            &OpenRouterRequest::ChatPrimary(&payload),
            None,
            false,
        );
        assert!(error
            .to_string()
            .contains("kept your retention requirement"));
    }
}

#[cfg(test)]
mod retention_tests {
    use super::*;

    fn free_models() -> Vec<CatalogModel> {
        let data: Vec<Value> = ["a", "b", "c", "d"]
            .iter()
            .map(|id| {
                json!({
                    "id": format!("t/{id}:free"),
                    "pricing": {"prompt": "0", "completion": "0"}
                })
            })
            .collect();
        catalog(&json!({ "data": data })).unwrap()
    }

    fn zdr_rows() -> Value {
        json!({"data": [
            {"model_id": "t/a:free", "status": 0, "safety_retention": false,
             "pricing": {"prompt": "0", "completion": "0"}},
            {"model_id": "t/b:free", "status": -5, "safety_retention": false,
             "pricing": {"prompt": "0", "completion": "0"}},
            // d's only zero-retention endpoint is a paid one; its free endpoint is not listed.
            {"model_id": "t/d:free", "status": 0, "safety_retention": false,
             "pricing": {"prompt": "0.000001", "completion": "0.000002"}},
        ]})
    }

    fn by_id<'a>(models: &'a [CatalogModel], id: &str) -> &'a CatalogModel {
        models.iter().find(|model| model.id == id).unwrap()
    }

    #[test]
    fn free_models_are_annotated_without_changing_status() {
        let mut models = free_models();
        annotate_retention(&mut models, Some(&zdr_rows()));
        assert_eq!(by_id(&models, "t/a:free").retention_route, "listed");
        assert_eq!(by_id(&models, "t/b:free").retention_route, "degraded");
        assert_eq!(by_id(&models, "t/c:free").retention_route, "none");
        assert_eq!(by_id(&models, "t/d:free").retention_route, "none");
        assert!(models.iter().all(|model| model.status == "free"));
        let json = serde_json::to_value(by_id(&models, "t/a:free")).unwrap();
        assert_eq!(json["retention_route"], "listed");
    }

    #[test]
    fn unavailable_list_marks_models_unknown_not_an_error() {
        let mut models = free_models();
        annotate_retention(&mut models, None);
        assert!(models
            .iter()
            .all(|model| model.retention_route == "unknown"));
        assert!(models.iter().all(|model| model.status == "free"));
    }

    #[test]
    fn safety_retention_flag_is_carried_from_the_list() {
        let mut models = free_models();
        let rows = json!({"data": [
            {"model_id": "t/a:free", "status": 0, "safety_retention": true,
             "pricing": {"prompt": "0", "completion": "0"}},
            {"model_id": "t/c:free", "status": 0, "safety_retention": false,
             "pricing": {"prompt": "0", "completion": "0"}},
        ]});
        annotate_retention(&mut models, Some(&rows));
        assert_eq!(by_id(&models, "t/a:free").safety_retention, Some(true));
        assert_eq!(by_id(&models, "t/c:free").safety_retention, Some(false));
        assert_eq!(by_id(&models, "t/b:free").safety_retention, None);
    }
}

#[cfg(test)]
mod reply_fact_tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use app_config::get_brand_config_from_map;
    use app_db::Database;
    use axum::{
        http::HeaderValue,
        response::IntoResponse,
        routing::{get, post},
        Router,
    };

    use super::*;

    #[test]
    fn reply_facts_read_what_openrouter_reported_and_keep_gaps_null() {
        let full = json!({
            "id": "gen-9", "model": "actual/model:free", "provider": "Google",
            "usage": {"prompt_tokens": 4, "completion_tokens": 11},
            "choices": [{"message": {"content": "hello"}}]
        });
        let facts = reply_facts(&full).unwrap();
        assert_eq!(facts.text, "hello");
        assert_eq!(facts.reported_model.as_deref(), Some("actual/model:free"));
        assert_eq!(facts.reported_provider.as_deref(), Some("Google"));
        assert_eq!(facts.generation_id.as_deref(), Some("gen-9"));
        assert_eq!(
            (facts.prompt_tokens, facts.completion_tokens),
            (Some(4), Some(11))
        );

        let sparse = json!({"choices": [{"message": {"content": "hi"}}]});
        let facts = reply_facts(&sparse).unwrap();
        assert!(facts.reported_model.is_none() && facts.generation_id.is_none());
        assert!(facts.prompt_tokens.is_none());

        let long = json!({"model": "x".repeat(201), "choices": [{"message": {"content": "hi"}}]});
        assert!(reply_facts(&long).unwrap().reported_model.is_none());
        assert!(reply_facts(&json!({"choices": []})).is_none());
    }

    #[test]
    fn regression_allow_fallbacks_enabled_under_strict_zero_price_and_embeds_excluded() {
        let std_req = chat_payload("z-ai/glm-5.3:free", "Hello", false, false);
        assert_eq!(std_req["provider"]["allow_fallbacks"], json!(true));
        assert_eq!(std_req["provider"]["max_price"]["prompt"], "0");
        assert_eq!(std_req["provider"]["max_price"]["completion"], "0");
        assert_eq!(std_req["reasoning"]["effort"], json!("low"));

        let strict_req = chat_payload("z-ai/glm-5.3:free", "Hello", true, false);
        assert_eq!(strict_req["provider"]["allow_fallbacks"], json!(true));
        assert_eq!(strict_req["provider"]["zdr"], json!(true));

        let rows = json!({"data": [
            {"id": "nvidia/nemotron-3.5-embed-8b:free", "pricing": {"prompt": "0", "completion": "0"}},
            {"id": "nvidia/nemotron-3.5-lightning:free", "pricing": {"prompt": "0", "completion": "0"}}
        ]});
        let parsed = catalog(&rows).unwrap();
        assert!(
            !parsed.iter().any(|m| m.id.contains("embed")),
            "embedding models must not enter the chat catalog"
        );
        assert!(parsed
            .iter()
            .any(|m| m.id == "nvidia/nemotron-3.5-lightning:free" && m.status == "free"));
    }

    fn test_state() -> Arc<AppState> {
        Arc::new(AppState::with_mock_upstream(
            get_brand_config_from_map(&HashMap::new()),
            Database::open_in_memory().unwrap(),
            Router::new(),
        ))
    }

    fn auth_headers(key: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert(
            header::AUTHORIZATION,
            HeaderValue::from_str(&format!("Bearer {key}")).unwrap(),
        );
        h
    }

    #[tokio::test]
    async fn e2e_per_model_429_http_200_error_and_reasoning_starvation_fall_back_and_sign_actual_model_privacy() {
        let chat_calls = Arc::new(AtomicUsize::new(0));
        let seen_models = Arc::new(Mutex::new(Vec::<String>::new()));

        let calls_clone = chat_calls.clone();
        let seen_clone = seen_models.clone();
        let mock = Router::new()
            .route(
                "/models/user",
                get(|| async {
                    Json(json!({
                        "data": [
                            {"id": "a/primary:free", "name": "A Primary", "pricing": {"prompt": "0", "completion": "0"}},
                            {"id": "b/inbody-err:free", "name": "B InBody", "pricing": {"prompt": "0", "completion": "0"}},
                            {"id": "c/starved-thinker:free", "name": "C Starved", "pricing": {"prompt": "0", "completion": "0"}},
                            {"id": "d/healthy:free", "name": "D Healthy", "pricing": {"prompt": "0", "completion": "0"}}
                        ]
                    }))
                }),
            )
            .route(
                "/endpoints/zdr",
                get(|| async {
                    // Only `a/primary:free` has a zero-retention route; `d/healthy:free` does NOT!
                    // When falling back in Standard mode, the signed receipt MUST record
                    // `zero_retention_route_listed == false` (for `d/healthy:free`), never `true`!
                    Json(json!({
                        "data": [
                            {"model_id": "a/primary:free", "status": 0, "safety_retention": false,
                             "pricing": {"prompt": "0", "completion": "0"}}
                        ]
                    }))
                }),
            )
            .route(
                "/chat/completions",
                post(move |Json(body): Json<Value>| {
                    let calls = calls_clone.clone();
                    let seen = seen_clone.clone();
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        let model = body["model"].as_str().unwrap_or("").to_string();
                        seen.lock().unwrap().push(model.clone());
                        if model == "a/primary:free" {
                            (
                                StatusCode::TOO_MANY_REQUESTS,
                                [(header::RETRY_AFTER, "1")],
                                Json(json!({
                                    "error": {
                                        "code": 429,
                                        "message": "Provider returned error",
                                        "metadata": {
                                            "limit_source": "upstream_provider_shared_pool",
                                            "raw": "a/primary:free is temporarily rate-limited upstream."
                                        }
                                    }
                                })),
                            )
                                .into_response()
                        } else if model == "b/inbody-err:free" {
                            // Simulates OpenRouter's HTTP 200 OK in-body provider error!
                            (
                                StatusCode::OK,
                                Json(json!({
                                    "error": {
                                        "code": 502,
                                        "message": "Provider disconnected mid-generation"
                                    }
                                })),
                            )
                                .into_response()
                        } else if model == "c/starved-thinker:free" {
                            // Simulates a reasoning model spending its entire budget inside `reasoning`
                            // and returning `content: null`.
                            (
                                StatusCode::OK,
                                Json(json!({
                                    "id": "gen-starved",
                                    "model": "c/starved-thinker:free",
                                    "choices": [{"message": {"content": null, "reasoning": "long chain of thought..."}, "finish_reason": "length"}]
                                })),
                            )
                                .into_response()
                        } else {
                            (
                                StatusCode::OK,
                                Json(json!({
                                    "id": "gen-ok-d",
                                    "model": "d/healthy:free",
                                    "provider": "Chutes",
                                    "usage": {"prompt_tokens": 12, "completion_tokens": 9},
                                    "choices": [{"message": {"content": "Fallback succeeded!"}}]
                                })),
                            )
                                .into_response()
                        }
                    }
                }),
            );

        let (_, Json(result)) = chat_with_transport(
            OpenRouterTransport::Mock(&mock, "mock_e2e_fallback_1"),
            test_state(),
            None,
            auth_headers("sk-or-v1-test-fallback-key-123456"),
            Prompt {
                model: "a/primary:free".into(),
                prompt: "Hello SunRoute".into(),
                zdr_requested: false,
                wallet: None,
                wallet_tools: false,
            },
        )
        .await
        .expect("fallback to d/healthy:free must succeed");

        assert_eq!(result["text"], "Fallback succeeded!");
        assert_eq!(result["rate_limit_fallback_from"], "a/primary:free");
        assert_eq!(
            result["receipt"]["rate_limit_fallback_from"],
            "a/primary:free"
        );
        assert_eq!(result["receipt"]["reported_model"], "d/healthy:free");
        // Critical receipt integrity check: `d/healthy:free` has NO ZDR route listed!
        assert_eq!(
            result["signed_receipt"]["receipt"]["payload"]["privacy"]["facts"]
                ["zero_retention_route_listed"],
            json!(false),
            "signed receipt must reflect the fallback model's actual ZDR route status, not the failed primary model's"
        );
        // Primary tried twice (initial + 1 short retry), b/inbody-err once, c/starved-thinker once, d/healthy once = 5 total calls (never 24!).
        assert_eq!(chat_calls.load(Ordering::SeqCst), 5);
        assert_eq!(
            *seen_models.lock().unwrap(),
            vec![
                "a/primary:free",
                "a/primary:free",
                "b/inbody-err:free",
                "c/starved-thinker:free",
                "d/healthy:free"
            ]
        );
    }

    #[tokio::test]
    async fn e2e_account_wide_free_quota_and_401_fail_fast_without_hammering_fallback_models() {
        let chat_calls = Arc::new(AtomicUsize::new(0));
        let calls_clone = chat_calls.clone();
        let mock_quota = Router::new()
            .route(
                "/models/user",
                get(|| async {
                    Json(json!({
                        "data": [
                            {"id": "a/primary:free", "pricing": {"prompt": "0", "completion": "0"}},
                            {"id": "b/backup:free", "pricing": {"prompt": "0", "completion": "0"}},
                            {"id": "c/backup2:free", "pricing": {"prompt": "0", "completion": "0"}}
                        ]
                    }))
                }),
            )
            .route("/endpoints/zdr", get(|| async { Json(json!({"data": []})) }))
            .route(
                "/chat/completions",
                post(move || {
                    let calls = calls_clone.clone();
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        (
                            StatusCode::TOO_MANY_REQUESTS,
                            [
                                ("x-ratelimit-limit", "50"),
                                ("x-ratelimit-remaining", "0"),
                            ],
                            Json(json!({
                                "error": {
                                    "code": 429,
                                    "message": "Rate limit exceeded: free-models-per-day."
                                }
                            })),
                        )
                    }
                }),
            );

        let err = chat_with_transport(
            OpenRouterTransport::Mock(&mock_quota, "mock_e2e_quota_1"),
            test_state(),
            None,
            auth_headers("sk-or-v1-test-quota-key-999999"),
            Prompt {
                model: "a/primary:free".into(),
                prompt: "Ping".into(),
                zdr_requested: false,
                wallet: None,
                wallet_tools: false,
            },
        )
        .await
        .unwrap_err();

        assert!(
            err.to_string().contains("account-wide free-model limit"),
            "unexpected error: {err}"
        );
        assert_eq!(
            chat_calls.load(Ordering::SeqCst),
            1,
            "account-wide 50/day cap must stop in 1 call without hammering backup free models"
        );

        // Also verify 401 Unauthorized fails immediately in 1 call with zero fallbacks.
        let unauth_calls = Arc::new(AtomicUsize::new(0));
        let unauth_clone = unauth_calls.clone();
        let mock_401 = Router::new()
            .route(
                "/models/user",
                get(|| async {
                    Json(json!({
                        "data": [
                            {"id": "a/primary:free", "pricing": {"prompt": "0", "completion": "0"}},
                            {"id": "b/backup:free", "pricing": {"prompt": "0", "completion": "0"}}
                        ]
                    }))
                }),
            )
            .route("/endpoints/zdr", get(|| async { Json(json!({"data": []})) }))
            .route(
                "/chat/completions",
                post(move || {
                    let calls = unauth_clone.clone();
                    async move {
                        calls.fetch_add(1, Ordering::SeqCst);
                        (StatusCode::UNAUTHORIZED, Json(json!({"error": {"code": 401, "message": "User not found"}})))
                    }
                }),
            );

        let err_401 = chat_with_transport(
            OpenRouterTransport::Mock(&mock_401, "mock_e2e_401"),
            test_state(),
            None,
            auth_headers("sk-or-v1-revoked-after-catalog-key"),
            Prompt {
                model: "a/primary:free".into(),
                prompt: "Ping".into(),
                zdr_requested: false,
                wallet: None,
                wallet_tools: false,
            },
        )
        .await
        .unwrap_err();

        assert!(matches!(err_401, GatewayError::Unauthorized(_)));
        assert_eq!(unauth_calls.load(Ordering::SeqCst), 1);
    }
}
