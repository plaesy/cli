---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Add PostgreSQL tenancy isolation tests
phase: verify
status: review
---

# Add PostgreSQL tenancy isolation tests

## Goal

Verify the PostgreSQL tenancy adapter preserves tenant boundaries, denies unauthorized cross-tenant access, and keeps audit decisions append-only across persistence round trips.

## Scope

- Persist two independent tenants through the existing PostgreSQL tenancy adapter.
- Verify a member of tenant A cannot enumerate or authorize against tenant B after reload.
- Verify denied cross-tenant decisions are retained in order without rewriting earlier audit entries.
- Keep the existing domain/service boundaries and PostgreSQL runtime unchanged.

## Non-goals

- No production deployment or external side effects.
- No credential persistence or connection-string logging.
- No new database technology or authorization boundary.

## Acceptance criteria

- [x] Integration coverage persists two tenants and verifies tenant-scoped visibility after reload.
- [x] Integration coverage verifies unauthorized cross-tenant scope and authorization requests fail closed.
- [x] Integration coverage verifies audit entries remain append-only and preserve their original prefix.
- [x] The test target compiles; scoped Clippy, formatting, and diff checks pass.
- [ ] FlyEnv-managed PostgreSQL execution passes locally.

## Evidence

- `cargo test -p plaesy-adapter-tenancy-postgres --locked --test store_test -- --test-threads=1 --nocapture` — compiled and ran 3 tests; all returned `ok`, but PostgreSQL-backed tests self-skipped because `PLAESY_TEST_POSTGRES_URL` was unset.
- `cargo clippy -p plaesy-adapter-tenancy-postgres --all-targets --locked -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- `git diff --check -- crates/plaesy/adapter/tenancy-postgres/tests/store_test.rs` — passed.
- Tests: `crates/plaesy/adapter/tenancy-postgres/tests/store_test.rs`.

## Blocker

The local environment did not expose FlyEnv or a PostgreSQL client/service, so the live PostgreSQL integration path could not be exercised without external setup. The test uses `PLAESY_TEST_POSTGRES_URL` only for the process and persists no credentials.
