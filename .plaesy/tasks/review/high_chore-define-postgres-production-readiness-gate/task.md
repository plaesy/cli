---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Define PostgreSQL production readiness gate
phase: verify
status: review
---

# Define PostgreSQL production readiness gate

## Goal

Define an evidence-backed release gate for PostgreSQL shared and production
tenancy without claiming deployment, live restore, or external-effects evidence
that is unavailable.

## Scope

- Record required evidence for runtime selection, schema migration, tenancy
  isolation, and the versioned HTTP contract.
- Record required operational evidence for backup/restore, secrets, private
  database network exposure, rollback/recovery authority, and external-effects
  enablement.
- Preserve PostgreSQL as the production persistence strategy and keep local
  SQLite/in-memory paths explicit local/test adapters only.
- Keep production external effects disabled until all required receipts are
  verified by an authorized reviewer.
- Keep the task in `review` while any required evidence is missing or blocked.

## Non-goals

- No deployment, production cutover, public hosting, or data migration.
- No live FlyEnv lifecycle operation when the capability is unavailable.
- No live backup/restore claim when disposable database creation is blocked.
- No secret-manager mutation, credential persistence, permission escalation, or
  manual PostgreSQL lifecycle operation.
- No change to the PostgreSQL strategy or application persistence boundary.
- No commit or push as part of this task.

## Acceptance criteria

- [x] A documentation gate names all nine required areas: runtime selection,
  schema migration, tenancy isolation, HTTP contract, backup/restore, secrets,
  private database network exposure, rollback/recovery authority, and
  external-effects enablement.
- [x] Each gate defines a pass condition, required receipt, and explicit
  evidence boundary without converting unavailable evidence into a claim.
- [x] Existing local evidence is linked to the runtime, migration, tenancy, HTTP,
  and backup/recovery work without claiming production acceptance.
- [x] The backup/restore gate records the current `CREATEDB` and FlyEnv lifecycle
  blockers and keeps live restore evidence unverified.
- [x] The gate states that PostgreSQL remains the production strategy, clients
  use the HTTP boundary, and external effects stay disabled until approval.
- [x] A local task contract validates the task, documentation, focused checks,
  formatting, and diff whitespace.
- [ ] Deployment secret, private-network, rollback-authority, and external-effects
  receipts are verified for a target environment.
- [ ] Live FlyEnv health and disposable restore receipts are verified.

## Evidence / receipts

- Documentation: `docs/development/postgresql-production-readiness-gate.md`.
- Runtime selection: `.plaesy/tasks/done/high_feature-wire-postgres-runtime-selection/`.
- Schema migration: `.plaesy/tasks/done/high_chore-define-postgres-schema-migration-lifecycle/`.
- Tenancy isolation: `.plaesy/tasks/done/high_feature-add-postgres-tenancy-isolation-tests/`.
- HTTP contract: `.plaesy/tasks/done/high_chore-freeze-tenancy-http-api-contract/`.
- Backup/recovery: `.plaesy/tasks/review/high_chore-verify-postgres-backup-restore-and-migration-recovery/`.
- `cargo fmt --all -- --check` — required local formatting check.
- Focused PostgreSQL adapter tests and Clippy — required local checks; live
  database execution remains environment-dependent.
- Markdown validation of the gate and task files — required documentation check.
- `git diff --check` — required whitespace check.

## Blockers

- The current role lacks `CREATEDB`, so no disposable restore database can be
  created without an authorized permission change. Do not change it implicitly.
- FlyEnv MCP health before the artifact drill is now verified, but post-drill
  lifecycle and disposable-restore receipts remain unavailable.
- No target deployment receipts establish secret injection, private network
  exposure, named rollback/recovery authority, or external-effects approval.

Until those receipts are supplied and reviewed, this task remains in `review` and
production external effects remain disabled.
