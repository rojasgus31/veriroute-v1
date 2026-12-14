#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

# In-process upstreams exercise the marketplace without credentials or a live database.
cargo test -p app-gateway --test proxy_ledger_test
cargo test -p app-gateway --test free_catalog_test
