use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use app_config::SolanaCluster;
use app_db::ApiKeyRow;
use axum::{
    extract::{Path as AxumPath, Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use base64::{engine::general_purpose::STANDARD as BASE64_STD, Engine};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

pub use crate::landing_ui::{flagship_landing_handler, privacy_page_handler, terms_page_handler};
pub use crate::studio_ui::studio_workspace_handler;
use crate::{hash_api_key, AppState, GatewayError};

const SOLANA_DEVNET_CAIP2: &str = "solana:EtWTRABZaYq6iMfeYKouRu166VU2xqa1";
const SOLANA_MAINNET_CAIP2: &str = "solana:5eykt4UsFv8P8NJdTREpY1vzqKqZKvdp";

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub async fn favicon_svg_handler() -> Response {
    let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" fill="none"><rect width="100" height="100" rx="22" fill="#0B0D14"/><circle cx="50" cy="50" r="15.2" stroke="#00E599" stroke-opacity="0.25" stroke-width="6"/><polygon points="52.36,31.35 52.37,20.6 61.73,8.84 69.7,11.33 77.61,16.51 84.67,24.9 69.12,27.53 61.52,35.15 57.08,32.91" fill="#EEF0F5"/><polygon points="64.85,38.48 72.47,30.88 87.4,29.18 91.28,36.59 93.2,45.84 92.26,56.77 79.4,47.63 68.65,47.64 67.09,42.92" fill="#EEF0F5"/><polygon points="68.65,52.36 79.4,52.37 91.16,61.73 88.67,69.7 83.49,77.61 75.1,84.67 72.47,69.12 64.85,61.52 67.09,57.08" fill="#EEF0F5"/><polygon points="61.52,64.85 69.12,72.47 70.82,87.4 63.41,91.28 54.16,93.2 43.23,92.26 52.37,79.4 52.36,68.65 57.08,67.09" fill="#EEF0F5"/><polygon points="47.64,68.65 47.63,79.4 38.27,91.16 30.3,88.67 22.39,83.49 15.33,75.1 30.88,72.47 38.48,64.85 42.92,67.09" fill="#EEF0F5"/><polygon points="35.15,61.52 27.53,69.12 12.6,70.82 8.72,63.41 6.8,54.16 7.74,43.23 20.6,52.37 31.35,52.36 32.91,57.08" fill="#EEF0F5"/><polygon points="31.35,47.64 20.6,47.63 8.84,38.27 11.33,30.3 16.51,22.39 24.9,15.33 27.53,30.88 35.15,38.48 32.91,42.92" fill="#EEF0F5"/><polygon points="38.48,35.15 30.88,27.53 29.18,12.6 36.59,8.72 45.84,6.8 56.77,7.74 47.63,20.6 47.64,31.35 42.92,32.91" fill="#EEF0F5"/><polygon points="59.72,29.15 66.74,22.14 84.67,24.9 69.12,27.53 61.52,35.15" fill="#D2D9E6"/><polygon points="71.61,42.13 81.53,42.14 92.26,56.77 79.4,47.63 68.65,47.64" fill="#D2D9E6"/><polygon points="70.85,59.72 77.86,66.74 75.1,84.67 72.47,69.12 64.85,61.52" fill="#D2D9E6"/><polygon points="57.87,71.61 57.86,81.53 43.23,92.26 52.37,79.4 52.36,68.65" fill="#D2D9E6"/><polygon points="40.28,70.85 33.26,77.86 15.33,75.1 30.88,72.47 38.48,64.85" fill="#D2D9E6"/><polygon points="28.39,57.87 18.47,57.86 7.74,43.23 20.6,52.37 31.35,52.36" fill="#D2D9E6"/><polygon points="29.15,40.28 22.14,33.26 24.9,15.33 27.53,30.88 35.15,38.48" fill="#D2D9E6"/><polygon points="42.13,28.39 42.14,18.47 56.77,7.74 47.63,20.6 47.64,31.35" fill="#D2D9E6"/><path d="M73.51 14.48 L67.5 19.69 L60.93 20.78" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M91.74 41.51 L83.81 40.94 L78.39 37.06" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M85.52 73.51 L80.31 67.5 L79.22 60.93" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M58.49 91.74 L59.06 83.81 L62.94 78.39" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M26.49 85.52 L32.5 80.31 L39.07 79.22" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M8.26 58.49 L16.19 59.06 L21.61 62.94" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M14.48 26.49 L19.69 32.5 L20.78 39.07" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M41.51 8.26 L40.94 16.19 L37.06 21.61" stroke="#0B0D14" stroke-width="1.25" stroke-linecap="round" stroke-linejoin="round"/><path d="M50.0 34.8 L50.0 20.5 L59.35 7.82" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M60.75 39.25 L70.86 29.14 L86.43 26.79" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M65.2 50.0 L79.5 50.0 L92.18 59.35" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M60.75 60.75 L70.86 70.86 L73.21 86.43" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M50.0 65.2 L50.0 79.5 L40.65 92.18" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M39.25 60.75 L29.14 70.86 L13.57 73.21" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M34.8 50.0 L20.5 50.0 L7.82 40.65" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M39.25 39.25 L29.14 29.14 L26.79 13.57" stroke="#0B0D14" stroke-width="4.4" stroke-linecap="butt" stroke-linejoin="round"/><path d="M50.0 34.8 L50.0 20.5 L59.35 7.82" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M60.75 39.25 L70.86 29.14 L86.43 26.79" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M65.2 50.0 L79.5 50.0 L92.18 59.35" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M60.75 60.75 L70.86 70.86 L73.21 86.43" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M50.0 65.2 L50.0 79.5 L40.65 92.18" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M39.25 60.75 L29.14 70.86 L13.57 73.21" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M34.8 50.0 L20.5 50.0 L7.82 40.65" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><path d="M39.25 39.25 L29.14 29.14 L26.79 13.57" stroke="#00E599" stroke-width="2.1" stroke-linecap="butt" stroke-linejoin="round"/><circle cx="50" cy="50" r="15.2" fill="#0B0D14" stroke="#00E599" stroke-width="2.6"/></svg>"##;
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "image/svg+xml")],
        svg,
    )
        .into_response()
}

