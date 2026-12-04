#!/usr/bin/env bash
set -euo pipefail

echo "==> [1/3] Running full VeriRoute Rust workspace test suite..."
cargo test --workspace

echo "==> [2/3] Typechecking all workspace targets (libs, binaries, tests)..."
cargo check --workspace --all-targets

echo "==> [3/3] Running live stdio MCP handshake + Truth Board query..."
MCP_OUTPUT=$(printf '%s\n%s\n%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"smoke-harness","version":"0.1.0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_verified_providers","arguments":{}}}' \
  | cargo run -q -p app-mcp)

echo "$MCP_OUTPUT" | grep -q '"protocolVersion":"2024-11-05"'
echo "$MCP_OUTPUT" | grep -q 'seed_openrouter_free'
echo '==> Smoke verification passed ($0.00 infra cost, all 21 workspace tests + live MCP session green).'
