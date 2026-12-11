---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Define PostgreSQL schema migration lifecycle
phase: verify
status: review
---

# Define PostgreSQL schema migration lifecycle

## Goal

Provide a versioned, observable, fail-closed PostgreSQL schema migration lifecycle for fresh databases and forward upgrades.

## Scope

- Create and track schema migration metadata.
- Apply the current schema to fresh databases.
- Upgrade supported older schema versions forward.
- Reject unsupported versions and checksum mismatches without destructive fallback.
- Expose migration status without credentials or SQL details.

## Non-goals

- No automatic destructive rollback.
- No production deployment or external side effects.
- No credential persistence or connection-string logging.

## Acceptance criteria

- [x] Fresh initialization creates the migration metadata and current schema.
- [x] A supported older version upgrades forward to the current version.
- [x] Unsupported versions fail closed.
- [x] Partial or checksum-mismatched migrations fail closed.
- [x] Migration status is observable without exposing credentials.
- [x] Focused integration tests, package tests, formatting, Clippy, and diff checks pass.

## Evidence

- `PLAESY_TEST_POSTGRES_URL=... cargo test -p plaesy-adapter-tenancy-postgres --locked -- --test-threads=1 --nocapture` — passed.
- `cargo clippy -p plaesy-adapter-tenancy-postgres --all-targets --locked -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- `git diff --check` — passed.
- Implementation: `crates/plaesy/adapter/tenancy-postgres/src/lib.rs`.
- Tests: `crates/plaesy/adapter/tenancy-postgres/tests/store_test.rs`.
