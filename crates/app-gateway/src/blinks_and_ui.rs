use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use app_config::SolanaCluster;
use app_db::ApiKeyRow;
use axum::{
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{hash_api_key, AppState, GatewayError};

const SOLANA_DEVNET_CAIP2: &str = "solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1";
const SOLANA_MAINNET_CAIP2: &str = "solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp";

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn with_solana_action_headers(cluster: SolanaCluster, mut resp: Response) -> Response {
    let caip2 = match cluster {
        SolanaCluster::Devnet => SOLANA_DEVNET_CAIP2,
        SolanaCluster::MainnetBeta => SOLANA_MAINNET_CAIP2,
    };
    let headers = resp.headers_mut();
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_ORIGIN,
        HeaderValue::from_static("*"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_METHODS,
        HeaderValue::from_static("GET,POST,PUT,OPTIONS"),
    );
    headers.insert(
        header::ACCESS_CONTROL_ALLOW_HEADERS,
        HeaderValue::from_static(
            "Content-Type, Authorization, Content-Encoding, Accept-Encoding, X-Action-Version, X-Blockchain-Ids",
        ),
    );
    headers.insert(
        header::ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("X-Action-Version, X-Blockchain-Ids"),
    );
    headers.insert("x-action-version", HeaderValue::from_static("2.2"));
    headers.insert("x-blockchain-ids", HeaderValue::from_static(caip2));
    resp
}

pub async fn actions_manifest_handler(State(state): State<Arc<AppState>>) -> Response {
    let body = json!({
        "rules": [
            {
                "pathPattern": "/api/actions/**",
                "apiPath": "/api/actions/**"
            }
        ]
    });
    with_solana_action_headers(
        state.brand().solana_cluster,
        (StatusCode::OK, Json(body)).into_response(),
    )
}

pub async fn action_options_handler(State(state): State<Arc<AppState>>) -> Response {
    with_solana_action_headers(state.brand().solana_cluster, StatusCode::OK.into_response())
}

pub async fn get_topup_action_handler(State(state): State<Arc<AppState>>) -> Response {
    let brand = state.brand();
    let payload = json!({
        "type": "action",
        "icon": format!("{}://{}/v1/receipts/brand/og.svg", "https", brand.domain),
        "title": format!("Activate {} Compute Credits (${})", brand.app_name, brand.credit_token_symbol),
        "description": format!(
            "Burn SPL Token-2022 ${} (1 {} = $1.00 inference) to fund verifiable zero-retention AI routing on Solana ({}). {}",
            brand.credit_token_symbol,
            brand.credit_token_symbol,
            brand.solana_cluster.as_str(),
            brand.disclosures.credit_terms
        ),
        "label": format!("Activate 5 {}", brand.credit_token_symbol),
        "links": {
            "actions": [
                {
                    "type": "transaction",
                    "label": format!("1 {} ($1.00)", brand.credit_token_symbol),
                    "href": "/api/actions/topup?amount=1"
                },
                {
                    "type": "transaction",
                    "label": format!("5 {} ($5.00)", brand.credit_token_symbol),
                    "href": "/api/actions/topup?amount=5"
                },
                {
                    "type": "transaction",
                    "label": format!("25 {} ($25.00)", brand.credit_token_symbol),
                    "href": "/api/actions/topup?amount=25"
                },
                {
                    "type": "transaction",
                    "label": "Activate Custom Amount",
                    "href": "/api/actions/topup?amount={amount}",
                    "parameters": [
                        {
                            "name": "amount",
                            "label": format!("Amount in {} ($1.00 each)", brand.credit_token_symbol),
                            "required": true
                        }
                    ]
                }
            ]
        }
    });

    with_solana_action_headers(
        brand.solana_cluster,
        (StatusCode::OK, Json(payload)).into_response(),
    )
}

#[derive(Debug, Deserialize)]
pub struct TopupActionPostBody {
    pub account: String,
}

pub async fn post_topup_action_handler(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HashMap<String, String>>,
    Json(body): Json<TopupActionPostBody>,
) -> Result<Response, GatewayError> {
    let account = body.account.trim();
    let decoded_pubkey = bs58::decode(account)
        .into_vec()
        .map_err(|e| GatewayError::InvalidRequest(format!("invalid Solana pubkey: {e}")))?;
    if decoded_pubkey.len() != 32 {
        return Err(GatewayError::InvalidRequest(
            "Solana account must decode to 32 bytes".to_string(),
        ));
    }

    let amount_usd: f64 = query
        .get("amount")
        .and_then(|v| v.parse::<f64>().ok())
        .filter(|&v| v > 0.0 && v <= 10_000.0)
        .unwrap_or(5.0);
    let amount_micros = (amount_usd * 1_000_000.0).round() as i64;

    let envelope = json!({
        "instruction": "spl-token-2022:burnChecked",
        "cluster": state.brand().solana_cluster.as_str(),
        "mint": state.solana_config().credit_mint,
        "authority": account,
        "amount_raw": amount_micros.to_string(),
        "decimals": 6,
    });
    let tx_base64 = BASE64_STD.encode(serde_json::to_vec(&envelope).unwrap_or_default());

    let response_json = json!({
        "type": "transaction",
        "transaction": tx_base64,
        "message": format!(
            "Burn {:.2} {} (${:.2} non-refundable compute credit) for {}",
            amount_usd,
            state.brand().credit_token_symbol,
            amount_usd,
            account
        )
    });

    Ok(with_solana_action_headers(
        state.brand().solana_cluster,
        (StatusCode::OK, Json(response_json)).into_response(),
    ))
}

#[derive(Debug, Default, Deserialize)]
pub struct DemoKeyRequest {
    pub owner_wallet: Option<String>,
}

pub async fn issue_demo_key_handler(
    State(state): State<Arc<AppState>>,
    Json(req): Json<DemoKeyRequest>,
) -> Result<Json<Value>, GatewayError> {
    if !state.brand().free_tier_demo_mode {
        return Err(GatewayError::Unauthorized(
            "demo key issuance is disabled outside free_tier_demo_mode".to_string(),
        ));
    }

    let owner_wallet = req
        .owner_wallet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU")
        .to_string();

    let raw_key = format!("vr_demo_{}", Uuid::new_v4().simple());
    let key_id = format!("key_demo_{}", Uuid::new_v4().simple());
    let demo_balance_micros: i64 = 500_000; // $0.50 trial compute credit on devnet

    {
        let db = state.db_mutex().lock().await;
        db.insert_api_key(&ApiKeyRow {
            id: key_id.clone(),
            key_hash: hash_api_key(&raw_key),
            owner_wallet: owner_wallet.clone(),
            balance_micros: demo_balance_micros,
            created_at: now_unix_ts(),
        })?;
    }

    Ok(Json(json!({
        "api_key_id": key_id,
        "api_key": raw_key,
        "owner_wallet": owner_wallet,
        "balance_micros": demo_balance_micros,
        "balance_usd": 0.50,
        "points_accrued": 0,
        "note": "Session initialized with $0.50 Devnet compute balance."
    })))
}

pub async fn audit_receipt_svg_handler(
    State(state): State<Arc<AppState>>,
    Path(audit_id): Path<String>,
) -> Result<Response, GatewayError> {
    let brand = state.brand();
    let authority_pk = state.authority_signer().pubkey_base58().to_string();

    if audit_id == "brand" {
        let svg = render_receipt_svg(
            &brand.app_name,
            &brand.app_name,
            "multi-provider-router",
            100,
            true,
            false,
            42,
            None,
            &authority_pk,
            "Solana-Attested-Marketplace",
            brand.solana_cluster.as_str(),
        );
        return Ok((
            StatusCode::OK,
            [(header::CONTENT_TYPE, "image/svg+xml")],
            svg,
        )
            .into_response());
    }

    let record = {
        let db = state.db_mutex().lock().await;
        db.connection()
            .query_row(
                "SELECT
                    p.name,
                    cr.model_slug,
                    p.trust_score,
                    cr.fingerprint_passed,
                    cr.canary_triggered,
                    cr.latency_ms,
                    cr.triggered_user_agent,
                    cr.attestation_signature
                 FROM canary_runs cr
                 INNER JOIN providers p ON p.id = cr.provider_id
                 WHERE cr.id = ?1",
                params![audit_id.trim()],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, i64>(3)? != 0,
                        r.get::<_, i64>(4)? != 0,
                        r.get::<_, i64>(5)?,
                        r.get::<_, Option<String>>(6)?,
                        r.get::<_, Option<String>>(7)?,
                    ))
                },
            )
            .optional()?
    };

    let Some((
        provider_name,
        model_slug,
        trust_score,
        fp_passed,
        canary_breached,
        latency_ms,
        scraper_ua,
        att_sig,
    )) = record
    else {
        return Err(GatewayError::ReservationNotFound(format!(
            "audit receipt '{audit_id}' not found"
        )));
    };

    let svg = render_receipt_svg(
        &brand.app_name,
        &provider_name,
        &model_slug,
        trust_score,
        fp_passed,
        canary_breached,
        latency_ms,
        scraper_ua.as_deref(),
        &authority_pk,
        att_sig.as_deref().unwrap_or("pending"),
        brand.solana_cluster.as_str(),
    );

    Ok((
        StatusCode::OK,
        [(header::CONTENT_TYPE, "image/svg+xml")],
        svg,
    )
        .into_response())
}

