# Context: Plaesy CLI (updated 2026-12-01)

Read `docs/platform/remaining-gaps.md` (section "Status terbaru" / latest status) first before doing anything else.

## Status

Done and verified:

- Tenancy model (organization > workspace > project, roles per feature, feature status `active` / `maintenance` / `disabled`, super admin, multi-tenant). Code: `crates/plaesy/domain/identity/src/tenancy/`. ADR 0012 accepted by the owner.
- Relational PostgreSQL storage. Code: `crates/plaesy/adapter/tenancy-postgres/`.
- Tenancy HTTP routes. Code: `crates/plaesy/interface/http/src/tenancy.rs`.
- OIDC authentication: RS256/ES256 JWT verification, JWKS from discovery, automatic refresh (periodic and on a new `kid`). Code: `crates/plaesy/interface/http/src/auth.rs`. Tested with a local static issuer, including key rotation.
- HTTPS (rustls) with `PLAESY_TLS_CERT` and `PLAESY_TLS_KEY`. Non-loopback bind without TLS is rejected.
- Operator document: `docs/platform/server-tenancy-auth.md`.

Still open:

1. Real Keycloak: waiting for issuer URL, client ID, and audience from the owner.
2. Integration of web, desktop, and mobile clients with the tenancy routes.
3. Chat and realtime (WebSocket for chat, SSE for notifications). Not built yet.
4. Root cause of the flaky `concurrent_workers_claim_a_task_only_once`: not found yet.
5. Third-party accounts (chat, Slack, Telegram), audio devices, and UI on real devices: needs owner access.
6. Multi-instance concurrency for tenancy writes (currently the whole state is rewritten per request).
7. Rate limiting and request logging for tenancy routes.
8. Authorization (branch `ao/authz-cli/root`, gap register FTR-AUTHZ on `origin/ao/gap-analysis/root`): decisions persist to `<root>/.plaesy/audit.log` (`AuthzAuditLog::in_project`), tested. Still open, pending owner decisions: (001) no binary entry point calls `authz::check` for tool requests, run start, or run cancel; (003) start and cancel do not check the run owner, and no run-control grant form is defined, so cross-principal control within a project is undecided. Cross-project denial already holds.

## How to run and test

- Server: see `docs/platform/server-tenancy-auth.md` (variables `PLAESY_TENANCY_DB`, `PLAESY_OIDC_ISSUER`, `PLAESY_OIDC_AUDIENCE`, `PLAESY_TLS_CERT`, `PLAESY_TLS_KEY`).
- PostgreSQL tests: set `PLAESY_TEST_POSTGRES_URL` to a test database. Local database: FlyEnv PostgreSQL 17.11, database `plaesy_test`. Services are started through the FlyEnv MCP server.
- Windows: if the build fails with `LNK1318` or `LNK1140`, use `CARGO_PROFILE_DEV_DEBUG=0`. If you see `can't find crate` or `os error 112`, delete `target/debug` and rebuild.

## Working rules

- Make the call yourself for technical matters that already have a default, and record the assumptions. Do not wait on matters that need owner access or a decision from the owner.
- Never write tokens, passwords, or private keys into the repo. Test certificates and keys live in `~/.plaesy/tls` and `crates/plaesy/interface/http/src/testdata/auth` (test keys, not used outside tests).
- For every user-visible change: update `CHANGELOG.md` and the related docs.
