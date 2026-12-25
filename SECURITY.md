# Security Policy

## Local-First Trust Model

CodeGraph is designed to run **locally and offline**:

- **Zero Telemetry**: CodeGraph makes no outbound network requests unless you explicitly invoke an external sync command (such as `codegraph sync-tickets --provider github`).
- **Path Traversal Protection**: All file-inspection and static asset endpoints canonicalize paths and reject escapes outside the repository root (`HTTP 400` / `403`).
- **Read-Only MCP Mode**: Run `codegraph mcp --read-only` to disable write tools (`annotate`, `upsert_concept`, `link_nodes`) in sandboxed or review-only agent sessions.
- **Verified Release Downloads**: `install.sh`, `install.ps1`, and the `@y-wenbin/codegraph` npm launcher verify SHA-256 checksums against GitHub Release `.sha256` files before extracting the binary.
- **Custom Shell Command Guardrail**: `codegraph sync-tickets --provider-cmd` refuses to execute arbitrary commands in untrusted repositories unless you explicitly pass `--allow-custom-cmd` or trust the repo with `codegraph --repo <path> repos trust` (stored locally in `~/.codegraph/trusted_repos.json`).

## Reporting a Vulnerability

Please report security issues privately via GitHub Security Advisories on `https://github.com/y-wenbin/CodeGraph/security/advisories/new`.
