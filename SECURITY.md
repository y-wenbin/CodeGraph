# Security Policy

## Local-First Trust Model

The Cartographer is designed to run **locally and offline**:

- **Zero Telemetry**: The Cartographer makes no outbound network requests unless you explicitly invoke an external sync command (such as `the-cartographer sync-tickets --provider github`).
- **Path Traversal Protection**: All file-inspection and static asset endpoints canonicalize paths and reject escapes outside the repository root (`HTTP 400` / `403`).
- **Read-Only MCP Mode**: Run `the-cartographer mcp --read-only` to disable write tools (`annotate`, `upsert_concept`, `link_nodes`) in sandboxed or review-only agent sessions.
- **Verified Release Downloads**: `install.sh`, `install.ps1`, and the `@y-wenbin/the-cartographer` npm launcher verify SHA-256 checksums against GitHub Release `.sha256` files before extracting the binary.
- **Custom Shell Command Guardrail**: `the-cartographer sync-tickets --provider-cmd` refuses to execute arbitrary commands in untrusted repositories unless you explicitly pass `--allow-custom-cmd` or trust the repo with `the-cartographer --repo <path> repos trust` (stored locally in `~/.cartographer/trusted_repos.json`).

## Local HTTP Servers

`the-cartographer serve` (the Explorer), `the-cartographer daemon` and `the-cartographer mcp --transport http` listen on `127.0.0.1` unless you pass `--host`. They have no login and use plain HTTP.

| Who asks | Answer |
| --- | --- |
| A website, a browser extension or a page without an origin (`Origin: null`) | `403` |
| A request for a host name that is neither `localhost`, an IP address nor given with `--allow-host` (this stops DNS rebinding) | `403` |
| A request that does not name exactly one host | `400` |
| A page from this computer, on any port (`http://localhost:*`, `http://127.0.0.1:*`) | Allowed |
| Any other program on this computer | Allowed |

**Everything that runs on your computer is trusted.** This is a choice: development servers such as Vite on `localhost:5173`, and tools such as the MCP Inspector, can use the API without any setup. It also means that a web app that you run locally can read the graph and the source code of your indexed projects, and can use the write tools. If you run a web app that you do not trust:

- stop the servers while it runs, or use The Cartographer over stdio, which opens no port
- start the MCP server with `--read-only`, so that it can't write

To use a server from another computer, put an SSH tunnel, a VPN or a proxy with HTTPS and a login in front. See [Remote access](docs/mcp-reference.md#remote-access). Do not use `--host 0.0.0.0` on a network that you do not trust.

## Reporting a Vulnerability

Please report security issues privately via GitHub Security Advisories on `https://github.com/y-wenbin/the-cartographer/security/advisories/new`.
