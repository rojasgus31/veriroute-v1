#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

# In-process upstreams exercise the marketplace without credentials or a live database.
cargo test -p app-gateway --test proxy_ledger_test
cargo test -p app-gateway --test free_catalog_test
# Marketplace reply -> signed receipt -> verify, with a mock upstream (no real provider).
cargo test -p app-gateway --test receipts_test
cargo test -p app-gateway --lib receipts

# Live receipt endpoints on a throwaway gateway. A reply needs a real upstream, so this section
# only checks what needs none: verify/anchor must reject anything that is not a receipt this
# gateway issued. Set SMOKE_PORT to change the port (default 8083). The gateway is started here
# and stopped by its own PID; nothing else is touched.
command -v jq >/dev/null || { echo "jq is required for the live checks (brew install jq)" >&2; exit 1; }
SCRATCH=""
GATEWAY_PID=""
trap '[ -z "$GATEWAY_PID" ] || kill "$GATEWAY_PID" 2>/dev/null || true; [ -z "$SCRATCH" ] || rm -rf "$SCRATCH"' EXIT
PORT="${SMOKE_PORT:-8083}"
BASE="http://127.0.0.1:${PORT}"
SCRATCH="$(mktemp -d)"
cargo build -p app-gateway
GATEWAY_HOST=127.0.0.1 GATEWAY_PORT="$PORT" DATABASE_PATH="$SCRATCH/smoke.db" \
  SOLANA_CLUSTER=devnet FREE_TIER_DEMO_MODE=true target/debug/app-gateway >"$SCRATCH/gateway.log" 2>&1 &
GATEWAY_PID=$!

for _ in $(seq 1 50); do
  curl -fs "$BASE/health" >/dev/null 2>&1 && break
  kill -0 "$GATEWAY_PID" 2>/dev/null || { cat "$SCRATCH/gateway.log"; echo "gateway exited" >&2; exit 1; }
  sleep 0.2
done
# If the port was already taken, /health may be answered by someone else's process.
kill -0 "$GATEWAY_PID" 2>/dev/null || { cat "$SCRATCH/gateway.log"; echo "our gateway is not running (port $PORT in use?)" >&2; exit 1; }
curl -fs "$BASE/health" >/dev/null

post() { # path, json body -> prints the HTTP status; the body is left in $SCRATCH/out
  curl -s -o "$SCRATCH/out" -w '%{http_code}' -H 'content-type: application/json' -d "$2" "$BASE$1"
}
fail() { echo "FAIL: $1" >&2; cat "$SCRATCH/out" >&2; echo >&2; exit 1; }

# A receipt shaped like the real thing but not issued by this gateway (wrong digest and signature).
FORGED='{"payload":{"schema":"sunroute.inference_receipt.v1","receipt_id":"rcpt_smoke","cluster":"devnet","issued_at":1,"source":"marketplace_declared","requested_model":"m","reported_model":null,"reported_provider":null,"generation_id":null,"prompt_tokens":null,"completion_tokens":null,"latency_ms":1,"privacy":{"level":"unverified","facts":{"zdr_requested":false,"zero_retention_route_listed":null,"safety_retention":null,"canary_checked_at":null}},"wallet":null,"authority":"dev","prompt_commitment":"00","reply_commitment":"00"},"payload_sha256_hex":"00","authority_pubkey":"11111111111111111111111111111111","signature_base58":"1111"}'

code=$(post /v1/receipts/verify "{\"receipt\":$FORGED}")
[ "$code" = 200 ] || fail "verify forged receipt: HTTP $code"
jq -e '.checks.digest == false and .checks.signature == false
       and .checks.issuer.is_this_gateway == false
       and .checks.anchor.state == "not_anchored"' "$SCRATCH/out" >/dev/null \
  || fail "forged receipt was not reported as failing every check"

code=$(post /v1/receipts/verify '{"receipt":{"payload":{"schema":"other"}}}')
[ "$code" -ge 400 ] && [ "$code" -lt 500 ] || fail "malformed receipt: HTTP $code"

code=$(post /v1/receipts/anchor "{\"receipt\":$FORGED,\"wallet\":\"6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg\"}")
[ "$code" = 400 ] || fail "anchor of a forged receipt: HTTP $code (expected 400)"

# Wallet-action refresh must refuse a malformed token before any RPC call.
code=$(post /v1/wallet-actions/refresh '{"token":"garbage","wallet":"6cGXszer5keoaWm8Co5G9f4KGBThuGz4NsKTqYij1emg"}')
[ "$code" -ge 400 ] && [ "$code" -lt 500 ] || fail "malformed wallet-action token: HTTP $code (expected 4xx)"

echo "smoke ok: receipt tests passed; live verify/anchor reject forged receipts; malformed wallet-action token refused"
