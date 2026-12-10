---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Wire explicit PostgreSQL runtime selection
phase: verify
status: review
---

# Wire explicit PostgreSQL runtime selection

## Goal

Select the PostgreSQL tenancy adapter through explicit runtime configuration without silently replacing local test doubles or exposing connection credentials.

## Scope

- Parse and validate the tenancy database URL at configuration resolution.
- Keep connection construction separate from configuration parsing.
- Consume the selected backend at server startup.
- Preserve loopback/local behavior when no tenancy backend is configured.

## Non-goals

- No production deployment or public network exposure.
- No secret persistence, credential rotation, or external identity integration.
- No change to the domain persistence boundary.

## Deliverables

- Explicit PostgreSQL backend selection in the server configuration path.
- Typed invalid-configuration failure that does not echo a connection string.
- Focused tests for missing, malformed, valid, and consumed configuration.

## Dependencies

- None for implementation; PostgreSQL migration lifecycle is a following task.

## Acceptance criteria

- [x] Missing tenancy configuration leaves the local runtime unconfigured.
- [x] Malformed tenancy configuration fails with a typed startup error.
- [x] Valid PostgreSQL configuration is parsed without connecting during parse.
- [x] The selected backend is consumed by the runtime assembly path.
- [x] Focused tests, package tests, formatting, Clippy, and diff checks pass.
- [x] Errors do not print or retain connection-string credentials.

## Evidence

- `cargo test -p plaesy-interface-cli --locked` — 572 passed.
- `cargo test -p plaesy-interface-cli --locked server::server_test::` — 18 passed.
- `cargo clippy -p plaesy-interface-cli --all-targets --locked -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- `git diff --check` — passed.
- Commit: `1b088cb1`.
