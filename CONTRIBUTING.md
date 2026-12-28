# Contributing to The Cartographer

Thank you for contributing to **The Cartographer**!

## Development Prerequisites

- Rust (stable toolchain, 1.80+)
- Node.js 20+ and `pnpm` (only needed when developing `packages/explorer-ui`)
- Python 3.9+ (for running `scripts/sync_harness_manifests.py --check`)

## Running All Tests & Checks

```sh
./scripts/run_all_tests.sh
python3 scripts/sync_harness_manifests.py --check
```

## Updating Skills, Rules, or Harness Manifests

Edit the canonical sources in `skills/` or `rules/`, then sync all harness bundles before committing. The logo is built from `assets/brand`: export over the master drawings, run `pnpm logo` in `packages/explorer-ui`, then sync.

```sh
python3 scripts/sync_harness_manifests.py
```

## Commit Guidelines

- Use clear, imperative commit messages.
- Keep commit authorship clean and accurate (no extraneous co-author trailers).
- Ensure every new feature includes both regression tests (backtests) and forward tests.