fn sanitize_relative_asset_path(raw: &str) -> Option<PathBuf> {
    let trimmed = raw.trim().trim_start_matches('/');
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains('%')
    {
        return None;
    }
    let candidate = Path::new(trimmed);
    let mut clean = PathBuf::new();
    for comp in candidate.components() {
        match comp {
            Component::Normal(seg) => clean.push(seg),
            _ => return None,
        }
    }
    if clean.as_os_str().is_empty() {
        None
    } else {
        Some(clean)
    }
}

fn content_type_for_path(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json; charset=utf-8",
        "html" => "text/html; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        _ => "application/octet-stream",
    }
}

pub async fn static_asset_handler(AxumPath(asset_path): AxumPath<String>) -> Response {
    let Some(rel_path) = sanitize_relative_asset_path(&asset_path) else {
        return (StatusCode::BAD_REQUEST, "invalid asset path").into_response();
    };

    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .unwrap_or_else(|| Path::new("."));

    let mut search_candidates = vec![
        workspace_root
            .join("apps/web/public/assets")
            .join(&rel_path),
        workspace_root
            .join(".agents/skills/design-taste-frontend/assets")
            .join(&rel_path),
    ];

    if let Ok(icon_tail) = rel_path.strip_prefix("icons") {
        if icon_tail.components().count() == 1 {
            search_candidates.push(
                workspace_root
                    .join(".agents/skills/design-taste-frontend/assets/icons/demo")
                    .join(icon_tail),
            );
        }
    }

    for full_path in search_candidates {
        if full_path.is_file() {
            if let Ok(bytes) = tokio::fs::read(&full_path).await {
                let mime = content_type_for_path(&full_path);
                return (
                    StatusCode::OK,
                    [
                        (header::CONTENT_TYPE, mime),
                        (header::CACHE_CONTROL, "public, max-age=3600"),
                    ],
                    bytes,
                )
                    .into_response();
            }
        }
    }

    (StatusCode::NOT_FOUND, "asset not found").into_response()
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
    headers: HeaderMap,
    Json(req): Json<DemoKeyRequest>,
) -> Result<Json<Value>, GatewayError> {
    let live = !state.brand().free_tier_demo_mode;
    let wallet_input = req
        .owner_wallet
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let (owner_wallet, balance_micros, prefix) = if live {
        state.require_operator(&headers)?;
        let wallet = wallet_input.ok_or_else(|| {
            GatewayError::InvalidRequest("owner_wallet is required in live mode".into())
        })?;
        if bs58::decode(wallet).into_vec().map(|b| b.len()) != Ok(32) {
            return Err(GatewayError::InvalidRequest(
                "owner_wallet is not a Solana address".into(),
            ));
        }
        // shortcut: operator-granted test credit from env; replace with verified Devnet payments.
        let usd: f64 = std::env::var("SUNROUTE_STARTER_CREDIT_USD")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| (0.0..=100.0).contains(v))
            .unwrap_or(0.5);
        (
            wallet.to_string(),
            (usd * 1_000_000.0).round() as i64,
            "vr_live",
        )
    } else {
        let wallet = wallet_input.unwrap_or("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU");
        (wallet.to_string(), 500_000, "vr_demo")
    };

    let raw_key = format!("{prefix}_{}", Uuid::new_v4().simple());
    let key_id = format!("key_{prefix}_{}", Uuid::new_v4().simple());
    let demo_balance_micros = balance_micros;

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
        "balance_usd": app_config::micros_to_usd(demo_balance_micros),
        "points_accrued": 0,
        "note": if live { "Live session: operator-granted Devnet test credit." } else { "Demo session with Devnet test balance." }
    })))
}

