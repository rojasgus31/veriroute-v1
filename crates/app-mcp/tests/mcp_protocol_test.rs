use std::collections::HashMap;
use std::sync::Arc;

use app_config::get_brand_config_from_map;
use app_db::{Database, ProviderModelRow, ProviderRow};
use app_gateway::AppState;
use app_mcp::McpServer;
use app_solana::{verify_audit_attestation, SignedAuditAttestation};
use axum::{routing::post, Json, Router};
use serde_json::json;

#[tokio::test]
async fn mcp_server_handles_initialize_lists_tools_runs_audits_and_routes_verified_chat() {
    let mock_upstream = Router::new().route(
        "/v1/chat/completions",
        post(|Json(body): Json<serde_json::Value>| async move {
            let is_probe = body["messages"]
                .as_array()
                .and_then(|m| m.first())
                .and_then(|s| s["content"].as_str())
                .map(|c| c.contains("Zero-data-retention deterministic verification probe"))
                .unwrap_or(false);

            if is_probe {
                Json(json!({
                    "id": "cmpl-mcp-probe",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": "{\"checksum\":1742,\"prime\":97,\"arch\":\"transformer\"}"
                        }
                    }],
                    "usage": { "total_tokens": 30 }
                }))
            } else {
                Json(json!({
                    "id": "cmpl-mcp-chat",
                    "choices": [{
                        "index": 0,
                        "message": {
                            "role": "assistant",
                            "content": "Routed via Solana-attested zero-retention node."
                        }
                    }],
                    "usage": { "total_tokens": 500 }
                }))
            }
        }),
    );

    let db = Database::open_in_memory().unwrap();
    db.insert_provider(&ProviderRow {
        id: "prov_mcp_tee".to_string(),
        name: "MCP Verified H100".to_string(),
        endpoint_url: format!("{}://mcp-h100.test/v1", "https"),
        payout_wallet: Some("7xKXtg2CW87d97TXJSDpbD5jBkheTqA83TZRuJosgAsU".to_string()),
        model_creator_wallet: None,
        trust_score: 98,
        canary_breached: false,
        is_seeded: false,
        created_at: 1_764_800_000,
    })
    .unwrap();

    db.insert_provider_model(&ProviderModelRow {
        id: "prov_mcp_tee:claude-sonnet-verified".to_string(),
        provider_id: "prov_mcp_tee".to_string(),
        model_slug: "claude-sonnet-verified".to_string(),
        upstream_model_id: "sonnet-upstream-v1".to_string(),
        price_micros_per_million: 100_000_000, // 500 tokens = 50,000 + 3% = 51,500 micros
        avg_latency_ms: 75,
        supports_zero_retention: true,
        is_free_demo: false,
    })
    .unwrap();

    let brand = get_brand_config_from_map(&HashMap::new());
    let state = Arc::new(AppState::with_mock_upstream(brand, db, mock_upstream));
    let mcp = McpServer::new_with_demo_session(state).await.unwrap();

    // 1) initialize handshake
    let init_resp = mcp
        .handle_jsonrpc_value(json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": { "name": "claude-code", "version": "1.0.0" }
            }
        }))
        .await
        .expect("initialize returns response");
    assert_eq!(init_resp["result"]["protocolVersion"], "2024-11-05");

    // Notifications return None per JSON-RPC 2.0
    let notif = mcp
        .handle_jsonrpc_value(json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        }))
        .await;
    assert!(notif.is_none());

    // 2) tools/list exposes all 4 agent tools
    let tools_resp = mcp
        .handle_jsonrpc_value(json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }))
        .await
        .unwrap();
    let tools = tools_resp["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 4);

    // 3) tools/call -> run_canary_audit returns verifiable Ed25519 Solana attestation
    let audit_call = mcp
        .handle_jsonrpc_value(json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "run_canary_audit",
                "arguments": {
                    "provider_id": "prov_mcp_tee",
                    "model_slug": "claude-sonnet-verified"
                }
            }
        }))
        .await
        .unwrap();
    assert_eq!(audit_call["result"]["isError"], false);
    let audit_text = audit_call["result"]["content"][0]["text"].as_str().unwrap();
    let audit_parsed: serde_json::Value = serde_json::from_str(audit_text).unwrap();
    let signed_att: SignedAuditAttestation =
        serde_json::from_value(audit_parsed["attestation"].clone()).unwrap();
    verify_audit_attestation(&signed_att).unwrap();

    // 4) tools/call -> verified_chat_completion routes inference and deducts exact 51,500 micros from $1.00 session key
    let chat_call = mcp
        .handle_jsonrpc_value(json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "verified_chat_completion",
                "arguments": {
                    "model": "claude-sonnet-verified",
                    "prompt": "Verify zero-retention routing.",
                    "zero_retention": true
                }
            }
        }))
        .await
        .unwrap();
    assert_eq!(chat_call["result"]["isError"], false);
    let chat_text = chat_call["result"]["content"][0]["text"].as_str().unwrap();
    assert!(chat_text.contains("prov_mcp_tee"));

    // 5) tools/call -> check_credit_balance confirms 1_000_000 - 51_500 = 948_500 micros remaining
    let bal_call = mcp
        .handle_jsonrpc_value(json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "check_credit_balance",
                "arguments": {}
            }
        }))
        .await
        .unwrap();
    let bal_text = bal_call["result"]["content"][0]["text"].as_str().unwrap();
    let bal_parsed: serde_json::Value = serde_json::from_str(bal_text).unwrap();
    assert_eq!(bal_parsed["balance_micros"], 948_500);
}
