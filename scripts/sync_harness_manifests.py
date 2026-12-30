#!/usr/bin/env python3
"""Generates the shared parts of every harness bundle: skills, rules, logos, licenses, the version from
Cargo.toml, and the npm version that each MCP config starts.
Pass --check in CI to fail on drift instead of writing.
"""
import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent

CURSOR_MDC_FRONTMATTER = """---
description: The Cartographer local-first codebase and product knowledge graph steering rules
alwaysApply: true
---

"""

# Folders that carry their own copy of skills/, because harnesses install nothing from outside a bundle
SKILL_BUNDLES = [
    "plugins/antigravity",
    "plugins/claude",
    "plugins/codex",
    "plugins/cursor",
    "plugins/deepseek-harness",
    "packages/npm-cli",
]

COPY_PAIRS = [
    ("rules/cartographer-agent-rules.md", "plugins/antigravity/rules/AGENTS.md"),
    ("rules/cartographer-agent-rules.md", "plugins/deepseek-harness/rules/AGENTS.md"),
    ("packages/explorer-ui/public/favicon.svg", "plugins/antigravity/assets/logo.svg"),
    ("packages/explorer-ui/public/favicon.svg", "plugins/cursor/assets/logo.svg"),
    ("LICENSE-APACHE", "plugins/claude/LICENSE-APACHE"),
    ("LICENSE-MIT", "plugins/claude/LICENSE-MIT"),
]

# Every file whose "version" must be the workspace version
VERSIONED_MANIFESTS = [
    "plugins/antigravity/plugin.json",
    "plugins/claude/.claude-plugin/plugin.json",
    "plugins/codex/.codex-plugin/plugin.json",
    "plugins/cursor/.cursor-plugin/plugin.json",
    "packages/npm-cli/package.json",
    "packages/npm-cli/plugin.json",
    "packages/explorer-ui/package.json",
    "server.json",
]

# A marketplace updates these together with the plugin, so they start exactly the plugin's version
PINNED_MCP_CONFIGS = [
    "plugins/antigravity/mcp_config.json",
    "plugins/claude/.mcp.json",
    "plugins/codex/.mcp.json",
    "plugins/cursor/mcp.json",
]

# Nothing updates these after someone copies them, so they follow the newest release
FLOATING_MCP_CONFIGS = [
    "plugins/deepseek-harness/mcp-stdio.json",
    "plugins/generic-oss/mcp-stdio.json",
]

# Marketplace file, and the manifest that each of its plugin folders must have
MARKETPLACES = [
    (".agents/plugins/marketplace.json", ".codex-plugin/plugin.json"),
    (".claude-plugin/marketplace.json", ".claude-plugin/plugin.json"),
    (".cursor-plugin/marketplace.json", ".cursor-plugin/plugin.json"),
]

ALLOWED_ANTIGRAVITY_KEYS = {
    "$schema",
    "name",
    "displayName",
    "version",
    "description",
    "author",
    "homepage",
    "repository",
    "license",
    "keywords",
    "logo",
    "suggestedPrompts",
    "disabled",
}


def read(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


def load(rel: str) -> dict:
    return json.loads(read(rel))


def read_workspace_version() -> str:
    m = re.search(r'^version\s*=\s*"([^"]+)"', read("Cargo.toml"), re.MULTILINE)
    if not m:
        raise RuntimeError("Could not find workspace version in Cargo.toml")
    return m.group(1)


def expected_files(version: str, package: str) -> dict[str, str]:
    """The text that each generated or version-stamped file must have."""
    files = {dst: read(src) for src, dst in COPY_PAIRS}
    files["plugins/cursor/rules/cartographer.mdc"] = CURSOR_MDC_FRONTMATTER + read(
        "rules/cartographer-agent-rules.md"
    )
    for skill in sorted((ROOT / "skills").glob("*/SKILL.md")):
        rel = skill.relative_to(ROOT).as_posix()
        files.update({f"{bundle}/{rel}": read(rel) for bundle in SKILL_BUNDLES})
    for rel in VERSIONED_MANIFESTS:
        files[rel] = re.sub(r'("version": )"[^"]*"', rf'\g<1>"{version}"', read(rel))
    for configs, wanted in [(PINNED_MCP_CONFIGS, version), (FLOATING_MCP_CONFIGS, "latest")]:
        for rel in configs:
            files[rel] = re.sub(rf'"{re.escape(package)}(@[^"]*)?"', f'"{package}@{wanted}"', read(rel))
    return files


def manifest_problems(version: str, npm: dict) -> list[str]:
    """Mistakes that rewriting files cannot fix."""
    problems = [f"no version in {rel}" for rel in VERSIONED_MANIFESTS if '"version": ' not in read(rel)]

    antigravity = load("plugins/antigravity/plugin.json")
    extra = set(antigravity) - ALLOWED_ANTIGRAVITY_KEYS
    if extra:
        problems.append(f"invalid top-level keys in plugins/antigravity/plugin.json: {sorted(extra)}")
    prompts = antigravity.get("suggestedPrompts", [])
    if len(prompts) > 3:
        problems.append(f"plugins/antigravity/plugin.json has >3 suggestedPrompts ({len(prompts)})")

    # The npm package and the MCP Registry entry must name the same thing
    server = load("server.json")
    if npm["mcpName"] != server["name"]:
        problems.append("mcpName in packages/npm-cli/package.json differs from name in server.json")
    if npm["name"] != server["packages"][0]["identifier"]:
        problems.append("package name in packages/npm-cli/package.json differs from server.json")

    for configs, wanted in [(PINNED_MCP_CONFIGS, version), (FLOATING_MCP_CONFIGS, "latest")]:
        for rel in configs:
            server_key = "carto" if rel == "plugins/antigravity/mcp_config.json" else "the-cartographer"
            entry = load(rel)["mcpServers"][server_key]
            command = ["npx", "-y", f"{npm['name']}@{wanted}", "mcp"]
            if [entry["command"], *entry["args"]] != command:
                problems.append(f"{rel} does not start The Cartographer with `{' '.join(command)}`")

    for rel, manifest in MARKETPLACES:
        for entry in load(rel)["plugins"]:
            source = entry["source"]
            folder = source["path"] if isinstance(source, dict) else source
            if not (ROOT / folder / manifest).is_file():
                problems.append(f"{rel}: {entry['name']} has no {folder}/{manifest}")
    return problems


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true", help="Fail if any harness file is out of sync")
    args = parser.parse_args()

    version = read_workspace_version()
    npm = load("packages/npm-cli/package.json")
    problems = []
    for rel, expected in expected_files(version, npm["name"]).items():
        path = ROOT / rel
        if path.is_file() and read(rel) == expected:
            continue
        if args.check:
            problems.append(f"drift: {rel} is out of date, run scripts/sync_harness_manifests.py")
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(expected, encoding="utf-8")
    problems += manifest_problems(version, npm)

    for problem in problems:
        print(f"[ERROR] {problem}", file=sys.stderr)
    if problems:
        return 1
    print(f"All harness manifests & skills in sync (v{version}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
