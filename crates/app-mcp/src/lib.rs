use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use app_config::micros_to_usd;
use app_db::ApiKeyRow;
use app_gateway::{build_router, dispatch_request, hash_api_key, AppState, GatewayError};
use axum::{
    body::{to_bytes, Body},
    http::{header, Request},
    Router,
};
use serde_json::{json, Value};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use uuid::Uuid;

pub const MCP_PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Error)]
pub enum McpError {
    #[error("gateway error: {0}")]
    Gateway(#[from] GatewayError),

    #[error("database error: {0}")]
    Db(#[from] app_db::DbError),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub struct McpServer {
    state: Arc<AppState>,
    router: Router,
    session_api_key_id: String,
    session_raw_key: String,
}

fn now_unix_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl McpServer {
    pub async fn new_with_demo_session(state: Arc<AppState>) -> Result<Self, McpError> {
        let raw_key = std::env::var("SUNROUTE_API_KEY")
            .or_else(|_| std::env::var("SOLROUTE_API_KEY"))
            .ok()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or_else(|| format!("sr_mcp_{}", Uuid::new_v4().simple()));
        let key_id = format!("key_mcp_{}", Uuid::new_v4().simple());

        {
            let db = state.db_mutex().lock().await;
            db.insert_api_key(&ApiKeyRow {
                id: key_id.clone(),
                key_hash: hash_api_key(&raw_key),
                owner_wallet: "7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string(),
                balance_micros: 1_000_000, // $1.00 session budget in demo/local MCP mode
                created_at: now_unix_ts(),
            })?;
        }

        let router = build_router(state.clone());
        Ok(Self {
            state,
            router,
            session_api_key_id: key_id,
            session_raw_key: raw_key,
        })
    }

    pub async fn serve_stdio(&self) -> Result<(), McpError> {
        let stdin = tokio::io::stdin();
        let mut stdout = tokio::io::stdout();
        let mut lines = BufReader::new(stdin).lines();

        while let Some(line) = lines.next_line().await? {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(resp) = self.handle_jsonrpc_line(trimmed).await {
                let encoded = serde_json::to_string(&resp).unwrap_or_default();
                stdout.write_all(encoded.as_bytes()).await?;
                stdout.write_all(b"\n").await?;
                stdout.flush().await?;
            }
        }
        Ok(())
    }

    pub async fn handle_jsonrpc_line(&self, line: &str) -> Option<Value> {
        match serde_json::from_str::<Value>(line) {
            Ok(req) => self.handle_jsonrpc_value(req).await,
            Err(err) => Some(json!({
                "jsonrpc": "2.0",
                "id": Value::Null,
                "error": {
                    "code": -32700,
                    "message": format!("JSON parse error: {err}")
                }
            })),
        }
    }

    pub async fn handle_jsonrpc_value(&self, req: Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(|m| m.as_str()).unwrap_or("");

        // JSON-RPC notifications omit `id` and expect no response frame
        let id = id?;

        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "capabilities": {
                    "tools": {}
                },
                "serverInfo": {
                    "name": format!("{}-mcp", self.state.brand().app_name.to_ascii_lowercase()),
                    "version": env!("CARGO_PKG_VERSION")
                }
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({
                "tools": Self::tool_definitions()
            })),
            "tools/call" => {
                let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
                Ok(self.execute_tool_call(&params).await)
            }
            other => Err((-32601, format!("method not found: {other}"))),
        };

        match result {
            Ok(res_val) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": res_val
            })),
            Err((code, msg)) => Some(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": {
                    "code": code,
                    "message": msg
                }
            })),
        }
    }

    fn tool_definitions() -> Value {
        json!([
            {
                "name": "verified_chat_completion",
                "description": "Route an AI inference prompt through the highest-trust non-breached Solana-attested provider with atomic micro-USD accounting.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "model": { "type": "string", "description": "Model slug (e.g. llama-3.3-70b-free)" },
                        "prompt": { "type": "string", "description": "User prompt to execute" },
                        "zero_retention": { "type": "boolean", "default": true }
                    },
                    "required": ["model", "prompt"]
                }
            },
            {
                "name": "list_verified_providers",
                "description": "List active providers on the Shadow API Truth Board along with trust scores, canary breach status, and routable models.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            },
            {
                "name": "run_canary_audit",
                "description": "Execute a zero-retention canary URL honeypot and seed=42 deterministic fingerprint audit against a provider and return the Ed25519-signed Solana attestation.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "provider_id": { "type": "string" },
                        "model_slug": { "type": "string" }
                    },
                    "required": ["provider_id", "model_slug"]
                }
            },
            {
                "name": "check_credit_balance",
                "description": "Inspect remaining compute credit balance (in micro-USD and USD) plus Solana Token-2022 CREDIT and x402 settlement configuration.",
                "inputSchema": {
                    "type": "object",
                    "properties": {}
                }
            }
        ])
    }

    async fn execute_tool_call(&self, params: &Value) -> Value {
        let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
        let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));

        match name {
            "verified_chat_completion" => {
                let model = args
                    .get("model")
                    .and_then(|v| v.as_str())
                    .unwrap_or("llama-3.3-70b-free");
                let prompt = args.get("prompt").and_then(|v| v.as_str()).unwrap_or("");
                let zero_ret = args
                    .get("zero_retention")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);

                let payload = json!({
                    "model": model,
                    "zero_retention": zero_ret,
                    "messages": [{ "role": "user", "content": prompt }]
                });

                let req = Request::builder()
                    .method("POST")
                    .uri("/v1/chat/completions")
                    .header(header::CONTENT_TYPE, "application/json")
                    .header(
                        header::AUTHORIZATION,
                        format!("Bearer {}", self.session_raw_key),
                    )
                    .body(Body::from(serde_json::to_vec(&payload).unwrap_or_default()))
                    .unwrap();

                let resp = dispatch_request(&self.router, req).await;
                let status = resp.status();
                let provider_id = resp
                    .headers()
                    .get("x-provider-id")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("none")
                    .to_string();
                let trust_score = resp
                    .headers()
                    .get("x-trust-score")
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("0")
                    .to_string();
                let bytes = to_bytes(resp.into_body(), 4 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
                let body_json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);

                let summary = json!({
                    "http_status": status.as_u16(),
                    "routed_provider_id": provider_id,
                    "provider_trust_score": trust_score,
                    "response": body_json
                });

                Self::wrap_tool_text(summary, !status.is_success())
            }
            "list_verified_providers" => {
                let lb_resp = dispatch_request(
                    &self.router,
                    Request::builder()
                        .method("GET")
                        .uri("/v1/providers/leaderboard")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await;
                let m_resp = dispatch_request(
                    &self.router,
                    Request::builder()
                        .method("GET")
                        .uri("/v1/models")
                        .body(Body::empty())
                        .unwrap(),
                )
                .await;
                let lb_bytes = to_bytes(lb_resp.into_body(), 2 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
                let m_bytes = to_bytes(m_resp.into_body(), 2 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
                let lb_json: Value = serde_json::from_slice(&lb_bytes).unwrap_or(Value::Null);
                let m_json: Value = serde_json::from_slice(&m_bytes).unwrap_or(Value::Null);

                Self::wrap_tool_text(
                    json!({
                        "leaderboard": lb_json,
                        "routable_models": m_json["data"]
                    }),
                    false,
                )
            }
            "run_canary_audit" => {
                let req = Request::builder()
                    .method("POST")
                    .uri("/v1/audits/run")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(serde_json::to_vec(&args).unwrap_or_default()))
                    .unwrap();
                let resp = dispatch_request(&self.router, req).await;
                let ok = resp.status().is_success();
                let bytes = to_bytes(resp.into_body(), 2 * 1024 * 1024)
                    .await
                    .unwrap_or_default();
                let body_json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
                Self::wrap_tool_text(body_json, !ok)
            }
            "check_credit_balance" => {
                match self
                    .state
                    .available_balance_micros(&self.session_api_key_id)
                    .await
                {
                    Ok(bal) => Self::wrap_tool_text(
                        json!({
                            "api_key_id": self.session_api_key_id,
                            "balance_micros": bal,
                            "balance_usd": micros_to_usd(bal),
                            "cluster": self.state.brand().solana_cluster.as_str(),
                            "credit_mint": self.state.solana_config().credit_mint,
                            "usdc_mint": self.state.solana_config().usdc_mint,
                        }),
                        false,
                    ),
                    Err(err) => Self::wrap_tool_text(json!({ "error": err.to_string() }), true),
                }
            }
            unknown => Self::wrap_tool_text(
                json!({ "error": format!("unknown tool: {unknown}") }),
                true,
            ),
        }
    }

    fn wrap_tool_text(payload: Value, is_error: bool) -> Value {
        let pretty = serde_json::to_string_pretty(&payload).unwrap_or_default();
        json!({
            "content": [
                {
                    "type": "text",
                    "text": pretty
                }
            ],
            "isError": is_error
        })
    }
}
