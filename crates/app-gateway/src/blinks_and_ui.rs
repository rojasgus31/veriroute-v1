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
        "note": "Devnet demo API key initialized with $0.50 trial compute balance and unlimited $0.00 free-tier model access."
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
        "SEED=42 PASSED"
    } else {
        "SEED=42 FAILED"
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
  <rect x="80" y="132" width="520" height="46" rx="10" fill="{accent}" fill-opacity="0.14" stroke="{accent}" stroke-width="1.5"/>
  <text x="102" y="162" fill="{accent}" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="21" font-weight="700">{headline_badge}</text>
  <text x="80" y="255" fill="#F8FAFC" font-family="system-ui, -apple-system, sans-serif" font-size="54" font-weight="800">{prov}</text>
  <text x="80" y="305" fill="#94A3B8" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="26">Model: {model}</text>
  <rect x="80" y="345" width="320" height="115" rx="14" fill="#111827" stroke="#1E293B"/>
  <text x="105" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">TRUST SCORE</text>
  <text x="105" y="436" fill="{accent}" font-family="ui-monospace, monospace" font-size="44" font-weight="800">{trust_score}/100</text>
  <rect x="425" y="345" width="350" height="115" rx="14" fill="#111827" stroke="#1E293B"/>
  <text x="450" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">DETERMINISTIC PROBE</text>
  <text x="450" y="432" fill="#F8FAFC" font-family="ui-monospace, monospace" font-size="28" font-weight="700">{fp_label}</text>
  <rect x="800" y="345" width="320" height="115" rx="14" fill="#111827" stroke="#1E293B"/>
  <text x="825" y="382" fill="#64748B" font-family="system-ui, sans-serif" font-size="18">ROUND-TRIP LATENCY</text>
  <text x="825" y="436" fill="#38BDF8" font-family="ui-monospace, monospace" font-size="40" font-weight="700">{latency_ms} ms</text>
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
  <title>{app_name} — Shadow API Truth Board</title>
  <style>
    :root {{
      --bg: #070b14;
      --panel: #0f172a;
      --border: #1e293b;
      --text: #f8fafc;
      --muted: #94a3b8;
      --green: #14f195;
      --purple: #9945ff;
      --red: #ff4d6d;
      --amber: #ffb703;
    }}
    * {{ box-sizing: border-box; }}
    body {{
      margin: 0;
      background: radial-gradient(circle at 15% 0%, rgba(153,69,255,0.14), transparent 40%),
                  radial-gradient(circle at 85% 0%, rgba(20,241,149,0.10), transparent 40%),
                  var(--bg);
      color: var(--text);
      font-family: -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif;
      line-height: 1.5;
    }}
    .wrap {{ max-width: 1180px; margin: 0 auto; padding: 28px 20px 64px; }}
    header {{
      display: flex; flex-wrap: wrap; justify-content: space-between; align-items: center;
      gap: 16px; padding-bottom: 22px; border-bottom: 1px solid var(--border);
    }}
    .brand {{ display: flex; align-items: center; gap: 12px; }}
    .logo-dot {{
      width: 14px; height: 14px; border-radius: 50%;
      background: linear-gradient(135deg, var(--green), var(--purple));
      box-shadow: 0 0 16px rgba(20,241,149,0.6);
    }}
    .pill {{
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
      font-size: 12px; padding: 4px 10px; border-radius: 999px;
      border: 1px solid var(--border); background: rgba(15,23,42,0.85); color: var(--green);
    }}
    button {{
      cursor: pointer; border-radius: 10px; border: 1px solid var(--border);
      padding: 9px 14px; font-weight: 600; font-size: 13px;
      background: #162036; color: var(--text); transition: all 0.15s ease;
    }}
    button:hover {{ border-color: var(--green); }}
    button.primary {{
      background: linear-gradient(135deg, #14f195, #10b981);
      color: #04120c; border: none;
    }}
    button.danger {{
      background: rgba(255,77,109,0.14); color: var(--red); border-color: rgba(255,77,109,0.4);
    }}
    .grid {{ display: grid; grid-template-columns: 1.45fr 1fr; gap: 20px; margin-top: 24px; }}
    @media (max-width: 940px) {{ .grid {{ grid-template-columns: 1fr; }} }}
    .card {{
      background: rgba(15,23,42,0.86); border: 1px solid var(--border);
      border-radius: 16px; padding: 20px;
    }}
    h1 {{ font-size: 22px; margin: 0; }}
    h2 {{ font-size: 16px; margin: 0 0 12px; letter-spacing: 0.2px; }}
    table {{ width: 100%; border-collapse: collapse; font-size: 13.5px; }}
    th, td {{ text-align: left; padding: 11px 8px; border-bottom: 1px solid var(--border); }}
    th {{ color: var(--muted); font-weight: 600; font-size: 12px; text-transform: uppercase; }}
    .badge-ok {{
      color: var(--green); background: rgba(20,241,149,0.12);
      padding: 3px 8px; border-radius: 6px; font-family: ui-monospace, monospace; font-size: 11.5px;
    }}
    .badge-ban {{
      color: var(--red); background: rgba(255,77,109,0.15);
      padding: 3px 8px; border-radius: 6px; font-family: ui-monospace, monospace; font-size: 11.5px;
    }}
    input, select, textarea {{
      width: 100%; background: #090f1d; color: var(--text);
      border: 1px solid var(--border); border-radius: 10px; padding: 10px;
      font-family: inherit; font-size: 13.5px; margin-bottom: 10px;
    }}
    pre {{
      background: #060a13; border: 1px solid var(--border); border-radius: 10px;
      padding: 12px; overflow-x: auto; font-size: 12px; color: #cbd5e1;
      font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    }}
    footer {{
      margin-top: 32px; padding-top: 18px; border-top: 1px solid var(--border);
      font-size: 12px; color: var(--muted);
    }}
    a {{ color: var(--green); text-decoration: none; }}
  </style>
</head>
<body>
  <div class="wrap">
    <header>
      <div class="brand">
        <span class="logo-dot"></span>
        <div>
          <h1>{app_name} <span style="color:var(--muted);font-weight:400;">// Shadow API Truth Board</span></h1>
          <div style="font-size:12.5px;color:var(--muted);">{tagline}</div>
        </div>
      </div>
      <div style="display:flex;gap:8px;align-items:center;flex-wrap:wrap;">
        <span class="pill">Cluster: {cluster}</span>
        <span class="pill">${main_token} + ${credit_token}</span>
        <button id="walletBtn" onclick="connectSolanaWallet()">Connect Solana Wallet</button>
        <button class="primary" onclick="mintDemoKey()">1-Click Demo API Key</button>
      </div>
    </header>

    <div class="grid">
      <div class="card">
        <div style="display:flex;justify-content:space-between;align-items:center;margin-bottom:10px;">
          <h2>Shadow API Truth Board (Live Provider Audits)</h2>
          <button onclick="refreshAll()">Refresh</button>
        </div>
        <div style="font-size:12.5px;color:var(--muted);margin-bottom:12px;">
          Zero-retention canary URLs &amp; deterministic <code>seed=42</code> probes continuously audit listed endpoints. Any provider scraping prompt URLs drops immediately to <code>0</code> trust and is auto-banned from routing.
        </div>
        <table>
          <thead>
            <tr>
              <th>Provider</th>
              <th>Trust</th>
              <th>Zero-Retention Status</th>
              <th>Live Audit Actions</th>
            </tr>
          </thead>
          <tbody id="providersBody">
            <tr><td colspan="4" style="color:var(--muted);">Loading seeded providers...</td></tr>
          </tbody>
        </table>

        <h2 style="margin-top:24px;">Recent Signed Solana Audit Receipts</h2>
        <div id="auditsBox" style="font-size:12.5px;color:var(--muted);">No audits run yet in this session — click "Run Canary Probe" above.</div>
      </div>

      <div class="card">
        <h2>Verified OpenAI Proxy &amp; x402 Playground</h2>
        <label style="font-size:12px;color:var(--muted);">Active API Key (auto-filled by 1-Click Demo Key)</label>
        <input id="apiKeyInput" placeholder="Paste vr_demo_... or click 1-Click Demo API Key"/>
        <label style="font-size:12px;color:var(--muted);">Routable Verified Model (<code>GET /v1/models</code>)</label>
        <select id="modelSelect"></select>
        <label style="font-size:12px;color:var(--muted);">Prompt</label>
        <textarea id="promptInput" rows="3">Explain in 2 sentences why verifiable zero-retention AI routing matters on Solana.</textarea>
        <div style="display:flex;gap:8px;">
          <button class="primary" onclick="sendVerifiedChat()">Route Verified Inference</button>
          <a href="/api/actions/topup" target="_blank"><button type="button">Inspect Solana Blink JSON</button></a>
        </div>
        <pre id="chatOutput">// Response + x-provider-id + x-trust-score headers will appear here</pre>
      </div>
    </div>

    <footer>
      <div><strong>Compute Credit Notice:</strong> {credit_terms}</div>
      <div style="margin-top:4px;"><strong>Verification Architecture:</strong> {verification_terms}</div>
      <div style="margin-top:4px;">{regulatory_terms}</div>
    </footer>
  </div>

  <script>
    let connectedWallet = null;
    let providerDefaultModels = {{}};

    async function connectSolanaWallet() {{
      const provider = window.solana || window.phantom?.solana || window.solflare;
      if (!provider) {{
        alert("No injected Solana browser wallet detected (Phantom / Solflare / Backpack). You can still test everything right now using '1-Click Demo API Key'!");
        return;
      }}
      try {{
        const resp = await provider.connect();
        connectedWallet = resp.publicKey.toString();
        document.getElementById("walletBtn").textContent = connectedWallet.slice(0, 4) + "..." + connectedWallet.slice(-4);
      }} catch (err) {{
        console.error(err);
      }}
    }}

    async function mintDemoKey() {{
      const res = await fetch("/v1/demo/issue-key", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ owner_wallet: connectedWallet }})
      }});
      const data = await res.json();
      if (data.api_key) {{
        document.getElementById("apiKeyInput").value = data.api_key;
        document.getElementById("chatOutput").textContent = JSON.stringify(data, null, 2);
      }} else {{
        document.getElementById("chatOutput").textContent = JSON.stringify(data, null, 2);
      }}
    }}

    async function runAudit(providerId) {{
      const modelSlug = providerDefaultModels[providerId] || "llama-3.3-70b-free";
      const res = await fetch("/v1/audits/run", {{
        method: "POST",
        headers: {{ "Content-Type": "application/json" }},
        body: JSON.stringify({{ provider_id: providerId, model_slug: modelSlug, auditor_wallet: connectedWallet }})
      }});
      const data = await res.json();
      document.getElementById("chatOutput").textContent = JSON.stringify(data, null, 2);
      await refreshAll();
    }}

    async function simulateLeak(trapPath) {{
      await fetch(trapPath, {{ headers: {{ "X-Simulated-Scraper": "ShadowLogger/1.0" }} }});
      await refreshAll();
    }}

    async function sendVerifiedChat() {{
      const key = document.getElementById("apiKeyInput").value.trim();
      const model = document.getElementById("modelSelect").value;
      const prompt = document.getElementById("promptInput").value;
      const res = await fetch("/v1/chat/completions", {{
        method: "POST",
        headers: {{
          "Content-Type": "application/json",
          "Authorization": "Bearer " + key
        }},
        body: JSON.stringify({{
          model,
          zero_retention: true,
          messages: [{{ role: "user", content: prompt }}]
        }})
      }});
      const body = await res.json();
      const meta = {{
        http_status: res.status,
        routed_provider: res.headers.get("x-provider-id"),
        provider_trust_score: res.headers.get("x-trust-score"),
        reservation_id: res.headers.get("x-reservation-id"),
        x_payment_required: res.headers.get("x-payment-required"),
        body
      }};
      document.getElementById("chatOutput").textContent = JSON.stringify(meta, null, 2);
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
      sel.innerHTML = "";
      providerDefaultModels = {{}};
      for (const m of (modelsData.data || [])) {{
        if (!providerDefaultModels[m.owned_by]) providerDefaultModels[m.owned_by] = m.id;
        const opt = document.createElement("option");
        opt.value = m.id;
        const priceLabel = m.price_micros_per_million === 0 ? "$0.00 FREE" : ("$" + (m.price_micros_per_million / 1000000).toFixed(2) + "/1M");
        opt.textContent = m.id + " via " + m.provider_name + " (" + priceLabel + ", trust " + m.trust_score + ")";
        sel.appendChild(opt);
      }}

      const tbody = document.getElementById("providersBody");
      tbody.innerHTML = "";
      for (const p of (lbData.providers || [])) {{
        const tr = document.createElement("tr");
        const statusHtml = p.canary_breached
          ? '<span class="badge-ban">CANARY BREACH — BANNED</span>'
          : '<span class="badge-ok">ZERO-RETENTION HONORED</span>';
        tr.innerHTML = `
          <td><strong>${{p.name}}</strong><div style="font-size:11.5px;color:var(--muted);">${{p.provider_id}}</div></td>
          <td style="font-family:ui-monospace,monospace;font-weight:700;">${{p.trust_score}}/100</td>
          <td>${{statusHtml}}</td>
          <td><button onclick="runAudit('${{p.provider_id}}')">Run Canary Probe</button></td>
        `;
        tbody.appendChild(tr);
      }}

      const audits = auditsData.audits || [];
      if (audits.length > 0) {{
        document.getElementById("auditsBox").innerHTML = audits.slice(0, 6).map(a => `
          <div style="padding:8px 0;border-bottom:1px solid var(--border);display:flex;justify-content:space-between;align-items:center;gap:8px;flex-wrap:wrap;">
            <div>
              <strong>${{a.provider_name}}</strong> (<code>${{a.model_slug}}</code>) —
              FP: <code>${{a.fingerprint_passed ? "PASS" : "FAIL"}}</code> |
              Canary: <code>${{a.canary_breached ? "BREACHED" : "CLEAN"}}</code>
            </div>
            <div style="display:flex;gap:6px;">
              ${{!a.canary_breached ? `<button class="danger" onclick="simulateLeak('${{a.canary_trap_path}}')">Simulate Scraper Leak</button>` : ""}}
              <a href="/v1/receipts/${{a.audit_id}}/og.svg" target="_blank"><button type="button">View OG Receipt Card</button></a>
            </div>
          </div>
        `).join("");
      }}
    }}

    refreshAll();
  </script>
</body>
</html>"##,
        app_name = xml_escape(&b.app_name),
        tagline = xml_escape(&b.tagline),
        cluster = xml_escape(b.solana_cluster.as_str()),
        main_token = xml_escape(&b.main_token_symbol),
        credit_token = xml_escape(&b.credit_token_symbol),
        credit_terms = xml_escape(&b.disclosures.credit_terms),
        verification_terms = xml_escape(&b.disclosures.verification_terms),
        regulatory_terms = xml_escape(&b.disclosures.regulatory_terms),
    );

    Html(html)
}
