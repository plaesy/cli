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
- Tasks in a vault: `PLAESY_VAULT_ROOT` (env, or top-level key in `~/.plaesy/config.toml`; env wins) plus `PLAESY_PROJECT_KEY` (top-level key in `<repo>/.plaesy/config.toml`) select `<vault>/projects/<key>` as the `.plaesy` folder. Without both keys the repo's `.plaesy/` is used. Code: `crates/plaesy/support/tasks/src/tasks/location.rs`; CLI wiring in `crates/plaesy/interface/cli/src/cli/common.rs::tasks_location`. Documented in `docs/commands/tasks.md`. Branch `ao/plaesy-root-vault/root`, not yet a PR.
- Gap analysis Plaesy terhadap 14 produk audit: `.plaesy/audits/plaesy/gaps/` (revisi `aa54a183`). Status `sebagian` diverifikasi ke `crates/`, `belum` diklasifikasi per kategori. Keputusan untuk pemilik ada di `gaps/README.md`.

Still open:

1. Real Keycloak: waiting for issuer URL, client ID, and audience from the owner.
2. Integration of web, desktop, and mobile clients with the tenancy routes.
3. Chat and realtime (WebSocket for chat, SSE for notifications). Not built yet.
4. Root cause of the flaky `concurrent_workers_claim_a_task_only_once`: not found yet.
5. Third-party accounts (chat, Slack, Telegram), audio devices, and UI on real devices: needs owner access.
6. Multi-instance concurrency for tenancy writes (currently the whole state is rewritten per request).
7. Rate limiting and request logging for tenancy routes.
8. Vault keys: `plaesy validate`, `plaesy chat` (its own task scan in `chat_tasks.rs`), `notify`, `sessions`, and other commands that call `find_root()` still read the repository's `.plaesy/`. Validation receipts stay in the repository. Decide whether these should follow `PLAESY_VAULT_ROOT`.
9. Authorization (branch `ao/authz-cli/root`; gap register FTR-AUTHZ on `origin/ao/gap-analysis/root`). Done: decisions persist to `<root>/.plaesy/audit.log`; project roles owner and operator with run-control rules (spec section 12); run owner recorded and migrated on open; `plaesy run submit|start|cancel` and `plaesy principal add|set-role` check authz on every command. Still open: (001) tool requests have no binary entry point, so `check` is not called for them; (002 follow-up) identity is self-declared on the CLI (T13), not authenticated; VS-16 correlation ids (task_id, run_id) are not in the audit record; BUG-RUN-001 (append after a torn tail) is refused in the run CLI but still open for other writers.

## How to run and test

- Server: see `docs/platform/server-tenancy-auth.md` (variables `PLAESY_TENANCY_DB`, `PLAESY_OIDC_ISSUER`, `PLAESY_OIDC_AUDIENCE`, `PLAESY_TLS_CERT`, `PLAESY_TLS_KEY`).
- PostgreSQL tests: set `PLAESY_TEST_POSTGRES_URL` to a test database. Local database: FlyEnv PostgreSQL 17.11, database `plaesy_test`. Services are started through the FlyEnv MCP server.
- Windows: if the build fails with `LNK1318` or `LNK1140`, use `CARGO_PROFILE_DEV_DEBUG=0`. If you see `can't find crate` or `os error 112`, delete `target/debug` and rebuild.

## Working rules

- Make the call yourself for technical matters that already have a default, and record the assumptions. Do not wait on matters that need owner access or a decision from the owner.
- Never write tokens, passwords, or private keys into the repo. Test certificates and keys live in `~/.plaesy/tls` and `crates/plaesy/interface/http/src/testdata/auth` (test keys, not used outside tests).
- For every user-visible change: update `CHANGELOG.md` and the related docs.
