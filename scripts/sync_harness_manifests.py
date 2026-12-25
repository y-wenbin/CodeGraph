#!/usr/bin/env python3
"""Synchronizes canonical skills/, rules/, and assets/ into harness plugin bundles.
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

    # Validate versions & strict schema in JSON manifests
    for rel in [
        ".claude-plugin/plugin.json",
        "plugins/antigravity/plugin.json",
        "plugins/codex/plugin.json",
        "packages/npm-cli/package.json",
        "packages/explorer-ui/package.json",
    ]:
        p = ROOT / rel
        if not p.exists():
            continue
        data = json.loads(p.read_text(encoding="utf-8"))
        if data.get("version") != version:
            drifts.append(f"version mismatch in {rel}: {data.get('version')} != {version}")
        if rel == "plugins/antigravity/plugin.json":
            extra = set(data.keys()) - ALLOWED_ANTIGRAVITY_KEYS
            if extra:
                drifts.append(f"invalid top-level keys in {rel}: {sorted(extra)}")
            prompts = data.get("suggestedPrompts", [])
            if len(prompts) > 3:
                drifts.append(f"plugins/antigravity/plugin.json has >3 suggestedPrompts ({len(prompts)})")

    marketplace = ROOT / ".claude-plugin/marketplace.json"
    if marketplace.exists():
        mdata = json.loads(marketplace.read_text(encoding="utf-8"))
        for entry in mdata.get("plugins", []):
            if entry.get("version") != version:
                drifts.append(
                    f"version mismatch in .claude-plugin/marketplace.json ({entry.get('name')}): "
                    f"{entry.get('version')} != {version}"
                )

    if drifts:
        for d in drifts:
            print(f"[ERROR] {d}", file=sys.stderr)
        return 1

    print(f"All harness manifests & skills verified in sync (v{version}).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
