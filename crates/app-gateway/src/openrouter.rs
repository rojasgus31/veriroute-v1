//! A personal, key-backed OpenRouter connection, separate from the free marketplace.

use std::collections::HashMap;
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
use std::net::SocketAddr;

use crate::{proxy::extract_bearer_token, AppState, GatewayError};

const BASE: &str = "https://openrouter.ai/api/v1";
const RESPONSE_LIMIT: usize = 8 * 1024 * 1024;

static CLIENT: LazyLock<Result<reqwest::Client, reqwest::Error>> = LazyLock::new(|| {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(45))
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
        }
    }
}

fn zero_price(value: &str) -> bool {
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
            if ["input_modalities", "output_modalities"]
                .iter()
                .any(|field| {
                    architecture[field]
                        .as_array()
                        .is_some_and(|modalities| !modalities.iter().any(|m| m == "text"))
                })
            {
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

fn chat_payload(model: &str, prompt: &str, zdr_requested: bool, wallet_tools: bool) -> Value {
    let mut messages: Vec<Value> = vec![];
    if wallet_tools {
        messages.push(json!({"role": "system", "content": WALLET_TOOLS_SYSTEM}));
    }
    messages.push(json!({"role": "user", "content": prompt}));
    let mut body = json!({
        "model": model,
        "messages": messages,
        "max_tokens": 2048,
        "stream": false,
        "provider": {
            "allow_fallbacks": false,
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
    Chat(&'a Value),
}

/// Runs `attempt`, and runs it once more after `delay` if OpenRouter rate-limited it.
/// The retry sends the same request, so privacy and price limits are never loosened.
async fn retry_once_on_rate_limit<T, F, Fut>(
    delay: Duration,
    mut attempt: F,
) -> Result<T, GatewayError>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T, GatewayError>>,
{
    match attempt().await {
        Err(GatewayError::UpstreamRateLimited(_)) => {
            tokio::time::sleep(delay).await;
            attempt().await
        }
        other => other,
    }
}

/// Next free models to try when the requested one stays rate-limited, in catalog order.
/// Same eligibility as the chat gate (free status; in Strict mode the catalog only marks
/// listed zero-retention routes as free). Capped at three so a saturated pool fails in
/// bounded time instead of trying the whole catalog.
fn fallback_models(models: &[CatalogModel], requested: &str) -> Vec<String> {
    models
        .iter()
        .filter(|m| m.id != requested && m.status == "free")
        .map(|m| m.id.clone())
        .take(3)
        .collect()
}

/// How long to wait before retrying a 429: the Retry-After header when it is a plain
/// number of seconds (clamped to 1..=20), otherwise a short backoff by attempt.
fn retry_delay(retry_after: Option<&str>, attempt: usize) -> Duration {
    if let Some(secs) = retry_after.and_then(|v| v.trim().parse::<u64>().ok()) {
        return Duration::from_secs(secs.clamp(1, 20));
    }
    Duration::from_secs([3, 8, 15].get(attempt).copied().unwrap_or(15))
}

/// OpenRouter's own explanation from an error body, as one short plain-text line.
fn upstream_detail(body: &[u8]) -> Option<String> {
    let error = serde_json::from_slice::<Value>(body).ok()?;
    let error = &error["error"];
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

fn upstream_status_error(
    status: StatusCode,
    request: &OpenRouterRequest<'_>,
    detail: Option<String>,
) -> GatewayError {
    match status {
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => GatewayError::Unauthorized(
            "OpenRouter rejected this API key or account permissions".into(),
        ),
        StatusCode::TOO_MANY_REQUESTS => GatewayError::UpstreamRateLimited(match request {
            OpenRouterRequest::Chat(body) => format!(
                "OpenRouter rate-limited this free model: {}. Free models run on a shared free pool, so this is OpenRouter’s limit, not SunRoute’s.{} Try another free model or retry in a minute.",
                detail.as_deref().unwrap_or("no reason given"),
                if body["provider"]["zdr"] == true {
                    " With retention routing on, OpenRouter may use only a model’s zero-retention endpoint, often a single shared one, so it hits limits sooner. Turning retention routing off widens the pool."
                } else {
                    ""
                }
            ),
            _ => "OpenRouter rate-limited the model list request for your key. Wait a minute, then refresh the models.".into(),
        }),
        StatusCode::NOT_FOUND => GatewayError::UpstreamFailure(match request {
            OpenRouterRequest::Chat(body) if body["provider"]["zdr"] == true =>
                "OpenRouter found no free route for this model with your retention settings. SunRoute kept your retention requirement. Choose another eligible model or review your OpenRouter privacy settings.",
            OpenRouterRequest::Chat(_) =>
                "OpenRouter found no eligible free route for this model and account. Free models need “Enable free endpoints that may publish prompts” turned on in your OpenRouter privacy settings. Otherwise choose another free model or refresh the list.",
            _ => "OpenRouter’s model catalog is unavailable. Try refreshing the models.",
        }.into()),
        _ => GatewayError::UpstreamFailure(format!("OpenRouter returned HTTP {}", status.as_u16())),
    }
}

async fn openrouter_json(
    key: &str,
    operation: OpenRouterRequest<'_>,
) -> Result<Value, GatewayError> {
    let invalid =
        || GatewayError::UpstreamFailure("OpenRouter returned an incomplete response".into());
    let unavailable = || GatewayError::UpstreamFailure("Could not reach OpenRouter".into());
    let client = CLIENT.as_ref().map_err(|_| unavailable())?;
    // Free-pool 429s are often per-minute upstream limits that clear in seconds; ride them
    // out here (honoring Retry-After) instead of failing the user's first attempt.
    // Chat gets two in-request retries; the chat handler then falls back to other models
    // instead of burning a minute on one saturated free model.
    let max_retries = match operation {
        OpenRouterRequest::Chat(_) => 2,
        _ => 1,
    };
    let mut attempt = 0usize;
    loop {
        let request = match &operation {
            OpenRouterRequest::Chat(body) => client
                .post(format!("{BASE}/chat/completions"))
                .json(body)
                .bearer_auth(key),
            OpenRouterRequest::AccountCatalog => client
                .get(format!("{BASE}/models/user"))
                .query(&[
                    ("input_modalities", "text"),
                    ("output_modalities", "text"),
                    ("endpoints", "/api/v1/chat/completions"),
                ])
                .bearer_auth(key),
            OpenRouterRequest::RetentionCatalog => client.get(format!("{BASE}/endpoints/zdr")),
        };
        let response = request.send().await.map_err(|_| unavailable())?;
        if response.status().is_success() {
            let mut chunks = response.bytes_stream();
            let mut bytes = BytesMut::new();
            while let Some(chunk) = chunks.next().await {
                let chunk = chunk.map_err(|_| invalid())?;
                if bytes.len() + chunk.len() > RESPONSE_LIMIT {
                    return Err(invalid());
                }
                bytes.extend_from_slice(&chunk);
            }
            return serde_json::from_slice(&bytes).map_err(|_| invalid());
        }
        let status = response.status();
        let retry_after = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned);
        // Only the start of an error body is needed to explain the failure.
        let body = response.bytes().await.unwrap_or_default();
        if status != StatusCode::TOO_MANY_REQUESTS || attempt >= max_retries {
            let detail = upstream_detail(&body[..body.len().min(16 * 1024)]);
            return Err(upstream_status_error(status, &operation, detail));
        }
        let delay = retry_delay(retry_after.as_deref(), attempt);
        attempt += 1;
        tokio::time::sleep(delay).await;
    }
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
type RetentionListCache = Mutex<Option<(Instant, Value)>>;
static RETENTION_LIST: LazyLock<RetentionListCache> = LazyLock::new(|| Mutex::new(None));

/// OpenRouter's public zero-retention endpoint list, shared by every connection and cached for
/// ten minutes because it is large and doesn't depend on the caller's key.
async fn retention_list() -> Result<Value, GatewayError> {
    if let Some((fetched, list)) = RETENTION_LIST.lock().expect("retention list lock").as_ref() {
        if fetched.elapsed() < RETENTION_LIST_TTL {
            return Ok(list.clone());
        }
    }
    let list = openrouter_json("", OpenRouterRequest::RetentionCatalog).await?;
    *RETENTION_LIST.lock().expect("retention list lock") = Some((Instant::now(), list.clone()));
    Ok(list)
}

const CATALOG_TTL: Duration = Duration::from_secs(60);

type CatalogCache = Mutex<HashMap<(String, bool), (Instant, Vec<CatalogModel>)>>;
static CATALOGS: LazyLock<CatalogCache> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// Chat checks eligibility against a catalog fetched in the last minute, so sending a prompt
/// doesn't spend the key's request quota on re-listing models. Explicit refreshes always fetch.
async fn account_catalog(
    key: &str,
    zdr_requested: bool,
    refresh: bool,
) -> Result<Vec<CatalogModel>, GatewayError> {
    let cache_key = (crate::hash_api_key(key), zdr_requested);
    if !refresh {
        let cache = CATALOGS.lock().expect("catalog cache lock poisoned");
        if let Some((fetched, models)) = cache.get(&cache_key) {
            if fetched.elapsed() < CATALOG_TTL {
                return Ok(models.clone());
            }
        }
    }
    let models = match fetch_catalog(key, zdr_requested).await {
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

async fn fetch_catalog(key: &str, zdr_requested: bool) -> Result<Vec<CatalogModel>, GatewayError> {
    let mut models = catalog(&openrouter_json(key, OpenRouterRequest::AccountCatalog).await?)
        .ok_or_else(|| {
            GatewayError::UpstreamFailure("OpenRouter did not return a model catalog".into())
        })?;
    // Strict mode fails closed without the list; Standard only loses the badges.
    let list = if zdr_requested {
        Some(retention_list().await?)
    } else {
        retention_list().await.ok()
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
    let models = account_catalog(&key, options.zdr, true).await?;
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
    let models = account_catalog(&key, input.zdr_requested, false).await?;
    if !models
        .iter()
        .any(|model| model.id == input.model && model.status == "free")
    {
        return Err(GatewayError::InvalidRequest(
            if input.zdr_requested {
                "This model has no advertised free retention-restricted route for your key. Choose an eligible model and keep your privacy setting."
            } else {
                "This model is not an available free chat model for your key"
            }.into(),
        ));
    }
    let started = Instant::now();
    // Try the requested model first; if its free pool stays rate-limited, fall back to the
    // next eligible free models. The receipt still names the requested model, and the
    // response records which model was rate-limited via `rate_limit_fallback_from`.
    let mut tried_model = input.model.clone();
    let mut response = {
        let payload = chat_payload(
            &input.model,
            prompt,
            input.zdr_requested,
            input.wallet_tools,
        );
        match retry_once_on_rate_limit(Duration::from_secs(3), || {
            openrouter_json(&key, OpenRouterRequest::Chat(&payload))
        })
        .await
        {
            Ok(r) => r,
            Err(mut last_err) => {
                let mut found = None;
                for candidate in fallback_models(&models, &input.model) {
                    let fallback_payload = chat_payload(
                        &candidate,
                        prompt,
                        input.zdr_requested,
                        input.wallet_tools,
                    );
                    match retry_once_on_rate_limit(Duration::from_secs(3), || {
                        openrouter_json(&key, OpenRouterRequest::Chat(&fallback_payload))
                    })
                    .await
                    {
                        Ok(r) => {
                            found = Some(r);
                            tried_model = candidate;
                            break;
                        }
                        Err(e) => last_err = e,
                    }
                }
                match found {
                    Some(r) => r,
                    None => return Err(last_err),
                }
            }
        }
    };
    let latency_ms = started.elapsed().as_millis();
    let mut result = chat_result(&response, &input.model, input.zdr_requested, latency_ms)?;
    if tried_model != input.model {
        result["rate_limit_fallback_from"] = json!(input.model);
    }
    // `chat_result` already proved the reply has text, so the facts are present.
    if let Some(facts) = reply_facts(&response) {
        let privacy = crate::receipts::openrouter_privacy(
            input.zdr_requested,
            models.iter().find(|model| model.id == input.model),
        );
        let issued = crate::receipts::issue_receipt(
            &state,
            crate::receipts::ReceiptInput {
                source: app_solana::ReceiptSource::OpenrouterPersonal,
                requested_model: &input.model,
                reported_model: facts.reported_model,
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
            &OpenRouterRequest::Chat(&payload),
            Some("busy".into()),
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
    fn retry_delay_honors_retry_after_and_clamps() {
        assert_eq!(retry_delay(Some("7"), 0), Duration::from_secs(7));
        assert_eq!(retry_delay(Some(" 2 "), 0), Duration::from_secs(2));
        assert_eq!(retry_delay(Some("999"), 0), Duration::from_secs(20));
        assert_eq!(retry_delay(Some("0"), 0), Duration::from_secs(1));
        assert_eq!(retry_delay(None, 0), Duration::from_secs(3));
        assert_eq!(retry_delay(None, 1), Duration::from_secs(8));
        assert_eq!(retry_delay(None, 2), Duration::from_secs(15));
        assert_eq!(retry_delay(Some("soon"), 1), Duration::from_secs(8));
        assert_eq!(retry_delay(Some("Wed, 21 Oct 2015 07:28:00 GMT"), 2), Duration::from_secs(15));
    }

    #[tokio::test]
    async fn rate_limits_are_retried_once_and_other_errors_are_not() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let calls = AtomicUsize::new(0);
        let result = retry_once_on_rate_limit(Duration::ZERO, || async {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Err(GatewayError::UpstreamRateLimited("busy".into()))
            } else {
                Ok(1)
            }
        })
        .await;
        assert_eq!(result.unwrap(), 1);
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        let calls = AtomicUsize::new(0);
        let result: Result<u8, _> = retry_once_on_rate_limit(Duration::ZERO, || async {
            calls.fetch_add(1, Ordering::SeqCst);
            Err(GatewayError::Unauthorized("no".into()))
        })
        .await;
        assert!(result.is_err());
        assert_eq!(calls.load(Ordering::SeqCst), 1);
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
            &OpenRouterRequest::Chat(&payload),
            Some(detail),
        )
        .to_string();
        assert!(chat.contains("temporarily rate-limited upstream"));
        assert!(chat.contains("shared free pool"));
        let list = upstream_status_error(
            StatusCode::TOO_MANY_REQUESTS,
            &OpenRouterRequest::AccountCatalog,
            None,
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
            &OpenRouterRequest::Chat(&payload),
            None,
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
}
