#!/usr/bin/env bash
# Runs the quality gates from CLAUDE.md. Usage: scripts/ci-local.sh
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== fmt";    cargo fmt --all -- --check
echo "== clippy"; cargo clippy --workspace --all-targets -- -D warnings
echo "== test";   cargo test --workspace
echo "== deny";   cargo deny check
echo "All quality gates passed."
