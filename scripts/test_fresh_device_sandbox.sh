#!/usr/bin/env bash
set -euo pipefail

# Fresh-Device Sandbox Installation Verification
# Mimics installing ONLY the standalone release binary on a brand-new laptop
# with an isolated HOME, isolated CODEGRAPH_HOME, zero source-tree access,
# and zero Node/pnpm/Cargo dependencies.

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
REPO_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
RELEASE_BIN="$REPO_DIR/target/release/codegraph"

if [ ! -x "$RELEASE_BIN" ]; then
  echo "ERROR: $RELEASE_BIN not found. Build it first with: cargo build --release --offline" >&2
  exit 1
fi

SANDBOX_ROOT="$(mktemp -d /tmp/codegraph-fresh-device-XXXXXX)"
trap 'rm -rf "$SANDBOX_ROOT"' EXIT

SANDBOX_HOME="$SANDBOX_ROOT/home"
SANDBOX_BIN_DIR="$SANDBOX_HOME/.local/bin"
SANDBOX_CG_HOME="$SANDBOX_HOME/.codegraph"
mkdir -p "$SANDBOX_BIN_DIR" "$SANDBOX_HOME/.claude" "$SANDBOX_HOME/.gemini/config" "$SANDBOX_HOME/.codex" "$SANDBOX_HOME/.config/opencode" "$SANDBOX_HOME/.cursor"

# Copy ONLY the standalone binary (no source files, no packages/explorer-ui/dist)
cp "$RELEASE_BIN" "$SANDBOX_BIN_DIR/codegraph"
chmod 755 "$SANDBOX_BIN_DIR/codegraph"

echo "=== 1. Isolated Environment & Binary Health Check ==="
export HOME="$SANDBOX_HOME"
export CODEGRAPH_HOME="$SANDBOX_CG_HOME"
export PATH="$SANDBOX_BIN_DIR:/usr/bin:/bin:/usr/sbin:/sbin"

cd "$SANDBOX_ROOT"
codegraph --version
DOCTOR_OUT="$(codegraph doctor --compact)"
echo "$DOCTOR_OUT"
echo "$DOCTOR_OUT" | grep -q '"status":"ok"'
echo "$DOCTOR_OUT" | grep -q '"embedded_ui_available":true'
echo "$DOCTOR_OUT" | grep -q '"sqlite_wal_fts5_ok":true'

echo "=== 2. Fresh Multi-Harness Global Auto-Setup ==="
SETUP_OUT="$(codegraph setup --harness auto --scope global --compact)"
echo "$SETUP_OUT"
test -f "$SANDBOX_HOME/.claude.json"
test -f "$SANDBOX_HOME/.gemini/config/plugins/codegraph/plugin.json"
test -f "$SANDBOX_HOME/.gemini/config/plugins/codegraph/mcp_config.json"
test -f "$SANDBOX_HOME/.gemini/config/plugins/codegraph/hooks.json"
test ! -f "$SANDBOX_HOME/.gemini/config/config.json"
test -f "$SANDBOX_HOME/.codex/config.toml"
test -f "$SANDBOX_HOME/.config/opencode/opencode.json"
test -f "$SANDBOX_HOME/.cursor/mcp.json"

echo "=== 3. Multi-Repo Same-Device Isolation (work/api vs personal/api) ==="
mkdir -p "$SANDBOX_ROOT/projects/work/api/src" "$SANDBOX_ROOT/projects/personal/api/src"
cat <<'EOF' > "$SANDBOX_ROOT/projects/work/api/src/billing.ts"
export function chargeInvoice(amount: number): boolean {
  return amount > 0;
}
EOF
cat <<'EOF' > "$SANDBOX_ROOT/projects/personal/api/src/recipes.ts"
export function findPastaRecipe(tag: string): boolean {
  return tag.length > 0;
}
EOF

git -C "$SANDBOX_ROOT/projects/work/api" init -q
git -C "$SANDBOX_ROOT/projects/work/api" config user.name "Fresh User"
git -C "$SANDBOX_ROOT/projects/work/api" config user.email "fresh@example.com"
git -C "$SANDBOX_ROOT/projects/work/api" add .
git -C "$SANDBOX_ROOT/projects/work/api" commit -q -m "initial commit"

codegraph --repo "$SANDBOX_ROOT/projects/work/api" index --compact >/dev/null
codegraph --repo "$SANDBOX_ROOT/projects/personal/api" index --compact >/dev/null

# Verify git status remains clean (auto-.git/info/exclude)
GIT_ST="$(git -C "$SANDBOX_ROOT/projects/work/api" status --porcelain)"
if [ -n "$GIT_ST" ]; then
  echo "ERROR: git status dirtied by CodeGraph: $GIT_ST" >&2
  exit 1
fi

REPOS_OUT="$(codegraph repos list --compact)"
echo "$REPOS_OUT"
echo "$REPOS_OUT" | grep -q '"count":2'

echo "=== 4. Stdio Multi-Repo MCP Verification ==="
MCP_OUT="$(printf '%s\n%s\n%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"locate","arguments":{"query":"chargeInvoice"}}}' \
  "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"locate\",\"arguments\":{\"query\":\"findPastaRecipe\",\"repo\":\"$SANDBOX_ROOT/projects/personal/api\"}}}" \
  | codegraph --repo "$SANDBOX_ROOT/projects/work/api" mcp)"
echo "$MCP_OUT" | grep -q 'chargeInvoice'
echo "$MCP_OUT" | grep -q 'findPastaRecipe'

echo "=== 5. Embedded Explorer UI + ELK Web Worker Serving (No External dist/) ==="
PORT=17429
codegraph --repo "$SANDBOX_ROOT/projects/work/api" serve --host 127.0.0.1 --port "$PORT" >/dev/null 2>&1 &
SRV_PID=$!
trap 'kill "$SRV_PID" 2>/dev/null || true; rm -rf "$SANDBOX_ROOT"' EXIT
sleep 1

HTML="$(curl -fsS "http://127.0.0.1:${PORT}/")"
echo "$HTML" | grep -q "CodeGraph Explorer"
STATS="$(curl -fsS "http://127.0.0.1:${PORT}/api/stats")"
echo "$STATS" | grep -q '"repo_id"'
HTTP_404="$(curl -s -o /dev/null -w '%{http_code}' "http://127.0.0.1:${PORT}/assets/missing.js")"
if [ "$HTTP_404" != "404" ]; then
  echo "ERROR: expected 404 for missing asset, got $HTTP_404" >&2
  exit 1
fi

kill "$SRV_PID" 2>/dev/null || true
wait "$SRV_PID" 2>/dev/null || true

echo "FRESH-DEVICE SANDBOX INSTALLATION TEST PASSED 100%."
