#!/usr/bin/env python3
"""Synchronizes canonical skills/, rules/, assets/, and the Cargo.toml version into harness plugin bundles.
Pass --check in CI to verify zero drift across manifests and bundled skills.
"""
import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

CURSOR_MDC_FRONTMATTER = """---
description: CodeGraph local-first codebase and product knowledge graph steering rules
alwaysApply: true
---

"""

COPY_PAIRS = [
    # Google Antigravity
    ("skills/codegraph-orient/SKILL.md", "plugins/antigravity/skills/codegraph-orient/SKILL.md"),
    ("skills/codegraph-safe-edit/SKILL.md", "plugins/antigravity/skills/codegraph-safe-edit/SKILL.md"),
    ("skills/codegraph-product/SKILL.md", "plugins/antigravity/skills/codegraph-product/SKILL.md"),
    ("rules/codegraph-agent-rules.md", "plugins/antigravity/rules/AGENTS.md"),
    ("packages/explorer-ui/public/favicon.svg", "plugins/antigravity/assets/logo.svg"),
    # Cursor
    ("skills/codegraph-orient/SKILL.md", "plugins/cursor/skills/codegraph-orient/SKILL.md"),
    ("skills/codegraph-safe-edit/SKILL.md", "plugins/cursor/skills/codegraph-safe-edit/SKILL.md"),
    ("skills/codegraph-product/SKILL.md", "plugins/cursor/skills/codegraph-product/SKILL.md"),
    ("packages/explorer-ui/public/favicon.svg", "plugins/cursor/assets/logo.svg"),
    # OpenAI Codex
    ("skills/codegraph-orient/SKILL.md", "plugins/codex/skills/codegraph-orient/SKILL.md"),
    ("skills/codegraph-safe-edit/SKILL.md", "plugins/codex/skills/codegraph-safe-edit/SKILL.md"),
    ("skills/codegraph-product/SKILL.md", "plugins/codex/skills/codegraph-product/SKILL.md"),
    # DeepSeek Harness
    ("skills/codegraph-orient/SKILL.md", "plugins/deepseek-harness/skills/codegraph-orient/SKILL.md"),
    ("skills/codegraph-safe-edit/SKILL.md", "plugins/deepseek-harness/skills/codegraph-safe-edit/SKILL.md"),
    ("skills/codegraph-product/SKILL.md", "plugins/deepseek-harness/skills/codegraph-product/SKILL.md"),
    ("rules/codegraph-agent-rules.md", "plugins/deepseek-harness/rules/AGENTS.md"),
]

PREFIXED_COPY_PAIRS = [
    (
        "rules/codegraph-agent-rules.md",
        "plugins/cursor/rules/codegraph.mdc",
        CURSOR_MDC_FRONTMATTER,
    ),
]

# Every file whose "version" must be the workspace version
VERSIONED_MANIFESTS = [
    ".claude-plugin/plugin.json",
    ".claude-plugin/marketplace.json",
    "plugins/antigravity/plugin.json",
    "plugins/codex/plugin.json",
    "plugins/codex/.codex-plugin/plugin.json",
    "plugins/cursor/.cursor-plugin/plugin.json",
    "packages/npm-cli/package.json",
    "packages/explorer-ui/package.json",
    "server.json",
]

# Files that start CodeGraph on a machine where nothing is installed yet
NPX_MCP_CONFIGS = [
    ".mcp.json",
    "plugins/antigravity/mcp_config.json",
    "plugins/cursor/mcp.json",
    "plugins/codex/mcp.json",
    "plugins/codex/.mcp.json",
    "plugins/deepseek-harness/mcp-stdio.json",
    "plugins/generic-oss/mcp-stdio.json",
]

ALLOWED_ANTIGRAVITY_KEYS = {
    "name",
    "displayName",
    "version",
    "description",
    "author",
    "homepage",
    "repository",
    "logo",
    "suggestedPrompts",
    "disabled",
}


