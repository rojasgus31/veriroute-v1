//! "Paste a key, tick the models": `discover` lists what a key can use, `connect` saves it.
//!
//! The browser never sends a URL: the base URL comes from the fixed preset list. The key is
//! sent to the provider as a Bearer token and kept only after the provider accepted it. It is
//! never logged, echoed, or put in an error, and the provider's raw reply is never forwarded.

use std::collections::HashSet;
use std::sync::Arc;

use app_providers::{
    add_models_to_provider, preset, prune_missing_models, register_external_provider,
    ModelListingInput, ProviderPreset, RegisterProviderInput,
};
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::{
    proxy::{now_unix_ts, AppState},
    GatewayError, UpstreamPayload,
};

const MAX_LISTED_MODELS: usize = 500;
const MAX_CONNECT_MODELS: usize = 50;
const MAX_MODEL_ID_CHARS: usize = 200;
const MAX_KEY_CHARS: usize = 512;
const REJECTED_MESSAGE: &str = "The provider rejected this API key";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscoveredModel {
    pub id: String,
    pub name: String,
    pub free: Option<bool>,
}

/// Parses an OpenAI-style `{data:[{id}]}` model list. Free models come first. Anything that
/// is not a model list gives an empty result.
pub(crate) fn parse_models(preset_key: &str, body: &Value) -> Vec<DiscoveredModel> {
    let Some(items) = body.get("data").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut seen = HashSet::new();
    let mut models: Vec<DiscoveredModel> = Vec::new();
    for item in items {
        let Some(raw_id) = item.get("id").and_then(Value::as_str) else {
            continue;
        };
        let id = if preset_key == "gemini" {
            raw_id.strip_prefix("models/").unwrap_or(raw_id)
        } else {
            raw_id
        }
        .trim();
        if id.is_empty() || id.chars().count() > MAX_MODEL_ID_CHARS || !seen.insert(id.to_string())
        {
            continue;
        }
        if preset_key == "openrouter"
            && crate::openrouter::is_non_chat_embedding_model(id, &item["architecture"])
        {
            continue;
        }
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or(id)
            .to_string();
        let free = if preset_key == "openrouter" {
            item.get("pricing").and_then(Value::as_object).map(|p| {
                let is_zero = |field: &str| {
                    p.get(field)
                        .and_then(Value::as_str)
                        .is_some_and(crate::openrouter::zero_price)
                };
                let no_extra_fees = p.iter().all(|(k, v)| match k.as_str() {
                    "discount" => v.as_f64().is_none_or(|d| d == 0.0),
                    "overrides" => v.as_array().is_none_or(Vec::is_empty),
                    _ => v
                        .as_str()
                        .and_then(|s| s.parse::<f64>().ok())
                        .is_some_and(|n| n == 0.0 && crate::openrouter::zero_price(v.as_str().unwrap_or(""))),
                });
                let documented_free = id.ends_with(":free") || id == "openrouter/free";
                documented_free && is_zero("prompt") && is_zero("completion") && no_extra_fees
            })
        } else {
            None
        };
        models.push(DiscoveredModel {
            id: id.to_string(),
            name,
            free,
        });
    }
    // Stable: free models first, the provider's order otherwise.
    models.sort_by_key(|m| m.free != Some(true));
    models
}

pub(crate) enum ConnectError {
    Rejected,
    Gateway(GatewayError),
}

impl From<GatewayError> for ConnectError {
    fn from(err: GatewayError) -> Self {
        Self::Gateway(err)
    }
}

impl From<app_providers::ProviderError> for ConnectError {
    fn from(err: app_providers::ProviderError) -> Self {
        Self::Gateway(err.into())
    }
}

impl From<rusqlite::Error> for ConnectError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Gateway(err.into())
    }
}

impl IntoResponse for ConnectError {
    fn into_response(self) -> Response {
        match self {
            Self::Rejected => (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": {"message": REJECTED_MESSAGE, "type": "key_rejected"}})),
            )
                .into_response(),
            Self::Gateway(err) => err.into_response(),
        }
    }
}

fn invalid(message: &str) -> ConnectError {
    GatewayError::InvalidRequest(message.to_string()).into()
}

fn lookup_preset(provider: &str) -> Result<&'static ProviderPreset, ConnectError> {
    preset(provider).ok_or_else(|| invalid("Unknown provider."))
}

fn clean_key(raw: &str) -> Result<String, ConnectError> {
    let key = raw.trim();
    if key.is_empty() {
        return Err(invalid("Paste an API key."));
    }
    if key.chars().count() > MAX_KEY_CHARS || !key.chars().all(|c| c.is_ascii_graphic()) {
        return Err(invalid("That does not look like an API key."));
    }
    Ok(key.to_string())
}

