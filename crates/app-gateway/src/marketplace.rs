//! Ownership and model management for keyless marketplace providers.

use std::sync::Arc;
use std::time::Instant;

use app_db::{Database, ProviderRow};
use app_providers::{
    registry::select_declared_free_listing,
    ssrf_guard::{validate_provider_endpoint, EndpointPolicy},
    RouteCandidate, INITIAL_EXTERNAL_TRUST_SCORE,
};
use axum::{
    body::Body,
    extract::{Path, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::Response,
    Json,
};
use bytes::{Bytes, BytesMut};
use futures_util::{stream, StreamExt};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{
    hash_api_key,
    proxy::{
        extract_bearer_token, marketplace_session_id, now_unix_ts, ByteChunkStream,
        MARKETPLACE_HOUR_SECS, MARKETPLACE_UPSTREAM_TIMEOUT,
    },
    verification::{execute_marketplace_audit, AuditRunOutcome, RunAuditRequest},
    AppState, GatewayError, UpstreamPayload,
};

const REQUEST_RETENTION_SECS: i64 = 30 * 24 * 60 * 60;

pub(crate) async fn complete(
    state: Arc<AppState>,
    key_hash: &str,
    listing_id: &str,
    require_zero_retention: bool,
    mut payload: Value,
    streaming: bool,
    wallet: Option<String>,
) -> Result<Response, GatewayError> {
    // A bad wallet is rejected before a request is counted or a provider is called.
    let wallet = crate::receipts::validate_wallet(wallet.as_deref())?;
    // Only committed to (salted hash) in the receipt; never stored.
    let prompt_text = payload["messages"]
        .as_array()
        .map(|messages| {
            messages
                .iter()
                .filter_map(|message| message["content"].as_str())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default();
    let (route, record, permit) = {
        let db = state.db_mutex().lock().await;
        let now = now_unix_ts();
        let buyer = marketplace_session_id(&db, key_hash, now)?.ok_or_else(|| {
            GatewayError::Unauthorized("Start a free marketplace session first".into())
        })?;
        let permit = state
            .marketplace_slots
            .clone()
            .try_acquire_owned()
            .map_err(|_| {
                GatewayError::RateLimited("Free inference is at capacity; try again shortly")
            })?;
        let hour = now / MARKETPLACE_HOUR_SECS;
        let count = db.connection().execute(
            "UPDATE marketplace_sessions SET
                requests = CASE WHEN request_hour = ?2 THEN requests + 1 ELSE 1 END,
                request_hour = ?2
             WHERE api_key_id = ?1 AND (request_hour <> ?2 OR requests < 30)",
            params![buyer, hour],
        )?;
        if count == 0 {
            return Err(GatewayError::RateLimited("Free request limit reached"));
        }
        let route = select_declared_free_listing(&db, listing_id, require_zero_retention)?;
        if state.resolve_operator_key(&route.provider_id).is_some() {
            return Err(GatewayError::InvalidRequest(
                "Free listings cannot use gateway credentials".into(),
            ));
        }
        let request_id = format!("market_req_{}", Uuid::new_v4().simple());
        let record =
            RequestRecord::start(state.clone(), &db, &request_id, &buyer, listing_id, &route)?;
        (route, record, permit)
    };
    payload["model"] = json!(route.upstream_model_id);
    let started = std::time::Instant::now();
    let deadline = tokio::time::Instant::now() + MARKETPLACE_UPSTREAM_TIMEOUT;
    let upstream = tokio::time::timeout_at(
        deadline,
        state.upstream_transport().send_marketplace_completion(
            &route.provider_id,
            &route.endpoint_url,
            &payload,
            streaming,
        ),
    )
    .await;
    let upstream = match upstream {
        Ok(Ok(response)) if response.status.is_success() => response,
        Ok(Ok(response)) if response.status == StatusCode::TOO_MANY_REQUESTS => {
            record.finish("upstream_rate_limited").await;
            return Err(GatewayError::RateLimited(
                "The upstream provider is rate-limiting this model",
            ));
        }
        Ok(_) => {
            record.finish("upstream_error").await;
            return Err(GatewayError::UpstreamFailure(
                "could not complete the free request".into(),
            ));
        }
        Err(_) => {
            record.finish("upstream_timeout").await;
            return Err(GatewayError::UpstreamFailure(
                "free upstream timed out".into(),
            ));
        }
    };
    let (body, content_type) = match upstream.payload {
        UpstreamPayload::Bytes(bytes) if !streaming && valid_text_completion(&bytes) => {
            record.finish("completed").await;
            let latency_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            let bytes = with_signed_receipt(
                &state,
                &route,
                bytes,
                latency_ms,
                wallet.as_deref(),
                require_zero_retention,
                prompt_text,
            )
            .await;
            (Body::from(bytes), "application/json")
        }
        UpstreamPayload::Stream(chunks) if streaming => {
            let response = MarketplaceStream {
                chunks,
                deadline,
                record,
                _permit: permit,
                pending_line: BytesMut::new(),
                saw_text: false,
            };
            (
                Body::from_stream(stream::unfold(Some(response), marketplace_stream_chunk)),
                "text/event-stream",
            )
        }
        _ => {
            record.finish("invalid_response").await;
            return Err(GatewayError::UpstreamFailure(
                "provider did not return a text completion".into(),
            ));
        }
    };
    let mut response = Response::new(body);
    response
        .headers_mut()
        .insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
        .headers_mut()
        .insert("x-charged-micros", HeaderValue::from_static("0"));
    if let Ok(value) = HeaderValue::from_str(&route.provider_id) {
        response.headers_mut().insert("x-provider-id", value);
    }
    Ok(response)
}

/// Adds a signed receipt to a validated non-streaming reply. A signing failure must not lose
/// the reply, so on any error the original bytes are returned unchanged.
async fn with_signed_receipt(
    state: &AppState,
    route: &RouteCandidate,
    bytes: Bytes,
    latency_ms: u64,
    wallet: Option<&str>,
    require_zero_retention: bool,
    prompt: String,
) -> Bytes {
    let Ok(mut reply) = serde_json::from_slice::<Value>(&bytes) else {
        return bytes;
    };
    let Some(facts) = crate::openrouter::reply_facts(&reply) else {
        return bytes;
    };
    let privacy = {
        let db = state.db_mutex().lock().await;
        match crate::receipts::marketplace_privacy(
            &db,
            &route.provider_id,
            &route.model_slug,
            require_zero_retention,
            now_unix_ts(),
        ) {
            Ok(privacy) => privacy,
            Err(_) => return bytes,
        }
    };
    let issued = crate::receipts::issue_receipt(
        state,
        crate::receipts::ReceiptInput {
            source: app_solana::ReceiptSource::MarketplaceDeclared,
            requested_model: &format!("{}:{}", route.provider_id, route.model_slug),
            reported_model: facts.reported_model,
            reported_provider: facts.reported_provider,
            generation_id: facts.generation_id,
            prompt_tokens: facts.prompt_tokens,
            completion_tokens: facts.completion_tokens,
            latency_ms,
            privacy,
            wallet,
            prompt: &prompt,
            reply: &facts.text,
        },
    );
    match issued {
        Ok(issued) => {
            reply["signed_receipt"] = json!(issued);
            serde_json::to_vec(&reply).map(Bytes::from).unwrap_or(bytes)
        }
        Err(error) => {
            eprintln!("could not issue a receipt: {error}");
            bytes
        }
    }
}

fn valid_text_completion(bytes: &[u8]) -> bool {
    serde_json::from_slice::<Value>(bytes)
        .ok()
        .is_some_and(|reply| {
            reply
                .pointer("/choices/0/message/content")
                .and_then(Value::as_str)
                .is_some_and(|text| !text.trim().is_empty())
        })
}

struct MarketplaceStream {
    chunks: ByteChunkStream,
    deadline: tokio::time::Instant,
    record: RequestRecord,
    _permit: tokio::sync::OwnedSemaphorePermit,
    pending_line: BytesMut,
    saw_text: bool,
}

async fn marketplace_stream_chunk(
    state: Option<MarketplaceStream>,
) -> Option<(Result<Bytes, std::io::Error>, Option<MarketplaceStream>)> {
    let mut state = state?;
    let outcome = match tokio::time::timeout_at(state.deadline, state.chunks.next()).await {
        Ok(Some(Ok(chunk))) => {
            state.pending_line.extend_from_slice(&chunk);
            while let Some(end) = state.pending_line.iter().position(|&byte| byte == b'\n') {
                let line = state.pending_line.split_to(end + 1);
                let Some(data) = line.strip_prefix(b"data:") else {
                    continue;
                };
                let data = data.trim_ascii();
                if data == b"[DONE]" && state.saw_text {
                    state.record.finish("completed").await;
                    return Some((Ok(chunk), None));
                }
                if let Ok(event) = serde_json::from_slice::<Value>(data) {
                    state.saw_text |= event
                        .pointer("/choices/0/delta/content")
                        .and_then(Value::as_str)
                        .is_some_and(|text| !text.trim().is_empty());
                }
            }
            return Some((Ok(chunk), Some(state)));
        }
        Ok(Some(Err(_))) => "upstream_error",
        Ok(None) => "invalid_response",
        Err(_) => "upstream_timeout",
    };
    state.record.finish(outcome).await;
    Some((Err(std::io::Error::other(outcome)), None))
}

struct RequestRecord {
    state: Arc<AppState>,
    id: Option<String>,
    started: Instant,
}

impl RequestRecord {
    fn start(
        state: Arc<AppState>,
        db: &Database,
        id: &str,
        buyer: &str,
        listing: &str,
        route: &RouteCandidate,
    ) -> Result<Self, GatewayError> {
        let now = now_unix_ts();
        db.connection().execute(
            "DELETE FROM marketplace_requests WHERE requested_at <= ?1",
            params![now - REQUEST_RETENTION_SECS],
        )?;
        db.connection().execute(
            "INSERT INTO marketplace_requests
             (id, api_key_id, listing_id, provider_id, upstream_model_id, requested_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                id,
                buyer,
                listing,
                route.provider_id,
                route.upstream_model_id,
                now
            ],
        )?;
        Ok(Self {
            state,
            id: Some(id.to_owned()),
            started: Instant::now(),
        })
    }

    async fn finish(mut self, outcome: &'static str) {
        let db = self.state.db_mutex().lock().await;
        if let Some(id) = self.id.take() {
            Self::update(&db, &id, outcome, self.started);
        }
    }

    fn update(db: &Database, id: &str, outcome: &str, started: Instant) {
        let latency = i64::try_from(started.elapsed().as_millis()).unwrap_or(i64::MAX);
        if let Err(error) = db.connection().execute(
            "UPDATE marketplace_requests SET outcome = ?2, latency_ms = ?3 WHERE id = ?1",
            params![id, outcome, latency],
        ) {
            eprintln!("could not update marketplace request record: {error}");
        }
    }
}

impl Drop for RequestRecord {
    fn drop(&mut self) {
        if let (Some(id), Ok(runtime)) = (self.id.take(), tokio::runtime::Handle::try_current()) {
            let state = self.state.clone();
            let started = self.started;
            runtime.spawn(async move {
                let db = state.db_mutex().lock().await;
                Self::update(&db, &id, "disconnected", started);
            });
        }
    }
}

fn require_buyer(db: &Database, headers: &HeaderMap) -> Result<String, GatewayError> {
    let hash = hash_api_key(&extract_bearer_token(headers)?);
    marketplace_session_id(db, &hash, now_unix_ts())?
        .ok_or_else(|| GatewayError::Unauthorized("Start a free marketplace session first".into()))
}

pub(crate) async fn request_history(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db_mutex().lock().await;
    let buyer = require_buyer(&db, &headers)?;
    let mut stmt = db.connection().prepare(
        "SELECT id, listing_id, provider_id, upstream_model_id, requested_at, outcome, latency_ms, charged_micros
         FROM marketplace_requests WHERE api_key_id = ?1 AND requested_at > ?2
         ORDER BY requested_at DESC, rowid DESC LIMIT 100",
    )?;
    let records = stmt
        .query_map(
            params![buyer, now_unix_ts() - REQUEST_RETENTION_SECS],
            |row| {
                Ok(json!({
                    "id": row.get::<_, String>(0)?,
                    "listing_id": row.get::<_, String>(1)?,
                    "provider_id": row.get::<_, String>(2)?,
                    "upstream_model_id": row.get::<_, String>(3)?,
                    "requested_at": row.get::<_, i64>(4)?,
                    "outcome": row.get::<_, String>(5)?,
                    "latency_ms": row.get::<_, Option<i64>>(6)?,
                    "charged_micros": row.get::<_, i64>(7)?,
                }))
            },
        )?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(json!({"data": records})))
}

pub(crate) async fn delete_request(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, GatewayError> {
    let db = state.db_mutex().lock().await;
    let buyer = require_buyer(&db, &headers)?;
    db.connection().execute(
        "DELETE FROM marketplace_requests WHERE id = ?1 AND api_key_id = ?2",
        params![id, buyer],
    )?;
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn provider_evidence(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db_mutex().lock().await;
    let mut stmt = db.connection().prepare(
        "SELECT id, model_slug, fingerprint_passed, canary_triggered, latency_ms, created_at
         FROM canary_runs WHERE provider_id = ?1 AND attestation_signature IS NOT NULL
         ORDER BY created_at DESC, rowid DESC LIMIT 50",
    )?;
    let checks = stmt
        .query_map(params![id], |row| {
            Ok(json!({
                "audit_id": row.get::<_, String>(0)?,
                "model_slug": row.get::<_, String>(1)?,
                "fingerprint_passed": row.get::<_, bool>(2)?,
                "canary_breached": row.get::<_, bool>(3)?,
                "latency_ms": row.get::<_, i64>(4)?,
                "created_at": row.get::<_, i64>(5)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(json!({"data": checks})))
}

#[derive(Deserialize)]
pub(crate) struct CheckInput {
    model_slug: String,
}

pub(crate) async fn run_check(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    Json(input): Json<CheckInput>,
) -> Result<Json<AuditRunOutcome>, GatewayError> {
    {
        let db = state.db_mutex().lock().await;
        require_owner(&db, &id, &headers)?;
    }
    let result = execute_marketplace_audit(
        &state,
        RunAuditRequest {
            provider_id: id,
            model_slug: input.model_slug,
            auditor_wallet: None,
        },
    )
    .await?;
    Ok(Json(result))
}

#[derive(Deserialize)]
pub(crate) struct ProviderInput {
    name: String,
    endpoint_url: String,
}

#[derive(Deserialize)]
pub(crate) struct ListingInput {
    upstream_model_id: String,
    enabled: bool,
}

fn management_key() -> String {
    format!(
        "sr_manage_{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    )
}

fn require_owner(db: &Database, id: &str, headers: &HeaderMap) -> Result<(), GatewayError> {
    let hash = hash_api_key(&extract_bearer_token(headers)?);
    let authorized = db.connection().query_row(
        "SELECT EXISTS(SELECT 1 FROM marketplace_provider_owners
                       WHERE provider_id = ?1 AND management_hash = ?2)",
        params![id, hash],
        |row| row.get(0),
    )?;
    if authorized {
        Ok(())
    } else {
        Err(GatewayError::Unauthorized(
            "Invalid provider management key".into(),
        ))
    }
}

pub(crate) fn is_managed(db: &Database, id: &str) -> Result<bool, rusqlite::Error> {
    db.connection().query_row(
        "SELECT EXISTS(SELECT 1 FROM marketplace_provider_owners WHERE provider_id = ?1)",
        params![id],
        |row| row.get(0),
    )
}

pub(crate) async fn register(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(input): Json<ProviderInput>,
) -> Result<(StatusCode, Json<Value>), GatewayError> {
    let now = now_unix_ts();
    let name = input.name.trim();
    if name.is_empty() || name.len() > 100 || input.endpoint_url.len() > 2048 {
        return Err(GatewayError::InvalidRequest(
            "Enter a valid provider name and endpoint".into(),
        ));
    }
    let endpoint = validate_provider_endpoint(&input.endpoint_url, EndpointPolicy::StrictHttps)?;
    let key = management_key();
    let id = format!("market_{}", Uuid::new_v4().simple());
    let db = state.db_mutex().lock().await;
    let buyer = require_buyer(&db, &headers)?;
    let tx = db.connection().unchecked_transaction()?;
    let existing: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM marketplace_provider_owners WHERE created_by = ?1)",
        params![buyer],
        |row| row.get(0),
    )?;
    if existing {
        return Err(GatewayError::InvalidRequest(
            "A provider is already registered for this session".into(),
        ));
    }
    db.insert_provider(&ProviderRow {
        id: id.clone(),
        name: name.to_owned(),
        endpoint_url: endpoint.normalized_url,
        payout_wallet: None,
        model_creator_wallet: None,
        trust_score: INITIAL_EXTERNAL_TRUST_SCORE,
        canary_breached: false,
        is_seeded: false,
        created_at: now,
    })?;
    tx.execute(
        "INSERT INTO marketplace_provider_owners (provider_id, created_by, management_hash)
         VALUES (?1, ?2, ?3)",
        params![id, buyer, hash_api_key(&key)],
    )?;
    tx.commit()?;
    state.invalidate_cache("v1_leaderboard");
    Ok((
        StatusCode::CREATED,
        Json(json!({"provider_id": id, "management_key": key})),
    ))
}

pub(crate) async fn save_listing(
    State(state): State<Arc<AppState>>,
    Path((id, slug)): Path<(String, String)>,
    headers: HeaderMap,
    Json(input): Json<ListingInput>,
) -> Result<StatusCode, GatewayError> {
    let upstream_id = input.upstream_model_id.trim();
    if slug.is_empty()
        || slug.len() > 100
        || !slug
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        || upstream_id.is_empty()
        || upstream_id.len() > 200
        || upstream_id
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return Err(GatewayError::InvalidRequest(
            "Enter a valid listing name and exact upstream model ID".into(),
        ));
    }
    let db = state.db_mutex().lock().await;
    require_owner(&db, &id, &headers)?;
    if input.enabled && state.resolve_operator_key(&id).is_some() {
        return Err(GatewayError::InvalidRequest(
            "Free listings cannot use gateway credentials".into(),
        ));
    }
    let listing_id = format!("{id}:{slug}");
    let tx = db.connection().unchecked_transaction()?;
    let existing: Option<String> = tx
        .query_row(
            "SELECT upstream_model_id FROM provider_models WHERE id = ?1",
            params![listing_id],
            |row| row.get(0),
        )
        .optional()?;
    if existing
        .as_deref()
        .is_some_and(|current| current != upstream_id)
    {
        return Err(GatewayError::InvalidRequest(
            "Use a new listing name for a different upstream model so prior evidence stays attached to the original model".into(),
        ));
    }
    if existing.is_none() {
        let count: i64 = tx.query_row(
            "SELECT count(*) FROM provider_models WHERE provider_id = ?1",
            params![id],
            |row| row.get(0),
        )?;
        if count >= 20 {
            return Err(GatewayError::InvalidRequest(
                "This provider already has 20 model listings".into(),
            ));
        }
    }
    tx.execute(
        "INSERT INTO provider_models
         (id, provider_id, model_slug, upstream_model_id, price_micros_per_million, supports_zero_retention)
         VALUES (?1, ?2, ?3, ?4, 0, 0)
         ON CONFLICT(id) DO NOTHING",
        params![listing_id, id, slug, upstream_id],
    )?;
    tx.execute(
        "INSERT INTO marketplace_listings (model_id, price_basis, enabled)
         VALUES (?1, 'provider_declared_free', ?2)
         ON CONFLICT(model_id) DO UPDATE SET enabled = excluded.enabled",
        params![listing_id, input.enabled],
    )?;
    tx.commit()?;
    state.invalidate_cache("v1_models");
    Ok(StatusCode::NO_CONTENT)
}

pub(crate) async fn managed_listings(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db_mutex().lock().await;
    require_owner(&db, &id, &headers)?;
    let mut stmt = db.connection().prepare(
        "SELECT pm.model_slug, pm.upstream_model_id, ml.enabled,
                EXISTS(SELECT 1 FROM declared_free_listings WHERE listing_id = pm.id)
         FROM provider_models pm JOIN marketplace_listings ml ON ml.model_id = pm.id
         WHERE pm.provider_id = ?1 ORDER BY pm.model_slug",
    )?;
    let has_no_key = state.resolve_operator_key(&id).is_none();
    let items = stmt
        .query_map(params![id], |row| {
            Ok(json!({
                "model_slug": row.get::<_, String>(0)?,
                "upstream_model_id": row.get::<_, String>(1)?,
                "enabled": row.get::<_, bool>(2)?,
                "eligible": has_no_key && row.get::<_, bool>(3)?,
            }))
        })?
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Json(json!({"data": items})))
}

pub(crate) async fn rotate_key(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db_mutex().lock().await;
    require_owner(&db, &id, &headers)?;
    let key = management_key();
    db.connection().execute(
        "UPDATE marketplace_provider_owners SET management_hash = ?2 WHERE provider_id = ?1",
        params![id, hash_api_key(&key)],
    )?;
    Ok(Json(json!({"management_key": key})))
}

pub(crate) async fn revoke_key(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> Result<StatusCode, GatewayError> {
    let db = state.db_mutex().lock().await;
    require_owner(&db, &id, &headers)?;
    let tx = db.connection().unchecked_transaction()?;
    tx.execute(
        "UPDATE marketplace_provider_owners SET management_hash = NULL WHERE provider_id = ?1",
        params![id],
    )?;
    tx.execute(
        "UPDATE marketplace_listings SET enabled = 0 WHERE model_id IN
         (SELECT id FROM provider_models WHERE provider_id = ?1)",
        params![id],
    )?;
    tx.commit()?;
    state.invalidate_cache("v1_models");
    Ok(StatusCode::NO_CONTENT)
}