def read_workspace_version() -> str:
    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    m = re.search(r'^version\s*=\s*"([^"]+)"', cargo, re.MULTILINE)
    if not m:
        raise RuntimeError("Could not find workspace version in Cargo.toml")
    return m.group(1)


def load(rel: str) -> dict:
    return json.loads((ROOT / rel).read_text(encoding="utf-8"))


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="Fail if any harness file is out of sync")
    args = parser.parse_args()

    version = read_workspace_version()
    drifts = []

    for src_rel, dst_rel in COPY_PAIRS:
        src = (ROOT / src_rel).read_text(encoding="utf-8")
        dst_path = ROOT / dst_rel
        dst = dst_path.read_text(encoding="utf-8") if dst_path.exists() else None
        if dst != src:
            if args.check:
                drifts.append(f"drift: {dst_rel} differs from {src_rel}")
            else:
                dst_path.parent.mkdir(parents=True, exist_ok=True)
                dst_path.write_text(src, encoding="utf-8")

    for src_rel, dst_rel, prefix in PREFIXED_COPY_PAIRS:
        expected = prefix + (ROOT / src_rel).read_text(encoding="utf-8")
        dst_path = ROOT / dst_rel
        dst = dst_path.read_text(encoding="utf-8") if dst_path.exists() else None
        if dst != expected:
            if args.check:
                drifts.append(f"drift: {dst_rel} differs from {src_rel} (with frontmatter)")
            else:
                dst_path.parent.mkdir(parents=True, exist_ok=True)
                dst_path.write_text(expected, encoding="utf-8")

    for rel in VERSIONED_MANIFESTS:
        path = ROOT / rel
        text = path.read_text(encoding="utf-8")
        updated = re.sub(r'("version": )"[^"]*"', rf'\g<1>"{version}"', text)
        if '"version": ' not in text:
            drifts.append(f"no version in {rel}")
        elif updated != text:
            if args.check:
                drifts.append(f"version mismatch in {rel}: expected {version}")
            else:
                path.write_text(updated, encoding="utf-8")

    antigravity = load("plugins/antigravity/plugin.json")
    extra = set(antigravity) - ALLOWED_ANTIGRAVITY_KEYS
    if extra:
        drifts.append(f"invalid top-level keys in plugins/antigravity/plugin.json: {sorted(extra)}")
    prompts = antigravity.get("suggestedPrompts", [])
    if len(prompts) > 3:
        drifts.append(f"plugins/antigravity/plugin.json has >3 suggestedPrompts ({len(prompts)})")

    # The npm package, the MCP Registry entry, and the plugins must all name the same thing
    npm, server = load("packages/npm-cli/package.json"), load("server.json")
    if npm["mcpName"] != server["name"]:
        drifts.append("mcpName in packages/npm-cli/package.json differs from name in server.json")
    if npm["name"] != server["packages"][0]["identifier"]:
        drifts.append("package name in packages/npm-cli/package.json differs from server.json")
    for rel in NPX_MCP_CONFIGS:
        entry = load(rel)["mcpServers"]["codegraph"]
        if [entry["command"], *entry["args"]] != ["npx", "-y", npm["name"], "mcp"]:
            drifts.append(f"{rel} does not start CodeGraph through npx")

    # Marketplace entries must point at real plugin folders
    for rel, manifest in [
        (".agents/plugins/marketplace.json", ".codex-plugin/plugin.json"),
        (".cursor-plugin/marketplace.json", ".cursor-plugin/plugin.json"),
    ]:
        for entry in load(rel)["plugins"]:
            source = entry["source"]
            folder = source["path"] if isinstance(source, dict) else source
            if not (ROOT / folder / manifest).is_file():
                drifts.append(f"{rel}: {entry['name']} has no {folder}/{manifest}")

    if drifts:
        for d in drifts:
            print(f"[ERROR] {d}", file=sys.stderr)
        return 1

    print(f"All harness manifests & skills verified in sync (v{version}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
