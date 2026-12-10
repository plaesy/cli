---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Add explicit SQLite/PostgreSQL tenancy backend selection
phase: verify
status: review
---

# Add explicit SQLite/PostgreSQL tenancy backend selection

## Goal

Use persistent SQLite for the fast local end-to-end path while preserving explicit PostgreSQL selection for shared and production deployments.

## Acceptance criteria

- [x] `PLAESY_TENANCY_DB=sqlite:<path>` selects a persistent SQLite tenancy adapter.
- [x] The SQLite adapter stores and reloads the domain tenancy snapshot through SQLite.
- [x] `PLAESY_TENANCY_DB=postgresql://...` continues to select PostgreSQL without silent fallback.
- [x] Both adapters use the same domain and HTTP tenancy boundary.
- [x] Focused tests, full CLI package tests, Clippy, formatting, and diff checks pass.
- [x] Documentation states SQLite is local/development only and PostgreSQL remains required for shared/production.

## Evidence

- `cargo test -p plaesy-interface-cli --locked server::server_test:: -- --test-threads=1` — 21 passed.
- `cargo test -p plaesy-interface-cli --locked` — 575 passed.
- `cargo clippy -p plaesy-interface-cli --all-targets --locked -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- `git diff --check` — passed.
- Documentation updated in `docs/development/postgresql-flyenv.md` and the production baseline decision.