/// Validates the key with the provider and returns every model it lists.
async fn fetch_models(
    state: &AppState,
    preset: &ProviderPreset,
    key: &str,
) -> Result<Vec<DiscoveredModel>, ConnectError> {
    let base = preset.endpoint_url.trim_end_matches('/');
    let transport = state.upstream_transport();
    let unavailable = |what: &str| -> ConnectError {
        GatewayError::UpstreamFailure(format!("{} {what}", preset.name)).into()
    };

    if preset.key == "openrouter" {
        // OpenRouter's model list is public, so the key is checked on its own endpoint.
        let url = format!("{base}/key");
        let response = transport
            .get_json(preset.provider_id, &url, Some(key.to_string()))
            .await
            .map_err(|_| unavailable("could not be reached"))?;
        check_status(preset, response.status)?;
    }

    let url = format!("{base}/models");
    let response = transport
        .get_json(preset.provider_id, &url, Some(key.to_string()))
        .await
        .map_err(|_| unavailable("could not be reached"))?;
    check_status(preset, response.status)?;
    let UpstreamPayload::Bytes(bytes) = response.payload else {
        return Err(unavailable("returned an unreadable model list"));
    };
    let parsed: Value = serde_json::from_slice(&bytes)
        .map_err(|_| unavailable("returned an unreadable model list"))?;
    let models = parse_models(preset.key, &parsed);
    if models.is_empty() {
        return Err(unavailable("returned no models for this key"));
    }
    Ok(models)
}

fn check_status(preset: &ProviderPreset, status: StatusCode) -> Result<(), ConnectError> {
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        return Err(ConnectError::Rejected);
    }
    if !status.is_success() {
        return Err(GatewayError::UpstreamFailure(format!(
            "{} returned HTTP {}",
            preset.name,
            status.as_u16()
        ))
        .into());
    }
    Ok(())
}

#[derive(Deserialize)]
pub(crate) struct DiscoverRequest {
    provider: String,
    api_key: String,
}

pub(crate) async fn discover(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<DiscoverRequest>,
) -> Result<Json<Value>, ConnectError> {
    state.require_operator(&headers)?;
    let preset = lookup_preset(req.provider.trim())?;
    let key = clean_key(&req.api_key)?;
    let models = fetch_models(&state, preset, &key).await?;
    let truncated = models.len() > MAX_LISTED_MODELS;
    let listed: Vec<Value> = models
        .iter()
        .take(MAX_LISTED_MODELS)
        .map(|m| json!({"id": m.id, "name": m.name, "free": m.free}))
        .collect();
    Ok(Json(json!({
        "provider": preset.key,
        "models": listed,
        "truncated": truncated,
    })))
}

#[derive(Deserialize)]
pub(crate) struct ConnectRequest {
    provider: String,
    api_key: String,
    models: Vec<String>,
    wallet: Option<String>,
}

fn plausible_wallet(address: &str) -> bool {
    (32..=44).contains(&address.len())
        && address.chars().all(
            |c| matches!(c, '1'..='9' | 'A'..='H' | 'J'..='N' | 'P'..='Z' | 'a'..='k' | 'm'..='z'),
        )
}