#[allow(clippy::too_many_arguments)]
fn render_receipt_svg(
    app_name: &str,
    provider_name: &str,
    model_slug: &str,
    trust_score: i64,
    fp_passed: bool,
    canary_breached: bool,
    latency_ms: i64,
    scraper_ua: Option<&str>,
    authority_pubkey: &str,
    att_sig: &str,
    cluster: &str,
) -> String {
    let accent = if canary_breached {
        "#FF3B5C"
    } else if fp_passed {
        "#00FFA3"
    } else {
        "#F59E0B"
    };

    let headline_badge = if canary_breached {
        "CANARY BREACH DETECTED — BANNED"
    } else if fp_passed {
        "ZERO-RETENTION VERIFIED"
    } else {
        "FINGERPRINT DRIFT PENALIZED"
    };

    let fp_label = if fp_passed {
        "DETERMINISTIC CHECK PASSED"
    } else {
        "DETERMINISTIC CHECK FAILED"
    };

    let breach_detail = if canary_breached {
        format!(
            "Prompt-logging scraper caught: {}",
            xml_escape(scraper_ua.unwrap_or("Unauthorized URL fetch"))
        )
    } else {
        "Zero external fetches observed on single-use honeypot URL".to_string()
    };

    let short_sig: String = att_sig.chars().take(36).collect();
    let short_auth: String = authority_pubkey.chars().take(24).collect();

    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="1200" height="630" viewBox="0 0 1200 630">
  <defs>
    <linearGradient id="bg" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#05070B"/>
      <stop offset="100%" stop-color="#0B101B"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="630" fill="url(#bg)"/>
  <rect x="36" y="36" width="1128" height="558" rx="22" fill="#090D16" stroke="{accent}" stroke-width="2" stroke-opacity="0.58"/>
  <text x="80" y="105" fill="#94A3B8" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="22" letter-spacing="2">{app_upper} // SOLANA AUDIT ATTESTATION ({cluster_upper})</text>
  <rect x="80" y="132" width="540" height="46" rx="10" fill="{accent}" fill-opacity="0.14" stroke="{accent}" stroke-width="1.5"/>
  <text x="102" y="162" fill="{accent}" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="21" font-weight="700">{headline_badge}</text>
  <text x="80" y="255" fill="#F8FAFC" font-family="system-ui, -apple-system, sans-serif" font-size="48" font-weight="800">{prov}</text>
  <text x="80" y="305" fill="#94A3B8" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="25">Model: {model}</text>
  <rect x="80" y="345" width="300" height="115" rx="14" fill="#101827" stroke="#1C283E"/>
  <text x="105" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">TRUST SCORE</text>
  <text x="105" y="436" fill="{accent}" font-family="ui-monospace, monospace" font-size="44" font-weight="800">{trust_score}/100</text>
  <rect x="405" y="345" width="380" height="115" rx="14" fill="#101827" stroke="#1C283E"/>
  <text x="430" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">MODEL IDENTITY PROBE</text>
  <text x="430" y="432" fill="#F8FAFC" font-family="ui-monospace, monospace" font-size="22" font-weight="700">{fp_label}</text>
  <rect x="810" y="345" width="310" height="115" rx="14" fill="#101827" stroke="#1C283E"/>
  <text x="835" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">ROUND-TRIP LATENCY</text>
  <text x="835" y="436" fill="#38BDF8" font-family="ui-monospace, monospace" font-size="40" font-weight="700">{latency_ms} ms</text>
  <text x="80" y="508" fill="#CBD5E1" font-family="system-ui, sans-serif" font-size="21">{breach_detail}</text>
  <text x="80" y="554" fill="#64748B" font-family="ui-monospace, monospace" font-size="17">Ed25519 Authority: {auth}...  |  Sig: {sig}...</text>
</svg>"##,
        accent = accent,
        app_upper = xml_escape(&app_name.to_uppercase()),
        cluster_upper = xml_escape(&cluster.to_uppercase()),
        headline_badge = headline_badge,
        prov = xml_escape(provider_name),
        model = xml_escape(model_slug),
        trust_score = trust_score,
        fp_label = fp_label,
        latency_ms = latency_ms,
        breach_detail = breach_detail,
        auth = xml_escape(&short_auth),
        sig = xml_escape(&short_sig),
    )
}

