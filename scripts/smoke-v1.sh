#!/usr/bin/env bash
set -e

echo "Running VeriRoute V1 Smoke Verification..."

# 1. Run Cargo tests across workspace
cargo test --workspace

# 2. Check all targets
cargo check --workspace --all-targets

echo "SMOKE_V1_OK"
