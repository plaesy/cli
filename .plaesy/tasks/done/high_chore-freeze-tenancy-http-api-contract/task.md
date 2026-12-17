---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Freeze tenancy HTTP API contract
phase: verify
status: review
---

# Freeze tenancy HTTP API contract

## Goal

Freeze the versioned tenancy HTTP boundary so web and mobile clients depend on stable DTOs and authorization semantics rather than PostgreSQL or adapter internals.

## Scope

- Document authentication, common errors, stable identifiers, DTOs, and route surface.
- Verify bearer-only authentication and default-deny tenant behavior.
- Verify stable unauthorized, forbidden, not-found, validation, conflict, and body-limit responses.
- Verify append-only authorization audit behavior through the storage port.

## Non-goals

- No login, token issuance, or identity-provider implementation.
- No direct client coupling to PostgreSQL or persistence records.
- No production deployment or public network exposure.

## Acceptance criteria

- [x] Contract document defines the current `/v1/tenancy` route and DTO boundary.
- [x] Clients are explicitly decoupled from PostgreSQL, SQLite, snapshots, and SQL records.
- [x] Focused tests cover authentication, authorization, tenant scoping, stable errors, body limits, and audit append-only behavior.
- [x] HTTP package tests, Clippy, formatting, Markdown validation, and diff checks pass.

## Evidence

- `cargo test -p plaesy-interface-http --locked tenancy:: -- --test-threads=1` — 16 passed.
- `cargo clippy -p plaesy-interface-http --all-targets --locked -- -D warnings` — passed.
- `cargo fmt --all -- --check` — passed.
- `target/debug/plaesy.exe validate markdown docs/platform/contracts/tenancy-http-api-v1.md --no-baseline` — passed.
- `git diff --check` — passed.
- Contract: `docs/platform/contracts/tenancy-http-api-v1.md`.