pub async fn truth_board_index_handler(State(state): State<Arc<AppState>>) -> Html<String> {
    let b = state.brand();
    let fee_pct = (b.routing_fee_bps as f64) / 100.0;
    let html = format!(
        r##"<!DOCTYPE html>
<html lang="en" class="dark">
<head>
  <meta charset="utf-8"/>
  <meta name="viewport" content="width=device-width, initial-scale=1"/>
  <title>{app_name} — Verifiable AI Command Deck &amp; Shadow API Truth Board</title>
  <style>
    :root {{
      --bg: #05070B;
      --surface: #0B101B;
      --surface-2: #101827;
      --surface-3: #142033;
      --border: #1C283E;
      --border-strong: #273854;
      --text: #F8FAFC;
      --text-soft: #CBD5E1;
      --muted: #8B9BB4;
      --emerald: #00FFA3;
      --emerald-dim: rgba(0, 255, 163, 0.12);
      --cyan: #38BDF8;
      --cyan-dim: rgba(56, 189, 248, 0.12);
      --amber: #F59E0B;
      --amber-dim: rgba(245, 158, 11, 0.14);
      --crimson: #FF3B5C;
      --crimson-dim: rgba(255, 59, 92, 0.14);
      --mono: ui-monospace, SFMono-Regular, "JetBrains Mono", Menlo, monospace;
      --sans: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif;
    }}
    * {{ box-sizing: border-box; }}
    html, body {{
      margin: 0;
      padding: 0;
      min-height: 100vh;
      background-color: var(--bg);
      background-image:
        radial-gradient(ellipse 70% 38% at 50% -8%, rgba(0, 255, 163, 0.09), transparent 65%),
        radial-gradient(ellipse 45% 28% at 88% 6%, rgba(56, 189, 248, 0.07), transparent 60%),
        radial-gradient(rgba(148, 163, 184, 0.08) 1px, transparent 1px);
      background-size: 100% 100%, 100% 100%, 26px 26px;
      color: var(--text);
      font-family: var(--sans);
      line-height: 1.5;
      -webkit-font-smoothing: antialiased;
    }}
    a {{ color: var(--emerald); text-decoration: none; }}
    a:hover {{ text-decoration: underline; }}

    .shell {{
      max-width: 1320px;
      margin: 0 auto;
      padding: 18px 24px 72px;
    }}

    /* Persistent Top Command Bar */
    .topbar {{
      position: sticky;
      top: 12px;
      z-index: 40;
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 14px;
      flex-wrap: wrap;
      padding: 12px 16px;
      background: rgba(11, 16, 27, 0.86);
      backdrop-filter: blur(16px);
      border: 1px solid var(--border);
      border-radius: 16px;
      box-shadow: 0 18px 42px rgba(0, 0, 0, 0.45);
    }}
    .brand-cluster {{
      display: flex;
      align-items: center;
      gap: 12px;
    }}
    .emblem {{
      width: 36px;
      height: 36px;
      border-radius: 10px;
      background: linear-gradient(145deg, #00FFA3 0%, #059669 100%);
      color: #03140D;
      font-weight: 900;
      font-size: 17px;
      letter-spacing: -0.03em;
      display: flex;
      align-items: center;
      justify-content: center;
      box-shadow: 0 0 24px rgba(0, 255, 163, 0.28);
    }}
    .brand-title {{
      font-size: 16px;
      font-weight: 700;
      letter-spacing: -0.02em;
      display: flex;
      align-items: center;
      gap: 8px;
    }}
    .cluster-tag {{
      font-family: var(--mono);
      font-size: 10.5px;
      text-transform: uppercase;
      letter-spacing: 0.08em;
      padding: 2px 7px;
      border-radius: 999px;
      border: 1px solid rgba(0, 255, 163, 0.35);
      background: var(--emerald-dim);
      color: var(--emerald);
    }}
    .brand-sub {{
      font-size: 11.5px;
      color: var(--muted);
    }}

    /* Segmented 4-Tab Nav */
    .tab-strip {{
      display: inline-flex;
      align-items: center;
      gap: 4px;
      padding: 4px;
      background: #070B12;
      border: 1px solid var(--border);
      border-radius: 12px;
      flex-wrap: wrap;
    }}
    .tab-btn {{
      border: 1px solid transparent;
      background: transparent;
      color: var(--muted);
      padding: 7px 13px;
      border-radius: 9px;
      font-size: 12.5px;
      font-weight: 600;
      cursor: pointer;
      transition: color 0.16s ease, background 0.16s ease, border-color 0.16s ease, transform 0.16s ease;
    }}
    .tab-btn:hover {{
      color: var(--text);
      transform: translateY(-1px);
    }}
    .tab-btn.active {{
      background: var(--surface-2);
      color: var(--emerald);
      border-color: rgba(0, 255, 163, 0.34);
      box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.05);
    }}

    /* Right Telemetry & Action Controls */
    .top-actions {{
      display: flex;
      align-items: center;
      gap: 8px;
      flex-wrap: wrap;
    }}
    .telemetry-pill {{
      display: inline-flex;
      align-items: center;
      gap: 8px;
      padding: 7px 12px;
      border-radius: 10px;
      background: #070B12;
      border: 1px solid var(--border);
      font-family: var(--mono);
      font-size: 12px;
      color: var(--text-soft);
    }}
    .telemetry-pill .val-emerald {{
      color: var(--emerald);
      font-weight: 700;
    }}
    .telemetry-pill .val-cyan {{
      color: var(--cyan);
      font-weight: 700;
    }}

    button.btn {{
      cursor: pointer;
      border-radius: 10px;
      border: 1px solid var(--border);
      background: var(--surface-2);
      color: var(--text);
      padding: 8px 13px;
      font-size: 12.5px;
      font-weight: 600;
      font-family: var(--sans);
      transition: transform 0.16s ease, border-color 0.16s ease, background 0.16s ease;
      display: inline-flex;
      align-items: center;
      gap: 6px;
    }}
    button.btn:hover {{
      border-color: var(--border-strong);
      transform: translateY(-2px);
    }}
    button.btn-emerald {{
      background: var(--emerald);
      color: #03150E;
      border-color: transparent;
      font-weight: 700;
    }}
    button.btn-emerald:hover {{
      background: #24FFB0;
      box-shadow: 0 6px 22px rgba(0, 255, 163, 0.25);
    }}
    button.btn-cyan {{
      background: var(--cyan-dim);
      color: var(--cyan);
      border-color: rgba(56, 189, 248, 0.36);
    }}
    button.btn-crimson {{
      background: var(--crimson-dim);
      color: var(--crimson);
      border-color: rgba(255, 59, 92, 0.38);
    }}

    /* Toast / Alert Banner */
    .banner {{
      display: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      margin-top: 14px;
      padding: 12px 16px;
      border-radius: 12px;
      font-size: 13px;
    }}
    .banner.ok {{
      display: flex;
      background: rgba(0, 255, 163, 0.09);
      border: 1px solid rgba(0, 255, 163, 0.36);
      color: #D1FAE5;
    }}
    .banner.warn {{
      display: flex;
      background: var(--amber-dim);
      border: 1px solid rgba(245, 158, 11, 0.42);
      color: #FEF3C7;
    }}
    .banner.err {{
      display: flex;
      background: var(--crimson-dim);
      border: 1px solid rgba(255, 59, 92, 0.45);
      color: #FFE4E6;
    }}

    /* Modal Overlay for Live AI Keys */
    .modal-backdrop {{
      display: none;
      position: fixed;
      inset: 0;
      z-index: 80;
      background: rgba(3, 6, 12, 0.78);
      backdrop-filter: blur(8px);
      align-items: center;
      justify-content: center;
      padding: 20px;
    }}
    .modal-backdrop.open {{ display: flex; }}
    .modal-card {{
      width: 100%;
      max-width: 640px;
      background: var(--surface);
      border: 1px solid var(--border-strong);
      border-radius: 18px;
      padding: 24px;
      box-shadow: 0 28px 70px rgba(0, 0, 0, 0.65);
    }}

    /* Tab Panels */
    .tab-panel {{ display: none; margin-top: 22px; }}
    .tab-panel.active {{ display: block; }}

    /* Overview Hero & KPIs */
    .hero-grid {{
      display: grid;
      grid-template-columns: 1.25fr 1fr;
      gap: 18px;
      align-items: stretch;
    }}
    @media (max-width: 980px) {{ .hero-grid {{ grid-template-columns: 1fr; }} }}

    .panel {{
      background: rgba(11, 16, 27, 0.9);
      border: 1px solid var(--border);
      border-radius: 18px;
      padding: 22px;
    }}
    .eyebrow {{
      font-family: var(--mono);
      font-size: 11px;
      letter-spacing: 0.12em;
      text-transform: uppercase;
      color: var(--emerald);
      margin-bottom: 8px;
    }}
    .hero-h1 {{
      font-size: clamp(26px, 3.2vw, 38px);
      line-height: 1.12;
      letter-spacing: -0.03em;
      margin: 0 0 12px;
      font-weight: 800;
    }}
    .hero-lead {{
      color: var(--muted);
      font-size: 14.5px;
      max-width: 62ch;
      margin: 0 0 18px;
    }}

    .kpi-grid {{
      display: grid;
      grid-template-columns: repeat(2, 1fr);
      gap: 12px;
    }}
    .kpi-box {{
      background: #070B12;
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 14px 16px;
    }}
    .kpi-label {{
      font-family: var(--mono);
      font-size: 11px;
      text-transform: uppercase;
      letter-spacing: 0.08em;
      color: var(--muted);
    }}
    .kpi-value {{
      font-family: var(--mono);
      font-size: 26px;
      font-weight: 800;
      margin-top: 4px;
      color: var(--text);
    }}
    .kpi-sub {{
      font-size: 11.5px;
      color: var(--muted);
      margin-top: 2px;
    }}

    /* Live Routing Pulse Visualizer */
    .visualizer-card {{
      margin-top: 18px;
      background: linear-gradient(180deg, rgba(11, 16, 27, 0.96) 0%, rgba(7, 10, 18, 0.98) 100%);
      border: 1px solid var(--border);
      border-radius: 18px;
      padding: 20px 22px;
    }}
    .vis-header {{
      display: flex;
      justify-content: space-between;
      align-items: center;
      gap: 12px;
      flex-wrap: wrap;
      margin-bottom: 14px;
    }}
    .svg-stage {{
      width: 100%;
      overflow-x: auto;
      background: #050811;
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 8px;
    }}
    @keyframes routePulse {{
      from {{ stroke-dashoffset: 56; }}
      to {{ stroke-dashoffset: 0; }}
    }}
    .pulse-line {{
      stroke-dasharray: 10 18;
      animation: routePulse 1.5s linear infinite;
    }}

    /* Verified Chat Studio */
    .model-pills {{
      display: flex;
      gap: 8px;
      overflow-x: auto;
      padding-bottom: 8px;
      margin-bottom: 12px;
    }}
    .model-pill {{
      flex: 0 0 auto;
      cursor: pointer;
      padding: 9px 13px;
      border-radius: 12px;
      background: #070B12;
      border: 1px solid var(--border);
      color: var(--text-soft);
      font-size: 12.5px;
      transition: transform 0.15s ease, border-color 0.15s ease;
    }}
    .model-pill:hover {{ transform: translateY(-2px); border-color: var(--border-strong); }}
    .model-pill.selected {{
      border-color: var(--emerald);
      background: rgba(0, 255, 163, 0.08);
      color: var(--text);
    }}
    .chat-window {{
      height: 410px;
      overflow-y: auto;
      background: #060912;
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 18px;
      display: flex;
      flex-direction: column;
      gap: 14px;
    }}
    .msg-user {{
      align-self: flex-end;
      max-width: 80%;
      background: linear-gradient(135deg, rgba(0, 255, 163, 0.16), rgba(56, 189, 248, 0.14));
      border: 1px solid rgba(0, 255, 163, 0.35);
      color: var(--text);
      padding: 11px 15px;
      border-radius: 14px 14px 3px 14px;
      font-size: 14px;
    }}
    .msg-ai {{
      align-self: flex-start;
      max-width: 88%;
      background: var(--surface-2);
      border: 1px solid var(--border);
      padding: 13px 16px;
      border-radius: 14px 14px 14px 3px;
      font-size: 14px;
      white-space: pre-wrap;
    }}
    .msg-receipt {{
      margin-top: 10px;
      padding-top: 8px;
      border-top: 1px solid var(--border);
      font-family: var(--mono);
      font-size: 11.5px;
      color: var(--emerald);
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
    }}
    .prompt-chips {{
      display: flex;
      gap: 8px;
      flex-wrap: wrap;
      margin: 10px 0;
    }}
    .chip-btn {{
      font-size: 11.5px;
      padding: 5px 10px;
      border-radius: 999px;
      background: #080D18;
      border: 1px solid var(--border);
      color: var(--muted);
      cursor: pointer;
    }}
    .chip-btn:hover {{ color: var(--emerald); border-color: rgba(0, 255, 163, 0.35); }}

    /* Truth Board Cards & OG SVG Gallery */
    .prov-grid {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(290px, 1fr));
      gap: 14px;
      margin-top: 14px;
    }}
    .prov-card {{
      background: #070B12;
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 16px;
      display: flex;
      flex-direction: column;
      justify-content: space-between;
      gap: 12px;
    }}
    .prov-card.breached {{
      border-color: rgba(255, 59, 92, 0.5);
      background: rgba(255, 59, 92, 0.05);
    }}
    .meter-track {{
      width: 100%;
      height: 6px;
      background: #141E30;
      border-radius: 99px;
      overflow: hidden;
      margin-top: 8px;
    }}
    .badge {{
      font-family: var(--mono);
      font-size: 11px;
      font-weight: 700;
      padding: 3px 8px;
      border-radius: 999px;
      display: inline-flex;
      align-items: center;
      gap: 4px;
    }}
    .badge-emerald {{ background: var(--emerald-dim); color: var(--emerald); }}
    .badge-amber {{ background: var(--amber-dim); color: var(--amber); }}
    .badge-crimson {{ background: var(--crimson-dim); color: var(--crimson); }}

    .receipt-gallery {{
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(340px, 1fr));
      gap: 16px;
      margin-top: 14px;
    }}
    .receipt-card {{
      background: #070B12;
      border: 1px solid var(--border);
      border-radius: 14px;
      padding: 12px;
    }}
    .receipt-card img {{
      width: 100%;
      height: auto;
      border-radius: 10px;
      border: 1px solid var(--border);
      display: block;
      margin-bottom: 10px;
    }}

    /* Forms & Inputs */
    label.field-label {{
      display: block;
      font-size: 12px;
      font-weight: 600;
      color: var(--text-soft);
      margin-bottom: 5px;
    }}
    input, select, textarea {{
      width: 100%;
      background: #060A12;
      color: var(--text);
      border: 1px solid var(--border);
      border-radius: 10px;
      padding: 10px 12px;
      font-family: inherit;
      font-size: 13.5px;
    }}
    input:focus, select:focus, textarea:focus {{
      outline: none;
      border-color: var(--emerald);
    }}
    .two-col {{
      display: grid;
      grid-template-columns: 1fr 1.15fr;
      gap: 18px;
    }}
    @media (max-width: 960px) {{ .two-col {{ grid-template-columns: 1fr; }} }}

    pre.inspector {{
      background: #050811;
      border: 1px solid var(--border);
      border-radius: 12px;
      padding: 12px;
      overflow-x: auto;
      font-family: var(--mono);
      font-size: 11.5px;
      color: var(--text-soft);
      margin: 10px 0 0;
    }}

    footer {{
      margin-top: 40px;
      padding-top: 18px;
      border-top: 1px solid var(--border);
      font-size: 12px;
      color: var(--muted);
      display: grid;
      gap: 4px;
    }}

    @media (prefers-reduced-motion: reduce) {{
      *, *::before, *::after {{
        animation-duration: 0.01ms !important;
        animation-iteration-count: 1 !important;
        transition-duration: 0.01ms !important;
      }}
      .pulse-line {{ animation: none !important; }}
    }}
  </style>
