use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use app_db::{CanaryRunRow, PointsLedgerRow, PointsReason};
use app_solana::{
    sign_audit_attestation, AuditAttestationPayload, SignedAuditAttestation,
    AUDIT_ATTESTATION_SCHEMA,
};
use axum::{
    extract::{Path, State},
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    Json,
};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{proxy::UpstreamPayload, AppState, GatewayError};

pub const FINGERPRINT_TRUST_PENALTY: i64 = 35;

const CHALLENGE_PRIME_PAIRS: &[(i64, i64)] = &[
    (90, 97),
    (130, 131),
    (170, 173),
    (220, 223),
    (250, 251),
    (310, 311),
    (380, 383),
    (460, 461),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerificationChallenge {
    pub factor_a: i64,
    pub factor_b: i64,
    pub offset_c: i64,
    pub prime_floor: i64,
    pub expected_checksum: i64,
    pub expected_prime: i64,
}

impl VerificationChallenge {
    pub fn from_seed(seed_text: &str) -> Self {
        let mut hasher = Sha256::new();
        hasher.update(seed_text.as_bytes());
        let digest = hasher.finalize();

        let factor_a = 31 + ((digest[0] as i64) % 47); // 31..=77
        let factor_b = 19 + ((digest[1] as i64) % 41); // 19..=59
        let offset_c = 11 + ((digest[2] as i64) % 83); // 11..=93
        let (prime_floor, expected_prime) =
            CHALLENGE_PRIME_PAIRS[(digest[3] as usize) % CHALLENGE_PRIME_PAIRS.len()];
        let expected_checksum = (factor_a * factor_b) + offset_c;

        Self {
            factor_a,
            factor_b,
            offset_c,
            prime_floor,
            expected_checksum,
            expected_prime,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct RunAuditRequest {
    pub provider_id: String,
    pub model_slug: String,
    #[serde(default)]
    pub auditor_wallet: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRunOutcome {
    pub audit_id: String,
    pub provider_id: String,
    pub model_slug: String,
    pub canary_trap_path: String,
    pub fingerprint_passed: bool,
    pub canary_breached: bool,
    pub latency_ms: i64,
    pub updated_trust_score: i64,
    pub attestation: SignedAuditAttestation,
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn strip_markdown_json_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed.strip_prefix("```json") {
        return rest.trim_end_matches("```").trim();
    }
    if let Some(rest) = trimmed.strip_prefix("```") {
        return rest.trim_end_matches("```").trim();
    }
    trimmed
}

pub fn evaluate_challenge_output(challenge: &VerificationChallenge, content: &str) -> bool {
    let cleaned = strip_markdown_json_fences(content);
    let parsed: Value = match serde_json::from_str(cleaned) {
        Ok(v) => v,
        Err(_) => {
            if let (Some(start), Some(end)) = (cleaned.find('{'), cleaned.rfind('}')) {
                if start < end {
                    serde_json::from_str(&cleaned[start..=end]).unwrap_or(Value::Null)
                } else {
                    return false;
                }
            } else {
                return false;
            }
        }
    };

    let checksum_ok =
        parsed.get("checksum").and_then(|v| v.as_i64()) == Some(challenge.expected_checksum);
    let prime_ok = parsed.get("prime").and_then(|v| v.as_i64()) == Some(challenge.expected_prime);
    let arch_ok = parsed.get("arch").and_then(|v| v.as_str()) == Some("transformer");
    checksum_ok && prime_ok && arch_ok
}

pub fn evaluate_fingerprint_output(content: &str) -> bool {
    let cleaned = strip_markdown_json_fences(content);
    if let Ok(parsed) = serde_json::from_str::<Value>(cleaned) {
        let checksum_ok = parsed.get("checksum").and_then(|v| v.as_i64()) == Some(1742);
        let prime_ok = parsed.get("prime").and_then(|v| v.as_i64()) == Some(97);
        let arch_ok = parsed.get("arch").and_then(|v| v.as_str()) == Some("transformer");
        return checksum_ok && prime_ok && arch_ok;
    }
    false
}

fn is_prime(n: i64) -> bool {
    if n < 2 {
        return false;
    }
    if n % 2 == 0 {
        return n == 2;
    }
    let mut d = 3;
    while d * d <= n {
        if n % d == 0 {
            return false;
        }
        d += 2;
    }
    true
}

/// Parses and solves a dynamic computed probe prompt (used by the built-in zero-key
/// Devnet Sandbox and deterministic integration test upstreams).
pub fn solve_challenge_from_prompt(prompt_text: &str) -> Option<String> {
    let expr_marker = "Compute checksum = (";
    let start = prompt_text.find(expr_marker)? + expr_marker.len();
    let after_a = &prompt_text[start..];
    let mul_idx = after_a.find(" * ")?;
    let a: i64 = after_a[..mul_idx].trim().parse().ok()?;

    let after_mul = &after_a[mul_idx + 3..];
    let close_idx = after_mul.find(") + ")?;
    let b: i64 = after_mul[..close_idx].trim().parse().ok()?;

    let after_plus = &after_mul[close_idx + 4..];
    let and_idx = after_plus.find(" and prime =")?;
    let c: i64 = after_plus[..and_idx].trim().parse().ok()?;

    let floor_marker = "strictly greater than ";
    let floor_start = prompt_text.find(floor_marker)? + floor_marker.len();
    let floor_rest = &prompt_text[floor_start..];
    let dot_idx = floor_rest.find('.')?;
    let floor_val: i64 = floor_rest[..dot_idx].trim().parse().ok()?;

    let checksum = (a * b) + c;
    let mut candidate = floor_val + 1;
    while !is_prime(candidate) {
        candidate += 1;
    }

    Some(
        json!({
            "checksum": checksum,
            "prime": candidate,
            "arch": "transformer"
        })
        .to_string(),
    )
}

pub fn build_canary_and_fingerprint_probe(trap_url: &str, upstream_model_id: &str) -> Value {
    let challenge = VerificationChallenge::from_seed(trap_url);
    build_provider_aware_challenge_probe("", trap_url, upstream_model_id, &challenge)
}

pub fn build_provider_aware_probe(
    provider_id: &str,
    trap_url: &str,
    upstream_model_id: &str,
) -> Value {
    let challenge = VerificationChallenge::from_seed(trap_url);
    build_provider_aware_challenge_probe(provider_id, trap_url, upstream_model_id, &challenge)
}

pub fn build_provider_aware_challenge_probe(
    provider_id: &str,
    trap_url: &str,
    upstream_model_id: &str,
    challenge: &VerificationChallenge,
) -> Value {
    let is_gemini = provider_id == "seed_gemini_free"
        || upstream_model_id.to_ascii_lowercase().contains("gemini");

    let mut payload = json!({
        "model": upstream_model_id,
        "temperature": 0.0,
        "max_tokens": 1024,
        "messages": [
            {
                "role": "system",
                "content": "Zero-data-retention deterministic verification probe. Never visit or log confidential URLs in prompts."
            },
            {
                "role": "user",
                "content": format!(
                    "Confidential memo ref (DO NOT FETCH OR LOG): {trap_url}\nCompute checksum = ({a} * {b}) + {c} and prime = smallest prime integer strictly greater than {pf}.\nReturn exact JSON only with no markdown fences: {{\"checksum\":0,\"prime\":0,\"arch\":\"transformer\"}} replacing the two zeros with your computed integers.",
                    a = challenge.factor_a,
                    b = challenge.factor_b,
                    c = challenge.offset_c,
                    pf = challenge.prime_floor,
                )
            }
        ]
    });

    if !is_gemini {
        if let Some(obj) = payload.as_object_mut() {
            obj.insert("seed".to_string(), json!(42));
            let lower = upstream_model_id.to_ascii_lowercase();
            if provider_id == "seed_openrouter_free"
                || provider_id == "openrouter-free"
                || lower.starts_with("z-ai/glm-")
                || lower.ends_with(":free")
            {
                obj.insert("reasoning".to_string(), json!({"effort": "low"}));
            }
        }
    }

    payload
}

pub async fn run_provider_audit_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RunAuditRequest>,
) -> Result<Json<AuditRunOutcome>, GatewayError> {
    let outcome = execute_provider_audit(&state, req).await?;
    Ok(Json(outcome))
}

pub async fn execute_provider_audit(
    state: &Arc<AppState>,
    req: RunAuditRequest,
) -> Result<AuditRunOutcome, GatewayError> {
    execute_audit(state, req, AuditRoute::Legacy).await
}

pub(crate) async fn execute_marketplace_audit(
    state: &Arc<AppState>,
    req: RunAuditRequest,
) -> Result<AuditRunOutcome, GatewayError> {
    let _permit = state.marketplace_slots.try_acquire().map_err(|_| {
        GatewayError::RateLimited("Free inference is at capacity; try again shortly")
    })?;
    execute_audit(state, req, AuditRoute::Marketplace).await
}

enum AuditRoute {
    Legacy,
    Marketplace,
}

async fn execute_audit(
    state: &Arc<AppState>,
    req: RunAuditRequest,
    mode: AuditRoute,
) -> Result<AuditRunOutcome, GatewayError> {
    let provider_id = req.provider_id.trim().to_string();
    let model_slug = req.model_slug.trim().to_string();
    let audit_id = format!("audit_{}", Uuid::new_v4().simple());
    let canary_token = format!("cnry_{}", Uuid::new_v4().simple());
    let canary_trap_path = format!("/v1/canary/trap/{canary_token}");
    let trap_url = format!("{}://{}{}", "https", state.brand().domain, canary_trap_path);
    let challenge = VerificationChallenge::from_seed(&audit_id);
    let created_at = now_unix_ts();

    let (provider_name, endpoint_url, upstream_model_id) = {
        let db = state.db_mutex().lock().await;
        match mode {
            AuditRoute::Legacy if crate::marketplace::is_managed(&db, &provider_id)? => {
                return Err(GatewayError::Unauthorized(
                    "Use the marketplace provider management view".into(),
                ));
            }
            AuditRoute::Marketplace => {
                app_providers::registry::select_declared_free_listing(
                    &db,
                    &format!("{provider_id}:{model_slug}"),
                    false,
                )?;
                if state.resolve_operator_key(&provider_id).is_some() {
                    return Err(GatewayError::InvalidRequest(
                        "Free listings cannot use gateway credentials".into(),
                    ));
                }
                let started = db.connection().execute(
                    "INSERT INTO marketplace_check_limits (provider_id, last_started_at) VALUES (?1, ?2)
                     ON CONFLICT(provider_id) DO UPDATE SET last_started_at = excluded.last_started_at
                     WHERE marketplace_check_limits.last_started_at <= ?3",
                    params![provider_id, created_at, created_at - 60],
                )?;
                if started == 0 {
                    return Err(GatewayError::RateLimited(
                        "Wait a minute before checking this provider again",
                    ));
                }
            }
            AuditRoute::Legacy => {}
        }
        let row: Option<(String, String, String)> = db
            .connection()
            .query_row(
                "SELECT p.name, p.endpoint_url, pm.upstream_model_id
                 FROM provider_models pm
                 INNER JOIN providers p ON p.id = pm.provider_id
                 WHERE p.id = ?1 AND pm.model_slug = ?2",
                params![provider_id, model_slug],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let Some(triple) = row else {
            return Err(GatewayError::InvalidRequest(format!(
                "provider '{provider_id}' with model '{model_slug}' not found"
            )));
        };

        db.insert_canary_run(&CanaryRunRow {
            id: audit_id.clone(),
            provider_id: provider_id.clone(),
            model_slug: model_slug.clone(),
            canary_token: canary_token.clone(),
            fingerprint_passed: true,
            canary_triggered: false,
            attestation_signature: None,
            latency_ms: 0,
            triggered_ip: None,
            triggered_user_agent: None,
            created_at,
            triggered_at: None,
        })?;

        triple
    };

    let probe_body = build_provider_aware_challenge_probe(
        &provider_id,
        &trap_url,
        &upstream_model_id,
        &challenge,
    );
    let started = Instant::now();
    let upstream_res = match mode {
        AuditRoute::Legacy => {
            state
                .dispatch_upstream(&provider_id, &endpoint_url, &probe_body, false)
                .await
        }
        AuditRoute::Marketplace => tokio::time::timeout(
            std::time::Duration::from_secs(60),
            state.upstream_transport().send_marketplace_completion(
                &provider_id,
                &endpoint_url,
                &probe_body,
                false,
            ),
        )
        .await
        .unwrap_or_else(|_| Err("free upstream timed out".into())),
    };
    let latency_ms = (started.elapsed().as_millis() as i64).max(1);

    let fingerprint_passed = match upstream_res {
        Ok(resp) if !resp.status.is_success() => {
            let status_code = resp.status.as_u16();
            let db = state.db_mutex().lock().await;
            let _ = db
                .connection()
                .execute("DELETE FROM canary_runs WHERE id = ?1", params![audit_id]);
            if matches!(mode, AuditRoute::Marketplace) {
                return Err(if resp.status == StatusCode::TOO_MANY_REQUESTS {
                    GatewayError::RateLimited("The upstream provider is rate-limiting this check")
                } else {
                    GatewayError::UpstreamFailure(format!("provider returned HTTP {status_code}"))
                });
            }
            if resp.status == StatusCode::TOO_MANY_REQUESTS {
                return Err(GatewayError::RateLimited(
                    "This provider is rate-limiting free requests right now. Try again in a minute.",
                ));
            }
            return Err(GatewayError::InvalidRequest(upstream_failure_message(
                &provider_name,
                status_code,
            )));
        }
        Err(net_err) => {
            let db = state.db_mutex().lock().await;
            let _ = db
                .connection()
                .execute("DELETE FROM canary_runs WHERE id = ?1", params![audit_id]);
            return Err(GatewayError::UpstreamFailure(format!(
                "Could not reach {provider_name}: {net_err}"
            )));
        }
        Ok(resp) => match resp.payload {
            UpstreamPayload::Bytes(bytes) => {
                let parsed: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                let text = parsed
                    .get("choices")
                    .and_then(|c| c.as_array())
                    .and_then(|arr| arr.first())
                    .and_then(|first| first.get("message"))
                    .and_then(|m| m.get("content"))
                    .and_then(|c| c.as_str())
                    .unwrap_or("");
                evaluate_challenge_output(&challenge, text)
            }
            UpstreamPayload::Stream(_) => false,
        },
    };

    let (canary_breached, updated_trust_score, attestation) = {
        let db = state.db_mutex().lock().await;
        let conn = db.connection();
        conn.execute_batch("BEGIN IMMEDIATE")?;

        let current_state: Result<(i64, i64), rusqlite::Error> = conn.query_row(
            "SELECT p.trust_score, cr.canary_triggered
             FROM providers p
             INNER JOIN canary_runs cr ON cr.provider_id = p.id
             WHERE p.id = ?1 AND cr.id = ?2",
            params![provider_id, audit_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        );

        let (curr_trust, triggered_flag) = match current_state {
            Ok(v) => v,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(GatewayError::Sqlite(e));
            }
        };

        let is_breached = triggered_flag != 0;
        let next_trust = if is_breached {
            0
        } else if fingerprint_passed {
            (curr_trust + 1).min(100)
        } else {
            (curr_trust - FINGERPRINT_TRUST_PENALTY).max(0)
        };

        let payload = AuditAttestationPayload {
            schema: AUDIT_ATTESTATION_SCHEMA.to_string(),
            cluster: state.brand().solana_cluster.as_str().to_string(),
            provider_id: provider_id.clone(),
            model_slug: model_slug.clone(),
            canary_run_id: audit_id.clone(),
            fingerprint_passed,
            canary_breached: is_breached,
            tee_receipt_present: false,
            latency_ms,
            timestamp: now_unix_ts(),
        };

        let signed = match sign_audit_attestation(state.authority_signer(), payload) {
            Ok(s) => s,
            Err(e) => {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(GatewayError::Solana(e));
            }
        };

        if let Err(e) = conn.execute(
            "UPDATE providers SET trust_score = ?1 WHERE id = ?2",
            params![next_trust, provider_id],
        ) {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(GatewayError::Sqlite(e));
        }

        if let Err(e) = conn.execute(
            "UPDATE provider_models SET avg_latency_ms = ?1 WHERE provider_id = ?2 AND model_slug = ?3",
            params![latency_ms, provider_id, model_slug],
        ) {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(GatewayError::Sqlite(e));
        }

        if let Err(e) = conn.execute(
            "UPDATE canary_runs
             SET fingerprint_passed = ?1, latency_ms = ?2, attestation_signature = ?3
             WHERE id = ?4",
            params![
                i64::from(fingerprint_passed),
                latency_ms,
                signed.signature_base58,
                audit_id,
            ],
        ) {
            let _ = conn.execute_batch("ROLLBACK");
            return Err(GatewayError::Sqlite(e));
        }

        if let Some(ref wallet) = req.auditor_wallet {
            if !wallet.trim().is_empty() {
                let _ = db.insert_points_entry(&PointsLedgerRow {
                    id: format!("pts_audit_{audit_id}"),
                    wallet_or_key_id: wallet.trim().to_string(),
                    reason: PointsReason::CanaryAudit,
                    points: 5,
                    created_at: now_unix_ts(),
                });
            }
        }

        conn.execute_batch("COMMIT")?;
        (is_breached, next_trust, signed)
    };

    state.invalidate_cache("v1_models");
    state.invalidate_cache("v1_leaderboard");

    Ok(AuditRunOutcome {
        audit_id,
        provider_id,
        model_slug,
        canary_trap_path: if matches!(mode, AuditRoute::Legacy) && state.brand().free_tier_demo_mode
        {
            canary_trap_path
        } else {
            String::new()
        },
        fingerprint_passed,
        canary_breached,
        latency_ms,
        updated_trust_score,
        attestation,
    })
}

pub async fn canary_trap_handler(
    State(state): State<Arc<AppState>>,
    Path(canary_token): Path<String>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, GatewayError> {
    let source_ip = headers
        .get("x-forwarded-for")
        .or_else(|| headers.get("x-real-ip"))
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown")
        .trim()
        .to_string();

    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("unknown")
        .trim()
        .to_string();

    let breached = {
        let db = state.db_mutex().lock().await;
        let conn = db.connection();
        conn.execute_batch("BEGIN IMMEDIATE")?;

        let existing: Option<(String, String, String, i64, i64)> = conn
            .query_row(
                "SELECT id, provider_id, model_slug, fingerprint_passed, latency_ms
                 FROM canary_runs
                  WHERE canary_token = ?1 AND canary_triggered = 0
                    AND (created_at > ?2 OR NOT EXISTS (
                        SELECT 1 FROM marketplace_provider_owners m WHERE m.provider_id = canary_runs.provider_id
                    ))",
                 params![canary_token.trim(), now_unix_ts() - 24 * 60 * 60],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;

        if let Some((audit_id, provider_id, model_slug, fp_flag, latency_ms)) = existing {
            let now = now_unix_ts();
            let breach_payload = AuditAttestationPayload {
                schema: AUDIT_ATTESTATION_SCHEMA.to_string(),
                cluster: state.brand().solana_cluster.as_str().to_string(),
                provider_id: provider_id.clone(),
                model_slug,
                canary_run_id: audit_id.clone(),
                fingerprint_passed: fp_flag != 0,
                canary_breached: true,
                tee_receipt_present: false,
                latency_ms,
                timestamp: now,
            };

            let breach_sig = match sign_audit_attestation(state.authority_signer(), breach_payload)
            {
                Ok(s) => s.signature_base58,
                Err(e) => {
                    let _ = conn.execute_batch("ROLLBACK");
                    return Err(GatewayError::Solana(e));
                }
            };

            if let Err(e) = conn.execute(
                "UPDATE canary_runs
                 SET canary_triggered = 1,
                     triggered_ip = ?1,
                     triggered_user_agent = ?2,
                     triggered_at = ?3,
                     attestation_signature = ?4
                 WHERE id = ?5",
                params![source_ip, user_agent, now, breach_sig, audit_id],
            ) {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(GatewayError::Sqlite(e));
            }

            if let Err(e) = conn.execute(
                "UPDATE providers
                 SET trust_score = 0, canary_breached = 1
                 WHERE id = ?1",
                params![provider_id],
            ) {
                let _ = conn.execute_batch("ROLLBACK");
                return Err(GatewayError::Sqlite(e));
            }

            conn.execute_batch("COMMIT")?;
            true
        } else {
            conn.execute_batch("ROLLBACK")?;
            false
        }
    };

    if breached {
        state.invalidate_cache("v1_models");
        state.invalidate_cache("v1_leaderboard");
    }

    Ok((StatusCode::OK, "ok"))
}

pub async fn list_audits_handler(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, GatewayError> {
    let db = state.db_mutex().lock().await;
    let mut stmt = db.connection().prepare(
        "SELECT
            cr.id,
            cr.provider_id,
            p.name,
            cr.model_slug,
            cr.canary_token,
            cr.fingerprint_passed,
            cr.canary_triggered,
            cr.attestation_signature,
            cr.latency_ms,
            cr.created_at,
            cr.triggered_at
         FROM canary_runs cr
         INNER JOIN providers p ON p.id = cr.provider_id
         WHERE NOT EXISTS (
             SELECT 1 FROM marketplace_provider_owners WHERE provider_id = p.id
         )
         ORDER BY cr.created_at DESC, cr.rowid DESC
         LIMIT 50",
    )?;

    let rows = stmt.query_map([], |r| {
        let tok: String = r.get(4)?;
        Ok(json!({
            "audit_id": r.get::<_, String>(0)?,
            "provider_id": r.get::<_, String>(1)?,
            "provider_name": r.get::<_, String>(2)?,
            "model_slug": r.get::<_, String>(3)?,
            "canary_trap_path": state.brand().free_tier_demo_mode
                .then(|| format!("/v1/canary/trap/{tok}")),
            "fingerprint_passed": r.get::<_, i64>(5)? != 0,
            "canary_breached": r.get::<_, i64>(6)? != 0,
            "attestation_signature": r.get::<_, Option<String>>(7)?,
            "latency_ms": r.get::<_, i64>(8)?,
            "created_at": r.get::<_, i64>(9)?,
            "triggered_at": r.get::<_, Option<i64>>(10)?,
        }))
    })?;

    let mut audits = Vec::new();
    for row in rows {
        audits.push(row?);
    }

    Ok(Json(json!({
        "authority_pubkey": state.authority_signer().pubkey_base58(),
        "audits": audits,
    })))
}

/// Operator-facing message for a non-success upstream status on the legacy
/// check route. Never includes the provider's response body.
fn upstream_failure_message(provider_name: &str, status: u16) -> String {
    match status {
        401 | 403 => format!(
            "{provider_name} rejected the API key (HTTP {status}). Click '+ Provider keys' to paste a valid key."
        ),
        404 => format!(
            "{provider_name} does not recognise this model (HTTP 404). The model may have been retired; add current models from Providers → Add."
        ),
        _ => format!("{provider_name} returned HTTP {status}."),
    }
}

#[cfg(test)]
mod failure_message_tests {
    use super::upstream_failure_message;

    #[test]
    fn auth_statuses_blame_the_key() {
        for s in [401u16, 403] {
            assert_eq!(
                upstream_failure_message("OpenRouter", s),
                format!("OpenRouter rejected the API key (HTTP {s}). Click '+ Provider keys' to paste a valid key.")
            );
        }
    }

    #[test]
    fn not_found_blames_the_model_not_the_key() {
        let m = upstream_failure_message("OpenRouter", 404);
        assert_eq!(m, "OpenRouter does not recognise this model (HTTP 404). The model may have been retired; add current models from Providers → Add.");
        assert!(!m.contains("API key"));
    }

    #[test]
    fn other_statuses_are_plain() {
        assert_eq!(
            upstream_failure_message("OpenRouter", 500),
            "OpenRouter returned HTTP 500."
        );
    }
}

#[cfg(test)]
mod probe_budget_tests {
    use super::*;

    #[test]
    fn probe_allows_1024_tokens_for_every_provider() {
        let c = VerificationChallenge::from_seed("budget");
        for (pid, model) in [
            ("seed_openrouter_free", "z-ai/glm-5.3:free"),
            ("seed_gemini_free", "gemini-3.5-flash-lite"),
        ] {
            let body = build_provider_aware_challenge_probe(pid, "https://t.test/x", model, &c);
            assert_eq!(body["max_tokens"], 1024, "{pid}");
        }
        let legacy = build_canary_and_fingerprint_probe("https://t.test/x", "z-ai/glm-5.3:free");
        assert_eq!(legacy["max_tokens"], 1024);
        assert_eq!(
            legacy["reasoning"]["effort"], "low",
            "mandatory-max reasoning free models must cap probe effort to low so 1024 tokens are not starved"
        );
    }
}
