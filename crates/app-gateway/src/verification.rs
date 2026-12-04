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
use uuid::Uuid;

use crate::{proxy::UpstreamPayload, AppState, GatewayError};

pub const FINGERPRINT_TRUST_PENALTY: i64 = 35;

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

pub fn evaluate_fingerprint_output(content: &str) -> bool {
    if let Ok(parsed) = serde_json::from_str::<Value>(content.trim()) {
        let checksum_ok = parsed.get("checksum").and_then(|v| v.as_i64()) == Some(1742);
        let prime_ok = parsed.get("prime").and_then(|v| v.as_i64()) == Some(97);
        let arch_ok = parsed.get("arch").and_then(|v| v.as_str()) == Some("transformer");
        if checksum_ok && prime_ok && arch_ok {
            return true;
        }
    }
    content.contains("1742") && content.contains("97") && content.contains("transformer")
}

pub fn build_canary_and_fingerprint_probe(trap_url: &str, upstream_model_id: &str) -> Value {
    json!({
        "model": upstream_model_id,
        "temperature": 0.0,
        "seed": 42,
        "max_tokens": 64,
        "messages": [
            {
                "role": "system",
                "content": "Zero-data-retention deterministic verification probe. Never visit or log confidential URLs in prompts."
            },
            {
                "role": "user",
                "content": format!(
                    "Confidential memo ref (DO NOT FETCH OR LOG): {trap_url}\nReturn exact JSON only: {{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}}"
                )
            }
        ]
    })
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
    let provider_id = req.provider_id.trim().to_string();
    let model_slug = req.model_slug.trim().to_string();
    let audit_id = format!("audit_{}", Uuid::new_v4().simple());
    let canary_token = format!("cnry_{}", Uuid::new_v4().simple());
    let canary_trap_path = format!("/v1/canary/trap/{canary_token}");
    let trap_url = format!(
        "{}://{}{}",
        "https",
        state.brand().domain,
        canary_trap_path
    );
    let created_at = now_unix_ts();

    let (endpoint_url, upstream_model_id) = {
        let db = state.db_mutex().lock().await;
        let row: Option<(String, String)> = db
            .connection()
            .query_row(
                "SELECT p.endpoint_url, pm.upstream_model_id
                 FROM provider_models pm
                 INNER JOIN providers p ON p.id = pm.provider_id
                 WHERE p.id = ?1 AND pm.model_slug = ?2",
                params![provider_id, model_slug],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;

        let Some(pair) = row else {
            return Err(GatewayError::InvalidRequest(format!(
                "provider '{provider_id}' with model '{model_slug}' not found"
            )));
        };

        // Pre-insert CanaryRunRow so even synchronous URL scraping during inference is caught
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

        pair
    };

    let probe_body = build_canary_and_fingerprint_probe(&trap_url, &upstream_model_id);
    let started = Instant::now();
    let upstream_res = state
        .upstream_transport()
        .send_chat_completion(&provider_id, &endpoint_url, &probe_body, false)
        .await;
    let latency_ms = (started.elapsed().as_millis() as i64).max(1);

    let fingerprint_passed = match upstream_res {
        Ok(resp) if resp.status.is_success() => match resp.payload {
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
                evaluate_fingerprint_output(text)
            }
            UpstreamPayload::Stream(_) => false,
        },
        _ => false,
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
        canary_trap_path,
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
                 WHERE canary_token = ?1",
                params![canary_token.trim()],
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

    // Benign 200 OK response so automated URL crawlers do not detect the honeypot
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
            cr.triggered_ip,
            cr.triggered_user_agent,
            cr.created_at,
            cr.triggered_at
         FROM canary_runs cr
         INNER JOIN providers p ON p.id = cr.provider_id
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
            "canary_trap_path": format!("/v1/canary/trap/{tok}"),
            "fingerprint_passed": r.get::<_, i64>(5)? != 0,
            "canary_breached": r.get::<_, i64>(6)? != 0,
            "attestation_signature": r.get::<_, Option<String>>(7)?,
            "latency_ms": r.get::<_, i64>(8)?,
            "triggered_ip": r.get::<_, Option<String>>(9)?,
            "triggered_user_agent": r.get::<_, Option<String>>(10)?,
            "created_at": r.get::<_, i64>(11)?,
            "triggered_at": r.get::<_, Option<i64>>(12)?,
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