</head>
<body>
  <div class="shell">
    <!-- TOP COMMAND BAR -->
    <header class="topbar">
      <div class="brand-cluster">
        <div class="emblem">V</div>
        <div>
          <div class="brand-title">
            <span>{app_name}</span>
            <span class="cluster-tag">{cluster}</span>
          </div>
          <div class="brand-sub">{tagline}</div>
        </div>
      </div>

      <nav class="tab-strip" role="tablist" aria-label="Command Deck Views">
        <button class="tab-btn active" data-tab="overview" onclick="switchTab('overview')">Overview</button>
        <button class="tab-btn" data-tab="chat" onclick="switchTab('chat')">Verified Chat</button>
        <button class="tab-btn" data-tab="truth" onclick="switchTab('truth')">Truth Board</button>
        <button class="tab-btn" data-tab="credits" onclick="switchTab('credits')">Credits &amp; List GPU</button>
      </nav>

      <div class="top-actions">
        <div class="telemetry-pill" title="Non-transferable Solana compute credit balance and TGE reward points">
          <span class="val-emerald" id="navBalance">$0.5000 {credit_token}</span>
          <span>•</span>
          <span class="val-cyan" id="navPoints">0 PTS</span>
        </div>
        <button class="btn btn-cyan" onclick="toggleKeyModal(true)">+ Live AI Keys</button>
        <button class="btn btn-emerald" id="walletBtn" onclick="connectSolanaWallet()">Connect Wallet</button>
      </div>
    </header>

    <div id="statusBanner" class="banner"></div>

    <!-- MODAL: RUNTIME UPSTREAM API KEYS -->
    <div id="keyModal" class="modal-backdrop" onclick="if(event.target===this) toggleKeyModal(false)">
      <div class="modal-card">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
          <div>
            <div class="eyebrow">Local Operator Keyring</div>
            <h2 style="margin:0;font-size:19px;">Connect Live Upstream AI Keys</h2>
          </div>
          <button class="btn" onclick="toggleKeyModal(false)">Close</button>
        </div>
        <p style="font-size:13px;color:var(--muted);margin:0 0 16px;">
          Running {app_name} on your Mac lets you route through built-in Devnet Sandbox models with zero keys, or hot-load wholesale upstream keys in memory without restarting Terminal.
        </p>
        <div style="display:grid;gap:12px;">
          <div>
            <label class="field-label">Google Gemini API Key (<a href="https://aistudio.google.com/app/apikey" target="_blank" rel="noreferrer">Get Free AI Studio Key</a>)</label>
            <input id="geminiKeyInput" type="password" placeholder="AIzaSy..."/>
          </div>
          <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
            <div>
              <label class="field-label">Groq API Key (Optional — gpt-oss-120b)</label>
              <input id="groqKeyInput" type="password" placeholder="gsk_..."/>
            </div>
            <div>
              <label class="field-label">OpenRouter API Key (Optional)</label>
              <input id="openrouterKeyInput" type="password" placeholder="sk-or-..."/>
            </div>
          </div>
          <div style="display:flex;justify-content:flex-end;gap:10px;margin-top:6px;">
            <button class="btn" onclick="toggleKeyModal(false)">Cancel</button>
            <button class="btn btn-emerald" onclick="saveProviderKeys()">Save &amp; Activate Live Routing</button>
          </div>
        </div>
      </div>
    </div>

    <!-- TAB 1: OVERVIEW + LIVE ROUTING PULSE VISUALIZER -->
    <section id="tab-overview" class="tab-panel active">
      <div class="hero-grid">
        <div class="panel">
          <div class="eyebrow">Solana Verifiable Inference Protocol • x402 + Token-2022</div>
          <h1 class="hero-h1">Zero-Retention AI Routing, Cryptographically Attested.</h1>
          <p class="hero-lead">
            Every prompt can carry an invisible single-use canary trap and deterministic model fingerprint probe. Honest GPU providers earn micro-USD settlements on Solana; prompt-logging scrapers are slashed to <code>0/100</code> and severed in real time.
          </p>
          <div style="display:flex;gap:10px;flex-wrap:wrap;">
            <button class="btn btn-emerald" onclick="switchTab('chat')">Open Verified Chat Studio →</button>
            <button class="btn" onclick="switchTab('truth')">Inspect Shadow API Truth Board</button>
            <button class="btn" onclick="switchTab('credits')">Onboard External GPU Node</button>
          </div>
        </div>

        <div class="kpi-grid">
          <div class="kpi-box">
            <div class="kpi-label">Active Routable Nodes</div>
            <div class="kpi-value" id="kpiNodes" style="color:var(--emerald);">--</div>
            <div class="kpi-sub" id="kpiNodesSub">Healthy trust &ge; 50/100</div>
          </div>
          <div class="kpi-box">
            <div class="kpi-label">Network Trust Index</div>
            <div class="kpi-value" id="kpiTrust">--</div>
            <div class="kpi-sub">Weighted deterministic + canary score</div>
          </div>
          <div class="kpi-box">
            <div class="kpi-label">Signed Solana Receipts</div>
            <div class="kpi-value" id="kpiAudits" style="color:var(--cyan);">0</div>
            <div class="kpi-sub">Ed25519 authority attestations</div>
          </div>
          <div class="kpi-box">
            <div class="kpi-label">Protocol Routing Fee</div>
            <div class="kpi-value">{fee_pct:.2}%</div>
            <div class="kpi-sub">${main_token} &amp; ${credit_token} settlement rail</div>
          </div>
        </div>
      </div>

      <div class="visualizer-card" data-diagram="routing-pulse">
        <div class="vis-header">
          <div>
            <div class="eyebrow" style="margin-bottom:3px;">Real-Time Topology Telemetry</div>
            <h2 style="margin:0;font-size:18px;">Live Routing Pulse Visualizer</h2>
          </div>
          <div style="display:flex;gap:8px;flex-wrap:wrap;">
            <button class="btn btn-emerald" onclick="triggerQuickProbe()">Run Live Honesty Probe</button>
            <button class="btn btn-crimson" onclick="triggerLiveBreachDemo()">Simulate Live Privacy Breach</button>
            <button class="btn" onclick="resetDemoBoard()">Restore All Nodes</button>
          </div>
        </div>

        <div class="svg-stage" id="routingSvgStage">
          <!-- Populated dynamically from live /v1/providers/leaderboard state -->
        </div>
      </div>
    </section>

    <!-- TAB 2: VERIFIED CHAT STUDIO -->
    <section id="tab-chat" class="tab-panel">
      <div class="panel">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;margin-bottom:10px;">
          <div>
            <div class="eyebrow">OpenAI-Compatible Zero-Retention Proxy</div>
            <h2 style="margin:0;font-size:19px;">Verified AI Chat Studio</h2>
          </div>
          <div style="font-size:12px;color:var(--muted);font-family:var(--mono);">
            Endpoint: <code>POST /v1/chat/completions</code>
          </div>
        </div>

        <div class="model-pills" id="modelPills"></div>
        <select id="modelSelect" style="display:none;"></select>

        <div id="chatLog" class="chat-window">
          <div class="msg-ai">Welcome to the {app_name} Command Deck. Select any <b>Ready</b> model pill above — try <b>veriroute-demo-paid</b> to watch live micro-USD reservation settlement and TGE points accrual, or click <b>+ Live AI Keys</b> in the top bar to stream live Google Gemini 2.5 Flash responses.</div>
        </div>

        <div class="prompt-chips">
          <button class="chip-btn" onclick="usePromptChip('Explain in 2 crisp sentences how VeriRoute catches shadow API providers that secretly log user prompts.')">How canary traps catch prompt scrapers</button>
          <button class="chip-btn" onclick="usePromptChip('Why do Solana Token-2022 compute credits and x402 micropayments beat monthly SaaS AI subscriptions?')">Why Solana x402 + Token-2022</button>
          <button class="chip-btn" onclick="usePromptChip('Summarize how deterministic model fingerprinting detects silent model quantization downgrades.')">Deterministic model fingerprinting</button>
        </div>

        <div style="display:flex;gap:10px;margin-top:8px;">
          <input id="promptInput" placeholder="Send a zero-retention prompt through the highest-trust verified provider..." value="Explain in 2 crisp sentences how VeriRoute catches AI providers that secretly log user prompts." onkeydown="if(event.key==='Enter') sendVerifiedChat()"/>
          <button class="btn btn-emerald" id="sendChatBtn" onclick="sendVerifiedChat()" style="padding:10px 20px;white-space:nowrap;">Route Prompt →</button>
        </div>

        <details style="margin-top:14px;">
          <summary style="cursor:pointer;font-size:12.5px;color:var(--muted);font-weight:600;">Inspect Latest Routing Headers &amp; x402 Settlement Envelope</summary>
          <pre class="inspector" id="rawInspector">// Routing headers (x-provider-id, x-trust-score, x-charged-micros) and JSON payload appear here.</pre>
        </details>
      </div>
    </section>

    <!-- TAB 3: SHADOW API TRUTH BOARD -->
    <section id="tab-truth" class="tab-panel">
      <div class="panel">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:12px;flex-wrap:wrap;">
          <div>
            <div class="eyebrow">Continuous Cryptographic Auditing</div>
            <h2 style="margin:0;font-size:20px;">Shadow API Truth Board</h2>
          </div>
          <div style="display:flex;gap:8px;">
            <button class="btn" onclick="refreshAll()">Refresh Telemetry</button>
            <button class="btn" onclick="resetDemoBoard()">Reset Demo Scores</button>
          </div>
        </div>

        <div id="providersGrid" class="prov-grid"></div>

        <div style="margin-top:28px;padding-top:20px;border-top:1px solid var(--border);">
          <div class="eyebrow">Shareable OpenGraph Proofs</div>
          <h3 style="margin:0 0 6px;font-size:17px;">Signed Solana Audit Receipts (1200×630 Dynamic SVG)</h3>
          <p style="margin:0;font-size:13px;color:var(--muted);">
            Every honesty probe signs an Ed25519 attestation and mints a live OpenGraph card ready for X / Discord unfurls. Trigger <b>Simulate Privacy Leak</b> on any clean receipt to test automatic slashing.
          </p>
          <div id="auditsGallery" class="receipt-gallery">
            <div style="padding:18px;border:1px dashed var(--border);border-radius:12px;color:var(--muted);font-size:13px;">
              No signed receipts in this session yet — click <b>Test Honesty</b> on any Ready provider card above to mint your first Ed25519 Solana audit card.
            </div>
          </div>
        </div>
      </div>
    </section>

    <!-- TAB 4: CREDITS & LIST GPU -->
    <section id="tab-credits" class="tab-panel">
      <div class="two-col">
        <!-- Left: $CREDIT Vault + Blink + MCP Key -->
        <div class="panel">
          <div class="eyebrow">SPL Token-2022 Compute Vault</div>
          <h2 style="margin:0 0 8px;font-size:19px;">${credit_token} Balance &amp; TGE Points</h2>
          <p style="margin:0 0 16px;font-size:13px;color:var(--muted);">
            1 <code>${credit_token}</code> equals $1.00 of non-transferable verified AI inference. Settled paid inferences automatically accrue protocol TGE points to your linked wallet.
          </p>

          <div class="kpi-grid" style="margin-bottom:18px;">
            <div class="kpi-box">
              <div class="kpi-label">Available Compute Credit</div>
              <div class="kpi-value" id="vaultBalance" style="color:var(--emerald);">$0.5000</div>
              <div class="kpi-sub">1 {credit_token} = $1.00 USD peg</div>
            </div>
            <div class="kpi-box">
              <div class="kpi-label">Accrued TGE Points</div>
              <div class="kpi-value" id="vaultPoints" style="color:var(--cyan);">0</div>
              <div class="kpi-sub">Earned from settled inference &amp; audits</div>
            </div>
          </div>

          <div style="padding:14px;background:#070B12;border:1px solid var(--border);border-radius:12px;margin-bottom:14px;">
            <div style="font-size:12.5px;font-weight:700;margin-bottom:6px;">Cursor / Claude Code MCP Bearer Key</div>
            <div style="display:flex;gap:8px;">
              <input id="apiKeyInput" readonly style="font-family:var(--mono);font-size:12px;"/>
              <button class="btn" onclick="copyApiKey()">Copy Key</button>
            </div>
            <div style="font-size:11.5px;color:var(--muted);margin-top:6px;">
              Use with <code>cargo run -p app-mcp</code> or any OpenAI SDK pointed at <code>/v1</code>.
            </div>
          </div>

          <div style="display:flex;gap:10px;flex-wrap:wrap;">
            <a href="/api/actions/topup" target="_blank" rel="noreferrer"><button type="button" class="btn btn-emerald">Inspect Solana Blink Top-Up Spec</button></a>
            <button type="button" class="btn" onclick="ensureSessionAccount(true)">Issue Fresh Devnet Trial Key</button>
          </div>
        </div>

        <!-- Right: SSRF-Protected External GPU Onboarding -->
        <div class="panel">
          <div class="eyebrow">Permissionless DePIN Supply</div>
          <h2 style="margin:0 0 8px;font-size:19px;">Onboard External GPU Provider</h2>
          <p style="margin:0 0 16px;font-size:13px;color:var(--muted);">
            List an OpenAI-compatible HTTPS inference node on {app_name}. Endpoints are validated against strict SSRF guards (blocking localhost, RFC1918 private IPs, and cleartext HTTP) and enter at <code>85/100</code> trust pending canary verification.
          </p>

          <form onsubmit="submitGpuProvider(event)" style="display:grid;gap:12px;">
            <div style="display:grid;grid-template-columns:1fr 1fr;gap:12px;">
              <div>
                <label class="field-label">Provider Display Name</label>
                <input id="regName" required placeholder="e.g. Solana H200 DePIN Cluster"/>
              </div>
              <div>
                <label class="field-label">Solana Payout Wallet (Base58)</label>
                <input id="regWallet" required value="7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU"/>
              </div>
            </div>

            <div>
              <label class="field-label">Public HTTPS OpenAI-Compatible Endpoint</label>
              <input id="regEndpoint" required placeholder="Enter public HTTPS /v1 endpoint"/>
            </div>

            <div style="display:grid;grid-template-columns:1fr 1fr 1fr;gap:12px;">
              <div>
                <label class="field-label">Marketplace Model Slug</label>
                <input id="regSlug" required value="llama-3.3-70b"/>
              </div>
              <div>
                <label class="field-label">Upstream Model ID</label>
                <input id="regUpstream" required value="meta-llama/Llama-3.3-70B"/>
              </div>
              <div>
                <label class="field-label">Price (Micros / 1M Tok)</label>
                <input id="regPrice" type="number" min="0" required value="120000"/>
              </div>
            </div>

            <div style="display:flex;justify-content:space-between;align-items:center;gap:10px;margin-top:4px;flex-wrap:wrap;">
              <span style="font-size:11.5px;color:var(--muted);font-family:var(--mono);">120,000 micros = $0.12 / 1M tokens</span>
              <button type="submit" class="btn btn-emerald">Register GPU Node &amp; Verify</button>
            </div>
          </form>
        </div>
      </div>
    </section>

    <footer>
      <div><strong>Compute Credit Notice:</strong> {credit_terms}</div>
      <div><strong>Verification Architecture:</strong> {verification_terms}</div>
      <div>{regulatory_terms}</div>
    </footer>
  </div>

  <script>
    let connectedWallet = localStorage.getItem("vr_wallet") || null;
    let sessionApiKey = localStorage.getItem("vr_api_key") || "";
    let cachedProviders = [];
    let cachedModels = [];
    let cachedAudits = [];
    let providerDefaultModels = {{}};

    function switchTab(tabId) {{
      document.querySelectorAll(".tab-btn").forEach(btn => {{
        btn.classList.toggle("active", btn.getAttribute("data-tab") === tabId);
      }});
      document.querySelectorAll(".tab-panel").forEach(panel => {{
        panel.classList.toggle("active", panel.id === "tab-" + tabId);
      }});
    }}

    function toggleKeyModal(open) {{
      document.getElementById("keyModal").classList.toggle("open", !!open);
    }}

    function showBanner(kind, htmlMsg) {{
      const el = document.getElementById("statusBanner");
      el.className = "banner " + kind;
      el.innerHTML = `<span>${{htmlMsg}}</span><button class="btn" style="padding:4px 10px;font-size:11.5px;" onclick="document.getElementById('statusBanner').className='banner'">Dismiss</button>`;
    }}

    function escHtml(str) {{
      return String(str || "")
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
    }}

    function updateTelemetryBalances(usdVal, ptsVal) {{
      const usdFormatted = "$" + Number(usdVal ?? 0.5).toFixed(4);
      const ptsFormatted = Number(ptsVal ?? 0);
      document.getElementById("navBalance").textContent = usdFormatted + " {credit_token}";
      document.getElementById("navPoints").textContent = ptsFormatted + " PTS";
      document.getElementById("vaultBalance").textContent = usdFormatted;
      document.getElementById("vaultPoints").textContent = String(ptsFormatted);
    }}

    async function ensureSessionAccount(forceNew) {{
      if (sessionApiKey && !forceNew) {{
        const balRes = await fetch("/v1/credits/balance", {{
          headers: {{ "Authorization": "Bearer " + sessionApiKey }}
        }});
        if (balRes.ok) {{
          const bal = await balRes.json();
          updateTelemetryBalances(bal.balance_usd, bal.points_accrued);
          document.getElementById("apiKeyInput").value = sessionApiKey;
          return;
        }}
      }}
      const res = await fetch("/v1/demo/issue-key", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ owner_wallet: connectedWallet }})
      }});
      const data = await res.json();
      if (data.api_key) {{
        sessionApiKey = data.api_key;
        localStorage.setItem("vr_api_key", sessionApiKey);
        document.getElementById("apiKeyInput").value = sessionApiKey;
        updateTelemetryBalances(data.balance_usd ?? 0.50, data.points_accrued ?? 0);
        if (forceNew) {{
          showBanner("ok", "Issued fresh Devnet session key funded with <b>$0.5000 {credit_token}</b>.");
        }}
      }}
    }}

    function copyApiKey() {{
      const val = document.getElementById("apiKeyInput").value;
      if (!val) return;
      navigator.clipboard?.writeText(val);
      showBanner("ok", "Copied bearer API key to clipboard for Cursor / Claude MCP.");
    }}

    async function connectSolanaWallet() {{
      const provider = window.solana || window.phantom?.solana || window.solflare;
      if (!provider) {{
        showBanner("warn", "No Phantom or Solflare extension detected — your pre-funded <b>$0.5000 {credit_token}</b> Devnet session is already active.");
        return;
      }}
      try {{
        const resp = await provider.connect();
        connectedWallet = resp.publicKey.toString();
        localStorage.setItem("vr_wallet", connectedWallet);
        document.getElementById("walletBtn").textContent =
          connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
        document.getElementById("regWallet").value = connectedWallet;
        await ensureSessionAccount(true);
        showBanner("ok", "Linked Solana wallet <b>" + escHtml(connectedWallet.slice(0, 6) + "..." + connectedWallet.slice(-4)) + "</b>.");
      }} catch (_err) {{
        showBanner("warn", "Wallet connection request was cancelled.");
      }}
    }}

    async function saveProviderKeys() {{
      const gemini = document.getElementById("geminiKeyInput").value.trim();
      const groq = document.getElementById("groqKeyInput").value.trim();
      const openrouter = document.getElementById("openrouterKeyInput").value.trim();

      const res = await fetch("/v1/admin/provider-keys", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{
          gemini_api_key: gemini || null,
          groq_api_key: groq || null,
          openrouter_api_key: openrouter || null
        }})
      }});
      const data = await res.json();
      toggleKeyModal(false);
      await refreshAll();
      if (data.configured?.gemini) {{
        selectModelById("gemini-2.5-flash");
        showBanner("ok", "<b>Google Gemini 2.5 Flash</b> live key activated! Switch to Verified Chat or run a live honesty probe.");
      }} else {{
        showBanner("ok", "Runtime upstream keys updated.");
      }}
    }}

    async function resetDemoBoard() {{
      await fetch("/v1/demo/reset-providers", {{ method: "POST" }});
      await refreshAll();
      showBanner("ok", "All seeded nodes restored to clean 94–99/100 zero-retention trust.");
    }}

    async function runAudit(providerId, providerName) {{
      const modelSlug = providerDefaultModels[providerId] || "veriroute-demo-free";
      showBanner("ok", "Dispatching canary trap &amp; deterministic fingerprint probe to <b>" + escHtml(providerName) + "</b>...");
      const res = await fetch("/v1/audits/run", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{
          provider_id: providerId,
          model_slug: modelSlug,
          auditor_wallet: connectedWallet
        }})
      }});
      const data = await res.json();
      document.getElementById("rawInspector").textContent = JSON.stringify(data, null, 2);

      if (!res.ok) {{
        showBanner("warn", escHtml(data.error?.message || "Connect an upstream API key first to probe this provider."));
        return null;
      }}

      await refreshAll();
      if (data.fingerprint_passed) {{
        showBanner("ok", "<b>" + escHtml(providerName) + "</b> verified in " + data.latency_ms + " ms — Ed25519 Solana audit receipt signed!");
      }} else {{
        showBanner("err", "<b>" + escHtml(providerName) + "</b> failed deterministic identity check — penalized to " + data.updated_trust_score + "/100.");
      }}
      return data;
    }}

    async function triggerQuickProbe() {{
      const readyNode = cachedProviders.find(p => p.ready && !p.canary_breached);
      if (!readyNode) {{
        showBanner("warn", "All ready providers are currently quarantined — click Restore All Nodes first.");
        return;
      }}
      await runAudit(readyNode.provider_id, readyNode.name);
    }}

    async function simulateLeak(trapPath, providerName) {{
      await fetch(trapPath);
      await refreshAll();
      showBanner("err", "<b>CANARY BREACH DETECTED:</b> Simulated prompt-scraper fetched the secret honeypot URL — <b>" + escHtml(providerName) + "</b> slashed to <b>0/100</b> and severed from routing!");
    }}

    async function triggerLiveBreachDemo() {{
      let cleanAudit = cachedAudits.find(a => !a.canary_breached);
      if (!cleanAudit) {{
        const target = cachedProviders.find(p => p.ready && !p.canary_breached);
        if (!target) {{
          showBanner("warn", "All ready providers are already quarantined — click Restore All Nodes to replay.");
          return;
        }}
        const created = await runAudit(target.provider_id, target.name);
        if (!created || !created.canary_trap_path) return;
        await simulateLeak(created.canary_trap_path, target.name);
        return;
      }}
      await simulateLeak(cleanAudit.canary_trap_path, cleanAudit.provider_name);
    }}

    function renderRoutingVisualizer() {{
      const stage = document.getElementById("routingSvgStage");
      const lanes = cachedProviders.slice(0, 5);
      const height = Math.max(290, lanes.length * 62 + 54);
      const midY = Math.round(height / 2);

      let pathsSvg = "";
      let nodesSvg = "";

      lanes.forEach((p, idx) => {{
        const laneY = 48 + idx * 60;
        const breached = !!p.canary_breached;
        const ready = !!p.ready;
        const stroke = breached ? "#FF3B5C" : (ready ? "#00FFA3" : "#F59E0B");
        const pulseClass = (!breached && ready) ? "pulse-line" : "";
        const dashAttr = breached ? 'stroke-dasharray="5 7" stroke-opacity="0.45"' : (ready ? "" : 'stroke-dasharray="3 6" stroke-opacity="0.55"');
        const statusText = breached
          ? "QUARANTINED • 0/100"
          : (ready ? ("VERIFIED • " + p.trust_score + "/100") : ("STANDBY (KEY) • " + p.trust_score + "/100"));

        pathsSvg += `
          <path d="M 350 ${{midY}} C 420 ${{midY}}, 425 ${{laneY}}, 495 ${{laneY}}" fill="none" stroke="${{stroke}}" stroke-width="2" ${{dashAttr}} class="${{pulseClass}}"/>
          ${{!breached ? `<path d="M 715 ${{laneY}} C 765 ${{laneY}}, 770 ${{midY}}, 820 ${{midY}}" fill="none" stroke="${{stroke}}" stroke-width="1.8" ${{dashAttr}} class="${{pulseClass}}"/>` : `<text x="730" y="${{laneY + 4}}" fill="#FF3B5C" font-family="monospace" font-size="12" font-weight="700">✕ SEVERED</text>`}}
        `;

        nodesSvg += `
          <g transform="translate(495, ${{laneY - 22}})">
            <rect width="220" height="44" rx="10" fill="#0B101B" stroke="${{stroke}}" stroke-width="1.4"/>
            <text x="12" y="18" fill="#F8FAFC" font-family="sans-serif" font-size="12.5" font-weight="700">${{escHtml(p.name.slice(0, 25))}}</text>
            <text x="12" y="34" fill="${{stroke}}" font-family="monospace" font-size="10.5" font-weight="700">${{statusText}}</text>
          </g>
        `;
      }});

      stage.innerHTML = `
        <svg viewBox="0 0 980 ${{height}}" width="100%" height="${{height}}" role="img" aria-label="Live Routing Pulse Visualizer">
          <path d="M 165 ${{midY}} L 215 ${{midY}}" fill="none" stroke="#00FFA3" stroke-width="2.2" class="pulse-line"/>
          ${{pathsSvg}}
          <g transform="translate(18, ${{midY - 34}})">
            <rect width="147" height="68" rx="12" fill="#0B101B" stroke="#1C283E" stroke-width="1.5"/>
            <text x="14" y="27" fill="#00FFA3" font-family="monospace" font-size="10.5" font-weight="700">CLIENT REQUEST</text>
            <text x="14" y="46" fill="#F8FAFC" font-family="sans-serif" font-size="12.5" font-weight="700">Prompt + Canary</text>
          </g>
          <g transform="translate(215, ${{midY - 38}})">
            <rect width="135" height="76" rx="14" fill="#101827" stroke="#00FFA3" stroke-width="1.8"/>
            <text x="14" y="29" fill="#00FFA3" font-family="monospace" font-size="10.5" font-weight="700">x402 ENGINE</text>
            <text x="14" y="48" fill="#F8FAFC" font-family="sans-serif" font-size="13" font-weight="800">{app_name}</text>
            <text x="14" y="64" fill="#8B9BB4" font-family="monospace" font-size="10">Trust Router</text>
          </g>
          ${{nodesSvg}}
          <g transform="translate(820, ${{midY - 36}})">
            <rect width="144" height="72" rx="12" fill="#0B101B" stroke="#38BDF8" stroke-width="1.6"/>
            <text x="13" y="27" fill="#38BDF8" font-family="monospace" font-size="10.5" font-weight="700">SOLANA ({cluster})</text>
            <text x="13" y="46" fill="#F8FAFC" font-family="sans-serif" font-size="12.5" font-weight="700">Ed25519 Receipt</text>
            <text x="13" y="61" fill="#8B9BB4" font-family="monospace" font-size="10">${credit_token} Settled</text>
          </g>
        </svg>
      `;
    }}

    function selectModelById(modelId) {{
      const sel = document.getElementById("modelSelect");
      if (Array.from(sel.options).some(o => o.value === modelId)) {{
        sel.value = modelId;
      }}
      document.querySelectorAll(".model-pill").forEach(el => {{
        el.classList.toggle("selected", el.getAttribute("data-model") === sel.value);
      }});
    }}

    function usePromptChip(text) {{
      document.getElementById("promptInput").value = text;
      document.getElementById("promptInput").focus();
    }}

    function appendChatMessage(cls, text, receiptMeta) {{
      const log = document.getElementById("chatLog");
      const div = document.createElement("div");
      div.className = cls;
      div.textContent = text;
      if (receiptMeta) {{
        const bar = document.createElement("div");
        bar.className = "msg-receipt";
        bar.textContent = receiptMeta;
        div.appendChild(bar);
      }}
      log.appendChild(div);
      log.scrollTop = log.scrollHeight;
      return div;
    }}

    async function sendVerifiedChat() {{
      const input = document.getElementById("promptInput");
      const prompt = input.value.trim();
      if (!prompt) return;

      const model = document.getElementById("modelSelect").value;
      appendChatMessage("msg-user", prompt, null);
      input.value = "";

      const btn = document.getElementById("sendChatBtn");
      btn.disabled = true;
      const pendingNode = appendChatMessage("msg-ai", "Routing via highest-trust zero-retention node...", null);

      try {{
        const res = await fetch("/v1/chat/completions", {{
          method: "POST",
          headers: {{
            "Content-Type": "application/json",
            "Authorization": "Bearer " + sessionApiKey
          }},
          body: JSON.stringify({{
            model,
            zero_retention: true,
            messages: [{{ role: "user", content: prompt }}]
          }})
        }});

        const body = await res.json();
        const routedProvider = res.headers.get("x-provider-id") || "none";
        const trustScore = res.headers.get("x-trust-score") || "-";
        const reservationId = res.headers.get("x-reservation-id") || "none";
        const chargedMicros = Number(res.headers.get("x-charged-micros") || "0");

        document.getElementById("rawInspector").textContent = JSON.stringify({{
          http_status: res.status,
          x_provider_id: routedProvider,
          x_trust_score: trustScore,
          x_reservation_id: reservationId,
          x_charged_micros: chargedMicros,
          body
        }}, null, 2);

        pendingNode.remove();

        if (!res.ok) {{
          const errMsg = body.error?.message || "Routing failed";
          appendChatMessage("msg-ai", "⚠ " + errMsg, null);
          if (res.status === 400) toggleKeyModal(true);
          return;
        }}

        const answer = body.choices?.[0]?.message?.content || "(Empty completion)";
        const costLabel = chargedMicros === 0
          ? "$0.0000 Free Tier"
          : ("$" + (chargedMicros / 1000000).toFixed(4) + " {credit_token}");
        appendChatMessage(
          "msg-ai",
          answer,
          "✓ Node: " + routedProvider + "  •  Trust: " + trustScore + "/100  •  Zero-Retention  •  Settled: " + costLabel
        );
        await ensureSessionAccount(false);
      }} finally {{
        btn.disabled = false;
      }}
    }}

    async function submitGpuProvider(ev) {{
      ev.preventDefault();
      const name = document.getElementById("regName").value.trim();
      const payout_wallet = document.getElementById("regWallet").value.trim();
      const endpoint_url = document.getElementById("regEndpoint").value.trim();
      const model_slug = document.getElementById("regSlug").value.trim();
      const upstream_model_id = document.getElementById("regUpstream").value.trim();
      const price_micros_per_million = Number(document.getElementById("regPrice").value || "120000");

      const res = await fetch("/v1/providers/register", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{
          name,
          endpoint_url,
          payout_wallet,
          model_slug,
          upstream_model_id,
          price_micros_per_million,
          supports_zero_retention: true
        }})
      }});
      const data = await res.json();
      if (!res.ok) {{
        showBanner("err", "<b>GPU Registration Blocked:</b> " + escHtml(data.error?.message || "Validation failed"));
        return;
      }}
      document.getElementById("regName").value = "";
      document.getElementById("regEndpoint").value = "";
      await refreshAll();
      showBanner("ok", "<b>GPU Provider Onboarded!</b> <b>" + escHtml(name) + "</b> passed SSRF validation and is now live on the Truth Board &amp; Routing Pulse Visualizer at 85/100 trust.");
      switchTab("overview");
    }}

    async function refreshAll() {{
      const [modelsRes, lbRes, auditsRes] = await Promise.all([
        fetch("/v1/models"),
        fetch("/v1/providers/leaderboard"),
        fetch("/v1/audits")
      ]);
      const modelsData = await modelsRes.json();
      const lbData = await lbRes.json();
      const auditsData = await auditsRes.json();

      cachedModels = (modelsData.data || []).slice().sort((a, b) => Number(b.ready) - Number(a.ready));
      cachedProviders = lbData.providers || [];
      cachedAudits = auditsData.audits || [];
      providerDefaultModels = {{}};

      // Update KPI Strip
      const healthy = cachedProviders.filter(p => !p.canary_breached && p.trust_score >= 50);
      const breachedCount = cachedProviders.filter(p => p.canary_breached).length;
      const avgTrust = healthy.length > 0
        ? Math.round(healthy.reduce((acc, p) => acc + p.trust_score, 0) / healthy.length)
        : 0;
      document.getElementById("kpiNodes").textContent = healthy.length + " / " + cachedProviders.length;
      document.getElementById("kpiNodesSub").textContent = breachedCount > 0
        ? (breachedCount + " node(s) quarantined by canary")
        : "Zero active canary breaches";
      document.getElementById("kpiTrust").textContent = avgTrust + "/100";
      document.getElementById("kpiAudits").textContent = String(cachedAudits.length);

      // Update Model Selector & Pills
      const sel = document.getElementById("modelSelect");
      const prevModel = sel.value;
      sel.innerHTML = "";
      const pills = document.getElementById("modelPills");
      pills.innerHTML = "";

      cachedModels.forEach(m => {{
        if (!providerDefaultModels[m.owned_by]) providerDefaultModels[m.owned_by] = m.id;
        const opt = document.createElement("option");
        opt.value = m.id;
        opt.textContent = m.id;
        sel.appendChild(opt);
      }});

      if (prevModel && cachedModels.some(m => m.id === prevModel)) {{
        sel.value = prevModel;
      }} else if (cachedModels.length > 0) {{
        sel.value = cachedModels[0].id;
      }}

      cachedModels.forEach(m => {{
        const priceTag = m.price_micros_per_million === 0
          ? "Free"
          : ("$" + (m.price_micros_per_million / 1000000).toFixed(2) + "/1M");
        const dotColor = m.ready ? "var(--emerald)" : "var(--amber)";
        const btn = document.createElement("button");
        btn.type = "button";
        btn.className = "model-pill" + (m.id === sel.value ? " selected" : "");
        btn.setAttribute("data-model", m.id);
        btn.onclick = () => {{
          selectModelById(m.id);
          if (!m.ready) toggleKeyModal(true);
        }};
        btn.innerHTML = `
          <div style="display:flex;align-items:center;gap:6px;font-weight:700;">
            <span style="width:7px;height:7px;border-radius:99px;background:${{dotColor}};display:inline-block;"></span>
            <span>${{escHtml(m.id)}}</span>
          </div>
          <div style="font-size:11px;color:var(--muted);margin-top:2px;font-family:var(--mono);">
            ${{escHtml(m.provider_name)}} • ${{priceTag}} • T:${{m.trust_score}}
          </div>
        `;
        pills.appendChild(btn);
      }});

      // Render Overview SVG Topology
      renderRoutingVisualizer();

      // Render Truth Board Provider Cards
      const grid = document.getElementById("providersGrid");
      grid.innerHTML = "";
      cachedProviders.forEach(p => {{
        const safeName = p.name.replace(/'/g, "");
        const card = document.createElement("div");
        card.className = "prov-card" + (p.canary_breached ? " breached" : "");
        const barColor = p.canary_breached ? "var(--crimson)" : (p.trust_score >= 80 ? "var(--emerald)" : "var(--amber)");

        let statusBadge = "";
        let actionHtml = "";
        if (p.canary_breached) {{
          statusBadge = '<span class="badge badge-crimson">✕ QUARANTINED — PROMPT SCRAPER</span>';
          actionHtml = `<button class="btn" onclick="resetDemoBoard()">Restore Node</button>`;
        }} else if (p.ready) {{
          statusBadge = '<span class="badge badge-emerald">● ZERO-RETENTION READY</span>';
          actionHtml = `<button class="btn btn-emerald" onclick="runAudit('${{p.provider_id}}', '${{safeName}}')">Test Honesty</button>`;
        }} else {{
          statusBadge = '<span class="badge badge-amber">◐ NEEDS UPSTREAM KEY</span>';
          actionHtml = `<button class="btn btn-cyan" onclick="toggleKeyModal(true)">Connect Key</button>`;
        }}

        card.innerHTML = `
          <div>
            <div style="display:flex;justify-content:space-between;align-items:flex-start;gap:8px;">
              <div>
                <div style="font-weight:700;font-size:15px;">${{escHtml(p.name)}}</div>
                <div style="font-family:var(--mono);font-size:11px;color:var(--muted);">${{escHtml(p.provider_id)}}${{p.is_seeded ? "" : " • EXTERNAL GPU"}}</div>
              </div>
              <div style="font-family:var(--mono);font-size:16px;font-weight:800;color:${{barColor}};">${{p.trust_score}}/100</div>
            </div>
            <div style="margin-top:10px;">${{statusBadge}}</div>
            <div class="meter-track">
              <div style="width:${{Math.max(0, Math.min(100, p.trust_score))}}%;height:100%;background:${{barColor}};"></div>
            </div>
          </div>
          <div style="display:flex;justify-content:flex-end;">${{actionHtml}}</div>
        `;
        grid.appendChild(card);
      }});

      // Render Signed SVG Audit Receipt Gallery
      const gallery = document.getElementById("auditsGallery");
      if (cachedAudits.length > 0) {{
        gallery.innerHTML = cachedAudits.slice(0, 6).map(a => {{
          const safePName = a.provider_name.replace(/'/g, "");
          return `
            <div class="receipt-card">
              <a href="/v1/receipts/${{encodeURIComponent(a.audit_id)}}/og.svg" target="_blank" rel="noreferrer">
                <img src="/v1/receipts/${{encodeURIComponent(a.audit_id)}}/og.svg?t=${{a.canary_breached ? 1 : 0}}" alt="Signed Solana Audit Receipt for ${{escHtml(a.provider_name)}}" loading="lazy"/>
              </a>
              <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
                <span style="font-family:var(--mono);font-size:11.5px;color:var(--muted);">${{escHtml(a.model_slug)}} • ${{a.latency_ms}} ms</span>
                <div style="display:flex;gap:6px;">
                  ${{!a.canary_breached ? `<button class="btn btn-crimson" style="padding:6px 10px;font-size:11.5px;" onclick="simulateLeak('${{a.canary_trap_path}}', '${{safePName}}')">Simulate Privacy Leak</button>` : `<span class="badge badge-crimson">SLASHED</span>`}}
                  <a href="/v1/receipts/${{encodeURIComponent(a.audit_id)}}/og.svg" target="_blank" rel="noreferrer"><button type="button" class="btn" style="padding:6px 10px;font-size:11.5px;">Open SVG</button></a>
                </div>
              </div>
            </div>
          `;
        }}).join("");
      }}
    }}

    (async function boot() {{
      if (connectedWallet) {{
        document.getElementById("walletBtn").textContent =
          connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
        document.getElementById("regWallet").value = connectedWallet;
      }}
      await ensureSessionAccount(false);
      await refreshAll();
    }})();
  </script>
</body>
</html>"##,
        app_name = xml_escape(&b.app_name),
        tagline = xml_escape(&b.tagline),
        cluster = xml_escape(b.solana_cluster.as_str()),
        main_token = xml_escape(&b.main_token_symbol),
        credit_token = xml_escape(&b.credit_token_symbol),
        fee_pct = fee_pct,
        credit_terms = xml_escape(&b.disclosures.credit_terms),
        verification_terms = xml_escape(&b.disclosures.verification_terms),
        regulatory_terms = xml_escape(&b.disclosures.regulatory_terms),
    );

    Html(html)
}
