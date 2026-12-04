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
        "#FF4D6D"
    } else if fp_passed {
        "#14F195"
    } else {
        "#FFB703"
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
      <stop offset="0%" stop-color="#070B14"/>
      <stop offset="100%" stop-color="#0F172A"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="630" fill="url(#bg)"/>
  <rect x="36" y="36" width="1128" height="558" rx="24" fill="#0B1120" stroke="{accent}" stroke-width="2" stroke-opacity="0.55"/>
  <text x="80" y="105" fill="#94A3B8" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="22" letter-spacing="2">{app_upper} // SOLANA AUDIT ATTESTATION ({cluster_upper})</text>
  <rect x="80" y="132" width="540" height="46" rx="10" fill="{accent}" fill-opacity="0.14" stroke="{accent}" stroke-width="1.5"/>
  <text x="102" y="162" fill="{accent}" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="21" font-weight="700">{headline_badge}</text>
  <text x="80" y="255" fill="#F8FAFC" font-family="system-ui, -apple-system, sans-serif" font-size="48" font-weight="800">{prov}</text>
  <text x="80" y="305" fill="#94A3B8" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="25">Model: {model}</text>
  <rect x="80" y="345" width="300" height="115" rx="14" fill="#111827" stroke="#1E293B"/>
  <text x="105" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">TRUST SCORE</text>
  <text x="105" y="436" fill="{accent}" font-family="ui-monospace, monospace" font-size="44" font-weight="800">{trust_score}/100</text>
  <rect x="405" y="345" width="380" height="115" rx="14" fill="#111827" stroke="#1E293B"/>
  <text x="430" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">MODEL IDENTITY PROBE</text>
  <text x="430" y="432" fill="#F8FAFC" font-family="ui-monospace, monospace" font-size="22" font-weight="700">{fp_label}</text>
  <rect x="810" y="345" width="310" height="115" rx="14" fill="#111827" stroke="#1E293B"/>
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
    let html = format!(
        r##"<!DOCTYPE html>
<html lang="en" class="dark">
<head>
  <meta charset="utf-8"/>
  <meta name="viewport" content="width=device-width, initial-scale=1"/>
  <title>{app_name} — Verifiable AI Marketplace &amp; Shadow API Truth Board</title>
  <style>
    :root {{
      --bg: #060913;
      --panel: #0e1628;
      --panel-2: #131e35;
      --border: #1e2d4a;
      --text: #f8fafc;
      --muted: #94a3b8;
      --green: #14f195;
      --purple: #9945ff;
      --red: #ff4d6d;
      --amber: #fbbf24;
      --blue: #38bdf8;
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      background:
        radial-gradient(circle at 12% 0%, rgba(153,69,255,0.16), transparent 42%),
        radial-gradient(circle at 88% 0%, rgba(20,241,149,0.12), transparent 42%),
        var(--bg);
      color: var(--text);
      font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif;
      line-height: 1.5;
    }}
    .wrap {{ max-width: 1240px; margin: 0 auto; padding: 24px 20px 64px; }}
    header {{
      display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
      gap: 14px; padding-bottom: 18px; border-bottom: 1px solid var(--border);
    }}
    .brand {{ display: flex; align-items: center; gap: 12px; }}
    .logo-mark {{
      width: 34px; height: 34px; border-radius: 10px;
      background: linear-gradient(135deg, var(--green), var(--purple));
      display: flex; align-items: center; justify-content: center;
      color: #04120c; font-weight: 900; font-size: 17px;
      box-shadow: 0 0 20px rgba(20,241,149,0.35);
    }}
    .pill {{
      font-size: 12.5px; font-weight: 600; padding: 6px 12px; border-radius: 999px;
      border: 1px solid var(--border); background: var(--panel); color: var(--text);
      display: inline-flex; align-items: center; gap: 6px;
    }}
    .pill-balance {{
      border-color: rgba(20,241,149,0.45);
      background: rgba(20,241,149,0.10);
      color: var(--green);
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    }}
    button {{
      cursor: pointer; border-radius: 10px; border: 1px solid var(--border);
      padding: 9px 14px; font-weight: 600; font-size: 13px;
      background: var(--panel-2); color: var(--text); transition: all 0.15s ease;
    }}
    button:hover {{ border-color: var(--green); transform: translateY(-1px); }}
    button.primary {{
      background: linear-gradient(135deg, #14f195, #10b981);
      color: #04120c; border: none; font-weight: 700;
    }}
    button.secondary {{
      background: rgba(153,69,255,0.18); border-color: rgba(153,69,255,0.5); color: #e9d5ff;
    }}
    button.danger {{
      background: rgba(255,77,109,0.14); color: var(--red); border-color: rgba(255,77,109,0.4);
    }}
    .steps-bar {{
      display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin-top: 18px;
    }}
    @media (max-width: 900px) {{ .steps-bar {{ grid-template-columns: 1fr; }} }}
    .step-card {{
      background: rgba(14,22,40,0.75); border: 1px solid var(--border);
      border-radius: 12px; padding: 12px 14px; font-size: 12.5px; color: var(--muted);
    }}
    .step-card strong {{ color: var(--text); display: block; margin-bottom: 3px; font-size: 13px; }}
    .banner {{
      margin-top: 14px; padding: 12px 16px; border-radius: 12px; font-size: 13.5px;
      display: none; align-items: center; justify-content: space-between; gap: 12px;
    }}
    .banner.ok {{ display: flex; background: rgba(20,241,149,0.12); border: 1px solid rgba(20,241,149,0.4); color: #d1fae5; }}
    .banner.warn {{ display: flex; background: rgba(251,191,36,0.12); border: 1px solid rgba(251,191,36,0.45); color: #fef3c7; }}
    .banner.err {{ display: flex; background: rgba(255,77,109,0.14); border: 1px solid rgba(255,77,109,0.45); color: #ffe4e6; }}
    .drawer {{
      display: none; margin-top: 16px; background: var(--panel);
      border: 1px solid rgba(153,69,255,0.5); border-radius: 16px; padding: 18px;
    }}
    .drawer.open {{ display: block; }}
    .grid {{ display: grid; grid-template-columns: 1.05fr 1.15fr; gap: 20px; margin-top: 20px; }}
    @media (max-width: 980px) {{ .grid {{ grid-template-columns: 1fr; }} }}
    .card {{
      background: rgba(14,22,40,0.92); border: 1px solid var(--border);
      border-radius: 18px; padding: 20px; display: flex; flex-direction: column;
    }}
    h1 {{ font-size: 20px; margin: 0; }}
    h2 {{ font-size: 16.5px; margin: 0 0 6px; }}
    input, select, textarea {{
      width: 100%; background: #080d1a; color: var(--text);
      border: 1px solid var(--border); border-radius: 11px; padding: 10px 12px;
      font-family: inherit; font-size: 13.5px;
    }}
    .chat-log {{
      background: #070c18; border: 1px solid var(--border); border-radius: 14px;
      padding: 14px; height: 340px; overflow-y: auto; margin: 12px 0;
      display: flex; flex-direction: column; gap: 12px;
    }}
    .bubble-user {{
      align-self: flex-end; max-width: 84%;
      background: linear-gradient(135deg, rgba(153,69,255,0.28), rgba(56,189,248,0.22));
      border: 1px solid rgba(153,69,255,0.45);
      padding: 10px 14px; border-radius: 14px 14px 4px 14px; font-size: 13.5px;
    }}
    .bubble-ai {{
      align-self: flex-start; max-width: 90%;
      background: var(--panel-2); border: 1px solid var(--border);
      padding: 12px 14px; border-radius: 14px 14px 14px 4px; font-size: 13.5px;
      white-space: pre-wrap;
    }}
    .receipt-chip {{
      margin-top: 8px; padding-top: 7px; border-top: 1px solid var(--border);
      font-size: 11.5px; color: var(--green); font-family: ui-monospace, Menlo, monospace;
    }}
    .prov-row {{
      border: 1px solid var(--border); background: #091020; border-radius: 13px;
      padding: 13px 14px; margin-bottom: 10px;
      display: flex; justify-content: space-between; align-items: center; gap: 12px; flex-wrap: wrap;
    }}
    .trust-bar-bg {{
      width: 110px; height: 7px; background: #1e293b; border-radius: 99px; overflow: hidden; margin-top: 5px;
    }}
    .badge {{
      padding: 3px 9px; border-radius: 999px; font-size: 11.5px; font-weight: 700;
      display: inline-block;
    }}
    .badge-ready {{ background: rgba(20,241,149,0.14); color: var(--green); }}
    .badge-key {{ background: rgba(251,191,36,0.15); color: var(--amber); }}
    .badge-ban {{ background: rgba(255,77,109,0.16); color: var(--red); }}
    details {{
      margin-top: 14px; background: #070c18; border: 1px solid var(--border);
      border-radius: 10px; padding: 10px 12px; font-size: 12px; color: var(--muted);
    }}
    details summary {{ cursor: pointer; font-weight: 600; color: var(--text); }}
    pre {{
      margin: 8px 0 0; overflow-x: auto; font-size: 11.5px; color: #cbd5e1;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    }}
    footer {{
      margin-top: 32px; padding-top: 16px; border-top: 1px solid var(--border);
      font-size: 12px; color: var(--muted);
    }}
    a {{ color: var(--green); text-decoration: none; }}
  </style>
</head>
<body>
  <div class="wrap">
    <header>
      <div class="brand">
        <div class="logo-mark">V</div>
        <div>
          <h1>{app_name}</h1>
          <div style="font-size:12.5px;color:var(--muted);">{tagline} ({cluster})</div>
        </div>
      </div>

      <div style="display:flex;gap:9px;align-items:center;flex-wrap:wrap;">
        <span class="pill pill-balance" id="balancePill">Compute Balance: $0.50 {credit_token}</span>
        <button class="secondary" onclick="toggleKeyDrawer()">+ Add Live AI Keys (Gemini / Groq)</button>
        <button onclick="resetDemoBoard()">Reset Demo Scores</button>
        <button class="primary" id="walletBtn" onclick="connectSolanaWallet()">Connect Solana Wallet</button>
      </div>
    </header>

    <div class="steps-bar">
      <div class="step-card">
        <strong>1. Wallet = Your Account (No User Key Needed)</strong>
        Your browser session comes pre-loaded with <b>$0.50 {credit_token}</b> on Devnet. Linking Phantom or Solflare binds that balance directly to your wallet.
      </div>
      <div class="step-card">
        <strong>2. Chat &amp; Watch Live Billing</strong>
        Pick <b>VeriRoute Sandbox (No Key Needed)</b> to test immediately, or click <b>+ Add Live AI Keys</b> above to paste your free Google Gemini key right here in the browser.
      </div>
      <div class="step-card">
        <strong>3. Catch Dishonest Providers</strong>
        Click <b>Test Honesty</b> on the Shadow API Truth Board, then click <b>Simulate Privacy Leak</b> to watch a snooping provider get slashed to <code>0/100</code> and auto-banned.
      </div>
    </div>

    <div id="statusBanner" class="banner"></div>

    <div id="keyDrawer" class="drawer">
      <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:8px;">
        <h2 style="margin:0;">Connect Live Upstream AI Keys (Local Router Setup)</h2>
        <button onclick="toggleKeyDrawer()">Close</button>
      </div>
      <div style="font-size:12.5px;color:var(--muted);margin-bottom:12px;">
        Why is this here? Because you are running the {app_name} marketplace router on your own Mac! Once deployed in production, your backend holds wholesale provider keys and normal wallet users never see this screen. Paste your free Google AI Studio key (<code>AIza...</code>) below — no Terminal restart needed:
      </div>
      <div style="display:grid;grid-template-columns:1fr 1fr 1fr auto;gap:10px;align-items:end;">
        <div>
          <label style="font-size:12px;color:var(--muted);display:block;margin-bottom:4px;">Google Gemini Key (<a href="https://aistudio.google.com/app/apikey" target="_blank">Get Free Key</a>)</label>
          <input id="geminiKeyInput" type="password" placeholder="AIzaSy..."/>
        </div>
        <div>
          <label style="font-size:12px;color:var(--muted);display:block;margin-bottom:4px;">Groq Key (Optional)</label>
          <input id="groqKeyInput" type="password" placeholder="gsk_..."/>
        </div>
        <div>
          <label style="font-size:12px;color:var(--muted);display:block;margin-bottom:4px;">OpenRouter Key (Optional)</label>
          <input id="openrouterKeyInput" type="password" placeholder="sk-or-..."/>
        </div>
        <button class="primary" onclick="saveProviderKeys()" style="height:40px;">Save &amp; Activate</button>
      </div>
    </div>

    <div class="grid">
      <!-- LEFT: CLEAN CHAT INTERFACE -->
      <div class="card">
        <div style="display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
          <div>
            <h2>Verified Zero-Retention AI Chat</h2>
            <div style="font-size:12.5px;color:var(--muted);">Automatically routes to the highest-trust verified provider and blocks banned nodes.</div>
          </div>
        </div>

        <div style="margin-top:12px;">
          <label style="font-size:12px;color:var(--muted);display:block;margin-bottom:4px;">Choose AI Model</label>
          <select id="modelSelect"></select>
        </div>

        <div id="chatLog" class="chat-log">
          <div class="bubble-ai">Welcome to {app_name}! Pick any <b>Ready</b> model above and send a message below. Try <b>veriroute-demo-paid ($0.05/msg)</b> to watch your <b>$0.50 {credit_token}</b> balance settle in real time, or connect your free <b>Google Gemini</b> key above for live Gemini 2.5 Flash answers.</div>
        </div>

        <div style="display:flex;gap:8px;">
          <input id="promptInput" placeholder="Ask anything..." value="Explain in 2 short sentences how VeriRoute catches AI providers that secretly log user prompts." onkeydown="if(event.key==='Enter') sendVerifiedChat()"/>
          <button class="primary" onclick="sendVerifiedChat()" style="white-space:nowrap;">Send</button>
        </div>

        <details>
          <summary>Developer Tools (Cursor / Claude MCP Key &amp; Solana Blink Link)</summary>
          <div style="margin-top:8px;">
            <div><strong>Your Developer API Key</strong> (only needed for external apps like Cursor, Claude Code, or Python):</div>
            <input id="apiKeyInput" readonly style="margin-top:5px;font-family:monospace;font-size:12px;"/>
            <div style="margin-top:8px;display:flex;gap:8px;flex-wrap:wrap;">
              <a href="/api/actions/topup" target="_blank"><button type="button">Preview Solana Blink Top-Up Spec</button></a>
            </div>
            <pre id="rawInspector">// Latest technical headers &amp; signed receipt JSON appear here for engineers</pre>
          </div>
        </details>
      </div>

      <!-- RIGHT: SHADOW API TRUTH BOARD -->
      <div class="card">
        <div style="display:flex;justify-content:space-between;align-items:center;">
          <div>
            <h2>Shadow API Truth Board</h2>
            <div style="font-size:12.5px;color:var(--muted);">Live provider trust scores, deterministic identity checks &amp; secret zero-retention honeypot traps.</div>
          </div>
          <button onclick="refreshAll()">Refresh</button>
        </div>

        <div id="providersList" style="margin-top:14px;"></div>

        <h2 style="margin-top:18px;font-size:15.5px;">Signed Solana Audit Receipts</h2>
        <div id="auditsBox" style="font-size:12.5px;color:var(--muted);margin-top:6px;">
          Click <b>Test Honesty</b> on any Ready provider above to generate your first cryptographically signed Solana audit receipt!
        </div>
      </div>
    </div>

    <footer>
      <div><strong>Compute Credit Notice:</strong> {credit_terms}</div>
      <div style="margin-top:4px;"><strong>Verification Architecture:</strong> {verification_terms}</div>
      <div style="margin-top:4px;">{regulatory_terms}</div>
    </footer>
  </div>

  <script>
    let connectedWallet = localStorage.getItem("vr_wallet") || null;
    let sessionApiKey = localStorage.getItem("vr_api_key") || "";
    let providerDefaultModels = {{}};

    function showBanner(kind, htmlMsg) {{
      const el = document.getElementById("statusBanner");
      el.className = "banner " + kind;
      el.innerHTML = `<span>${{htmlMsg}}</span><button onclick="document.getElementById('statusBanner').className='banner'">Dismiss</button>`;
    }}

    function toggleKeyDrawer() {{
      document.getElementById("keyDrawer").classList.toggle("open");
    }}

    async function ensureSessionAccount(forceNewForWallet) {{
      if (sessionApiKey && !forceNewForWallet) {{
        const balRes = await fetch("/v1/credits/balance", {{
          headers: {{ "Authorization": "Bearer " + sessionApiKey }}
        }});
        if (balRes.ok) {{
          const bal = await balRes.json();
          updateHeaderBalance(bal.balance_usd);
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
        updateHeaderBalance(data.balance_usd ?? 0.50);
      }}
    }}

    function updateHeaderBalance(usdVal) {{
      document.getElementById("balancePill").textContent =
        "Compute Balance: $" + Number(usdVal).toFixed(4) + " {credit_token}";
    }}

    async function connectSolanaWallet() {{
      const provider = window.solana || window.phantom?.solana || window.solflare;
      if (!provider) {{
        showBanner("warn", "No Phantom or Solflare extension detected in this browser — your built-in $0.50 Devnet trial account is already active!");
        return;
      }}
      try {{
        const resp = await provider.connect();
        connectedWallet = resp.publicKey.toString();
        localStorage.setItem("vr_wallet", connectedWallet);
        document.getElementById("walletBtn").textContent =
          "Wallet: " + connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
        await ensureSessionAccount(true);
        showBanner("ok", "Solana wallet <b>" + connectedWallet.slice(0, 6) + "..." + connectedWallet.slice(-4) + "</b> linked and funded with $0.50 Devnet {credit_token}!");
      }} catch (err) {{
        showBanner("err", "Wallet connection cancelled.");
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
      document.getElementById("keyDrawer").classList.remove("open");
      await refreshAll();
      if (data.configured?.gemini) {{
        document.getElementById("modelSelect").value = "gemini-2.5-flash";
        showBanner("ok", "Live <b>Google Gemini 2.5 Flash</b> key connected! Send a chat message on the left or click <b>Test Honesty</b> next to Google Gemini.");
      }} else {{
        showBanner("ok", "Provider keys updated.");
      }}
    }}

    async function resetDemoBoard() {{
      await fetch("/v1/demo/reset-providers", {{ method: "POST" }});
      await refreshAll();
      showBanner("ok", "All demo providers restored to clean 94–99/100 trust scores.");
    }}

    async function runAudit(providerId, providerName) {{
      const modelSlug = providerDefaultModels[providerId] || "veriroute-demo-free";
      showBanner("ok", "Running zero-retention canary &amp; deterministic probe on <b>" + providerName + "</b>...");
      const res = await fetch("/v1/audits/run", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ provider_id: providerId, model_slug: modelSlug, auditor_wallet: connectedWallet }})
      }});
      const data = await res.json();
      document.getElementById("rawInspector").textContent = JSON.stringify(data, null, 2);

      if (!res.ok) {{
        showBanner("warn", data.error?.message || "Provider requires an API key first.");
        return;
      }}

      await refreshAll();
      if (data.fingerprint_passed) {{
        showBanner("ok", "<b>" + providerName + "</b> passed deterministic identity check (" + data.latency_ms + " ms) — Ed25519 Solana audit receipt signed!");
      }} else {{
        showBanner("err", "<b>" + providerName + "</b> failed deterministic identity check — trust score penalized to " + data.updated_trust_score + "/100.");
      }}
    }}

    async function simulateLeak(trapPath, providerName) {{
      await fetch(trapPath);
      await refreshAll();
      showBanner("err", "<b>Privacy Breach Caught!</b> Simulated scraper opened the secret prompt URL — <b>" + providerName + "</b> was slashed to <b>0/100 trust</b> and auto-banned from your chat model selector!");
    }}

    function appendBubble(cls, text, receiptText) {{
      const log = document.getElementById("chatLog");
      const div = document.createElement("div");
      div.className = cls;
      div.textContent = text;
      if (receiptText) {{
        const chip = document.createElement("div");
        chip.className = "receipt-chip";
        chip.textContent = receiptText;
        div.appendChild(chip);
      }}
      log.appendChild(div);
      log.scrollTop = log.scrollHeight;
    }}

    async function sendVerifiedChat() {{
      const promptEl = document.getElementById("promptInput");
      const prompt = promptEl.value.trim();
      if (!prompt) return;

      const model = document.getElementById("modelSelect").value;
      appendBubble("bubble-user", prompt, null);
      promptEl.value = "";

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
      const chargedMicros = Number(res.headers.get("x-charged-micros") || "0");

      document.getElementById("rawInspector").textContent = JSON.stringify({{
        http_status: res.status,
        routed_provider: routedProvider,
        trust_score: trustScore,
        charged_micros: chargedMicros,
        body
      }}, null, 2);

      if (!res.ok) {{
        const errMsg = body.error?.message || "Request failed";
        appendBubble("bubble-ai", "⚠ " + errMsg, null);
        if (res.status === 400) toggleKeyDrawer();
        return;
      }}

      const answer = body.choices?.[0]?.message?.content || "(Empty response)";
      const costStr = chargedMicros === 0 ? "$0.0000 (Free Tier)" : ("$" + (chargedMicros / 1000000).toFixed(4) + " {credit_token}");
      appendBubble(
        "bubble-ai",
        answer,
        "✓ Verified via " + routedProvider + "  •  Trust " + trustScore + "/100  •  Zero-Retention  •  Cost: " + costStr
      );
      await ensureSessionAccount(false);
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

      const sel = document.getElementById("modelSelect");
      const previousVal = sel.value;
      sel.innerHTML = "";
      providerDefaultModels = {{}};

      const sortedModels = (modelsData.data || []).slice().sort((a, b) => Number(b.ready) - Number(a.ready));
      for (const m of sortedModels) {{
        if (!providerDefaultModels[m.owned_by]) providerDefaultModels[m.owned_by] = m.id;
        const opt = document.createElement("option");
        opt.value = m.id;
        const priceLabel = m.price_micros_per_million === 0
          ? "$0.00 Free"
          : ("$" + (m.price_micros_per_million / 1000000000).toFixed(2) + "/1K tok");
        const statusTag = m.ready ? "✓ Ready" : "Needs Free Key";
        opt.textContent = "[" + statusTag + "] " + m.id + " — " + m.provider_name + " (" + priceLabel + ", Trust " + m.trust_score + "/100)";
        sel.appendChild(opt);
      }}
      if (previousVal && Array.from(sel.options).some(o => o.value === previousVal)) {{
        sel.value = previousVal;
      }}

      const pList = document.getElementById("providersList");
      pList.innerHTML = "";
      for (const p of (lbData.providers || [])) {{
        const div = document.createElement("div");
        div.className = "prov-row";
        let badgeHtml = "";
        let actionBtn = "";
        const safeName = p.name.replace(/'/g, "");

        if (p.canary_breached) {{
          badgeHtml = '<span class="badge badge-ban">BANNED — Caught Scraping Prompts</span>';
          actionBtn = `<button onclick="resetDemoBoard()">Unban (Reset)</button>`;
        }} else if (p.ready) {{
          badgeHtml = '<span class="badge badge-ready">✓ Ready to Test</span>';
          actionBtn = `<button class="primary" onclick="runAudit('${{p.provider_id}}', '${{safeName}}')">Test Honesty</button>`;
        }} else {{
          badgeHtml = '<span class="badge badge-key">Needs Free Key</span>';
          actionBtn = `<button onclick="toggleKeyDrawer()">Connect Key</button>`;
        }}

        const barColor = p.canary_breached ? "var(--red)" : (p.trust_score >= 80 ? "var(--green)" : "var(--amber)");
        div.innerHTML = `
          <div>
            <div style="font-weight:700;font-size:14px;">${{p.name}}</div>
            <div style="margin-top:4px;display:flex;align-items:center;gap:8px;flex-wrap:wrap;">
              ${{badgeHtml}}
              <span style="font-size:12px;color:var(--muted);font-family:monospace;">Trust: ${{p.trust_score}}/100</span>
            </div>
            <div class="trust-bar-bg">
              <div style="width:${{Math.max(0, Math.min(100, p.trust_score))}}%;height:100%;background:${{barColor}};"></div>
            </div>
          </div>
          <div>${{actionBtn}}</div>
        `;
        pList.appendChild(div);
      }}

      const audits = auditsData.audits || [];
      if (audits.length > 0) {{
        document.getElementById("auditsBox").innerHTML = audits.slice(0, 6).map(a => {{
          const safePName = a.provider_name.replace(/'/g, "");
          const statusLine = a.canary_breached
            ? `<span style="color:var(--red);font-weight:700;">⚠ Privacy Breach Caught — Provider Banned</span>`
            : (a.fingerprint_passed
                ? `<span style="color:var(--green);font-weight:700;">✓ Honesty &amp; Zero-Retention Verified (${{a.latency_ms}} ms)</span>`
                : `<span style="color:var(--amber);font-weight:700;">⚠ Model Fingerprint Drift Penalized</span>`);
          return `
            <div style="padding:10px 12px;margin-bottom:8px;background:#091020;border:1px solid var(--border);border-radius:11px;display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
              <div>
                <div style="font-weight:700;color:var(--text);">${{a.provider_name}} <span style="color:var(--muted);font-weight:400;">(${{a.model_slug}})</span></div>
                <div style="margin-top:2px;">${{statusLine}}</div>
              </div>
              <div style="display:flex;gap:6px;flex-wrap:wrap;">
                ${{!a.canary_breached ? `<button class="danger" onclick="simulateLeak('${{a.canary_trap_path}}', '${{safePName}}')">Simulate Privacy Leak</button>` : ""}}
                <a href="/v1/receipts/${{a.audit_id}}/og.svg" target="_blank"><button type="button">View Graphic Receipt</button></a>
              </div>
            </div>
          `;
        }}).join("");
      }}
    }}

    (async function init() {{
      if (connectedWallet) {{
        document.getElementById("walletBtn").textContent =
          "Wallet: " + connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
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
        credit_token = xml_escape(&b.credit_token_symbol),
        credit_terms = xml_escape(&b.disclosures.credit_terms),
        verification_terms = xml_escape(&b.disclosures.verification_terms),
        regulatory_terms = xml_escape(&b.disclosures.regulatory_terms),
    );

    Html(html)
}