pub async fn audit_receipt_svg_handler(
    State(state): State<Arc<AppState>>,
    AxumPath(audit_id): AxumPath<String>,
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
                    NULL,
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
        "#00E599"
    } else {
        "#F59E0B"
    };

    let headline_badge = if canary_breached {
        "CANARY BREACH DETECTED — BANNED"
    } else if fp_passed {
        "NO CANARY TRIGGER OBSERVED"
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
            "Canary URL fetched: {}",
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
      <stop offset="0%" stop-color="#0B0C0E"/>
      <stop offset="100%" stop-color="#141619"/>
    </linearGradient>
  </defs>
  <rect width="1200" height="630" fill="url(#bg)"/>
  <rect x="36" y="36" width="1128" height="558" rx="22" fill="#0F1115" stroke="{accent}" stroke-width="2" stroke-opacity="0.58"/>
  <text x="80" y="105" fill="#8E959E" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="22" letter-spacing="2">{app_upper} // SOLANA AUDIT ATTESTATION ({cluster_upper})</text>
  <rect x="80" y="132" width="540" height="46" rx="10" fill="{accent}" fill-opacity="0.14" stroke="{accent}" stroke-width="1.5"/>
  <text x="102" y="162" fill="{accent}" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="21" font-weight="700">{headline_badge}</text>
  <text x="80" y="255" fill="#F2F4F3" font-family="system-ui, -apple-system, sans-serif" font-size="48" font-weight="700">{prov}</text>
  <text x="80" y="305" fill="#8E959E" font-family="ui-monospace, SFMono-Regular, Menlo, monospace" font-size="25">Model: {model}</text>
  <rect x="80" y="345" width="300" height="115" rx="14" fill="#15181D" stroke="#242933"/>
  <text x="105" y="382" fill="#8E959E" font-family="system-ui, sans-serif" font-size="18">TRUST SCORE</text>
  <text x="105" y="436" fill="{accent}" font-family="ui-monospace, monospace" font-size="44" font-weight="700">{trust_score}/100</text>
  <rect x="405" y="345" width="380" height="115" rx="14" fill="#15181D" stroke="#242933"/>
  <text x="430" y="382" fill="#8E959E" font-family="system-ui, sans-serif" font-size="18">MODEL IDENTITY PROBE</text>
  <text x="430" y="432" fill="#F2F4F3" font-family="ui-monospace, monospace" font-size="22" font-weight="700">{fp_label}</text>
  <rect x="810" y="345" width="310" height="115" rx="14" fill="#15181D" stroke="#242933"/>
  <text x="835" y="382" fill="#8E959E" font-family="system-ui, sans-serif" font-size="18">ROUND-TRIP LATENCY</text>
  <text x="835" y="436" fill="#38BDF8" font-family="ui-monospace, monospace" font-size="40" font-weight="700">{latency_ms} ms</text>
  <text x="80" y="508" fill="#C9D1D9" font-family="system-ui, sans-serif" font-size="21">{breach_detail}</text>
  <text x="80" y="554" fill="#8E959E" font-family="ui-monospace, monospace" font-size="17">Ed25519 Authority: {auth}...  |  Sig: {sig}...</text>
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
