#!/usr/bin/env bash
# Every check of the repository, without network access. The UI comes first, because the binary embeds its build.
set -euo pipefail
cd "$(dirname "$0")/.."

pnpm --dir packages/explorer-ui test
pnpm --dir packages/explorer-ui build
npm --prefix packages/npm-cli test
npm --prefix packages/npm-cli-legacy test
python3 scripts/sync_harness_manifests.py --check
cargo test --offline --workspace
cargo clippy --offline --workspace --all-targets -- -D warnings
cargo build --offline --release