pub(crate) async fn connect(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(req): Json<ConnectRequest>,
) -> Result<Json<Value>, ConnectError> {
    state.require_operator(&headers)?;
    let preset = lookup_preset(req.provider.trim())?;
    let key = clean_key(&req.api_key)?;

    let mut requested: Vec<String> = Vec::new();
    for raw in &req.models {
        let id = raw.trim();
        if id.is_empty() || id.chars().count() > MAX_MODEL_ID_CHARS {
            return Err(invalid("A chosen model id is not valid."));
        }
        if !requested.iter().any(|existing| existing == id) {
            requested.push(id.to_string());
        }
    }
    if req.models.is_empty() || req.models.len() > MAX_CONNECT_MODELS || requested.is_empty() {
        return Err(invalid("Choose between 1 and 50 models."));
    }

    // The key is re-checked here, so a request cannot skip `discover`.
    let fetched = fetch_models(&state, preset, &key).await?;
    let listed: HashSet<&str> = fetched.iter().map(|m| m.id.as_str()).collect();
    if requested.iter().any(|id| !listed.contains(id.as_str())) {
        return Err(invalid("A chosen model is not offered by this provider."));
    }

    let inputs: Vec<ModelListingInput> = requested
        .iter()
        .map(|id| ModelListingInput {
            model_slug: id.clone(),
            upstream_model_id: id.clone(),
            price_micros_per_million: 0,
            // SunRoute has not verified the provider's retention.
            supports_zero_retention: false,
        })
        .collect();

    let (added, removed) = {
        let db = state.db_mutex().lock().await;
        let exists: bool = db.connection().query_row(
            "SELECT EXISTS(SELECT 1 FROM providers WHERE id = ?1)",
            params![preset.provider_id],
            |r| r.get(0),
        )?;
        let added = if exists {
            let present: HashSet<String> = {
                let mut stmt = db.connection().prepare(
                    "SELECT upstream_model_id FROM provider_models WHERE provider_id = ?1",
                )?;
                let rows = stmt.query_map(params![preset.provider_id], |r| r.get(0))?;
                rows.collect::<Result<_, _>>()?
            };
            let fresh: Vec<ModelListingInput> = inputs
                .into_iter()
                .filter(|m| !present.contains(&m.upstream_model_id))
                .collect();
            add_models_to_provider(&db, preset.provider_id, &fresh)?
        } else {
            // Absent row: a non-seeded preset (OpenAI), or a seeded one in live mode where the
            // demo catalog was never inserted. Register it from the preset.
            let payout_wallet = req
                .wallet
                .as_deref()
                .map(str::trim)
                .filter(|w| plausible_wallet(w))
                .map(ToOwned::to_owned)
                .unwrap_or_else(|| state.authority_signer().pubkey_base58().to_string());
            let count = inputs.len();
            register_external_provider(
                &db,
                RegisterProviderInput {
                    id: preset.provider_id.to_string(),
                    name: preset.name.to_string(),
                    endpoint_url: preset.endpoint_url.to_string(),
                    payout_wallet,
                    model_creator_wallet: None,
                    models: inputs,
                    created_at: now_unix_ts(),
                },
            )?;
            count
        };
        let removed = if preset.seeded {
            let upstream_ids: Vec<String> = fetched.iter().map(|m| m.id.clone()).collect();
            prune_missing_models(&db, preset.provider_id, &upstream_ids)?
        } else {
            0
        };
        (added, removed)
    };

    // Only now that the provider accepted the key and the rows are written.
    state.set_provider_key(preset.provider_id, &key);
    state.invalidate_cache("v1_models");
    state.invalidate_cache("v1_leaderboard");

    Ok(Json(json!({
        "provider_id": preset.provider_id,
        "added": added,
        "skipped": requested.len() - added,
        "removed": removed,
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openrouter_marks_free_from_pricing_and_lists_free_first() {
        let body = json!({"data": [
            {"id": "a/paid", "name": "Paid", "pricing": {"prompt": "0.1", "completion": "0"}},
            {"id": "b/free:free", "name": "Free", "pricing": {"prompt": "0", "completion": "0"}},
            {"id": "c/nopricing"},
        ]});
        let models = parse_models("openrouter", &body);
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, ["b/free:free", "a/paid", "c/nopricing"]);
        assert_eq!(models[0].free, Some(true));
        assert_eq!(models[0].name, "Free");
        assert_eq!(models[1].free, Some(false));
        assert_eq!(models[2].free, None);
        assert_eq!(models[2].name, "c/nopricing");
    }

    #[test]
    fn groq_and_openai_have_no_pricing_signal() {
        let body = json!({"data": [{"id": "llama-3"}, {"id": "gpt-x", "pricing": {"prompt": "0", "completion": "0"}}]});
        for key in ["groq", "openai"] {
            let models = parse_models(key, &body);
            assert_eq!(models.len(), 2);
            assert!(models.iter().all(|m| m.free.is_none()));
        }
    }

    #[test]
    fn gemini_models_prefix_is_stripped() {
        let body = json!({"data": [{"id": "models/gemini-2.5-flash"}, {"id": "gemini-pro"}]});
        let ids: Vec<String> = parse_models("gemini", &body)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["gemini-2.5-flash", "gemini-pro"]);
    }

    #[test]
    fn garbage_gives_an_empty_list() {
        for body in [
            json!("<html>"),
            json!({"data": "nope"}),
            json!({"data": [{"name": "no id"}, {"id": ""}, {"id": 5}]}),
            json!(null),
        ] {
            assert!(parse_models("openai", &body).is_empty());
        }
    }

    #[test]
    fn oversized_ids_and_duplicates_are_dropped() {
        let long = "x".repeat(MAX_MODEL_ID_CHARS + 1);
        let body =
            json!({"data": [{"id": long}, {"id": "dup"}, {"id": "dup"}, {"id": "ünï/cødé:1"}]});
        let ids: Vec<String> = parse_models("openai", &body)
            .into_iter()
            .map(|m| m.id)
            .collect();
        assert_eq!(ids, ["dup", "ünï/cødé:1"]);
    }

    #[test]
    fn openrouter_excludes_embeddings_and_does_not_mark_paid_routers_or_fee_models_free() {
        let body = json!({"data": [
            {"id": "nvidia/nemotron-3.5-embed-8b:free", "name": "Embed 8B", "pricing": {"prompt": "0", "completion": "0"}},
            {"id": "openrouter/auto", "name": "Auto Router", "pricing": {"prompt": "0", "completion": "0"}},
            {"id": "maker/request-fee:free", "name": "Req Fee", "pricing": {"prompt": "0", "completion": "0", "request": "0.01"}},
            {"id": "openrouter/free", "name": "Free Router", "pricing": {"prompt": "0.0", "completion": "0.00"}},
            {"id": "z-ai/glm-5.3:free", "name": "GLM 5.3 Free", "pricing": {"prompt": "0", "completion": "0"}}
        ]});
        let models = parse_models("openrouter", &body);
        assert!(
            !models.iter().any(|m| m.id.contains("embed")),
            "embedding models must not appear in chat connect list"
        );
        let free_of = |id: &str| models.iter().find(|m| m.id == id).unwrap().free;
        assert_eq!(free_of("openrouter/free"), Some(true));
        assert_eq!(free_of("z-ai/glm-5.3:free"), Some(true));
        assert_eq!(free_of("openrouter/auto"), Some(false));
        assert_eq!(free_of("maker/request-fee:free"), Some(false));
    }
}
