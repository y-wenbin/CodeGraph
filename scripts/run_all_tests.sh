#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT_DIR"

echo "=== 1. Rust Core + Product/Design/Ticket Backtests & Forward Tests (Phases 0-4 + P1-P4) ==="
cargo test --offline --workspace --exclude codegraph-cli
cargo test --offline -p codegraph-cli --lib
cargo test --offline -p codegraph-cli --test index_consistency_tests
cargo test --offline -p codegraph-cli --test edge_case_regression_tests
cargo test --offline -p codegraph-cli --test phase0_smoke
cargo test --offline -p codegraph-cli --test phase3_graph_mcp_tests
cargo test --offline -p codegraph-cli --test phase4_enrichment_tests
cargo test --offline -p codegraph-cli --test phase_p4_product_mcp_tests
cargo test --offline -p codegraph-cli --test phase_e1a_efficiency_tests
cargo test --offline -p codegraph-cli --test phase_e1b_knowledge_tests
cargo test --offline -p codegraph-cli --test phase_e2_lenses_pr_policy_tests
cargo test --offline -p codegraph-cli --test phase_e3_export_and_server_polish_tests

echo "=== 2. TypeScript Explorer UI Tests, Typecheck & Production Build (Phase 5B & P5) ==="
pnpm --dir packages/explorer-ui test
pnpm --dir packages/explorer-ui build

echo "=== 3. Multi-Harness Manifest Sync Verification (Phase D2) ==="
python3 scripts/sync_harness_manifests.py --check
npm --prefix packages/npm-cli test

echo "=== 4. Rust Live HTTP + SSE + Embedded UI + Multi-Repo Distribution Tests (Phase 5, P5 & D1-D5) ==="
cargo test --offline -p codegraph-cli --test phase5_server_tests
cargo test --offline -p codegraph-cli --test phase_d_distribution_tests

echo "=== 5. Optimized Rust Release Binary Check (Phase 6) ==="
cargo build --release --offline

echo "ALL BACKTESTS, FORWARD TESTS, AND BUILDS PASSED."
