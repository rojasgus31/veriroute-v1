#!/usr/bin/env bash
set -euo pipefail

echo "==> [1/4] Running full SunRoute workspace unit & integration suite..."
cargo test --workspace

echo "==> [2/4] Running 50-way concurrent micro-USD conservation, 3-way creator royalty, Payment Channel & anti-echo stress suite..."
cargo test -p app-gateway --test stress_and_rfs_test -- --nocapture
cargo test -p app-gateway --test verification_test -- --nocapture

echo "==> [3/4] Running strict all-target compiler & typecheck..."
cargo check --workspace --all-targets

echo "==> [4/4] Running live stdio MCP server handshake & verified catalog query..."
MCP_OUTPUT=$(printf '%s\n%s\n%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"stress-harness","version":"0.1.0"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"list_verified_providers","arguments":{}}}' \
  | cargo run -q -p app-mcp)

echo "$MCP_OUTPUT" | grep -q '"protocolVersion":"2024-11-05"'
echo "$MCP_OUTPUT" | grep -q 'seed_sunroute_sandbox'
echo "==> Stress & RFS verification passed: zero micro-USD drift, Ed25519 receipts verified, Payment Channels & Creator Royalties live."
