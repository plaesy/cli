# PostgreSQL Runtime and Delivery Plan

> **For Hermes:** Implement this plan task-by-task with dependency-aware verification. Keep unfinished work private in the GitHub Project.

**Goal:** Wire the verified PostgreSQL tenancy adapter into the application boundary, prove isolation and migration recovery, and establish an API-ready persistence contract without committing secrets or choosing an unapproved production deployment.

**Architecture:** Keep domain crates independent of I/O. Select PostgreSQL through an explicit runtime configuration in the service/interface layer, while retaining deterministic in-memory or SQLite test doubles. Treat migrations, backup/restore, and deployment as separate operational contracts; do not infer production settings from the local FlyEnv setup.

**Tech Stack:** Rust workspace, `plaesy-service`, `plaesy-adapter-tenancy-postgres`, PostgreSQL 17.11 managed locally through FlyEnv MCP, `cargo test --locked`, Markdown validation, GitHub private Project drafts.

---

## Scope and gates

- Local PostgreSQL lifecycle is managed through FlyEnv MCP only.
- Local integration database: `plaesy_integration`; local role: `plaesy_test`.
- No password, token, connection string with credentials, or absolute local path goes into Git or Project content.
- Project items remain private draft items with `Public Ready = No`.
- A task cannot move to Done until its contract command passes and the exact Project item is read back.
- Production deployment, external network exposure, secret provider, backup retention, and cutover remain explicit decisions, not defaults.

## Dependency order

```text
PG-RUNTIME-001
    -> PG-SCHEMA-002
    -> PG-ISOLATION-003
PG-RUNTIME-001 + PG-SCHEMA-002
    -> PG-RECOVERY-004
PG-RUNTIME-001 + PG-ISOLATION-003
    -> API-TENANCY-005
PG-RECOVERY-004 + API-TENANCY-005
    -> RELEASE-PG-006
```

### Task 1: Wire explicit PostgreSQL runtime selection

**Plaesy Task ID:** `high_feature-wire-postgres-runtime-selection`

**Objective:** Select the tenancy persistence adapter through explicit configuration and expose a typed startup failure for invalid PostgreSQL configuration.

**Files to inspect/change:** `crates/plaesy/service/`, `crates/plaesy/interface/cli/`, `crates/plaesy/interface/http/`, existing adapter configuration modules and tests.

**Acceptance:**

- Configuration parsing is separate from connection construction.
- PostgreSQL is opt-in and does not silently replace existing local test doubles.
- No credentials are hardcoded.
- Unit tests cover missing, malformed, and valid configuration.
- An integration test proves the configured adapter is actually selected.

**Verification:** `cargo test -p <affected-crate> --locked`, Clippy with `-D warnings`, and the PostgreSQL integration test with `PLAESY_TEST_POSTGRES_URL` set only in the process environment.

### Task 2: Define versioned schema and migration lifecycle

**Plaesy Task ID:** `high_chore-define-postgres-schema-migration-lifecycle`

**Objective:** Establish a versioned migration boundary with startup compatibility checks and deterministic failure behavior.

**Files to inspect/change:** `crates/plaesy/adapter/tenancy-postgres/`, migration resources or the workspace migration convention, `docs/development/postgresql-flyenv.md`, and task evidence.

**Acceptance:**

- A fresh database can be initialized deterministically.
- An older supported schema can migrate forward.
- An unsupported or partially applied version fails without silently continuing.
- Migration status is observable without exposing secrets.
- Tests cover fresh, upgrade, and failure paths.

**Verification:** adapter migration tests against `plaesy_integration`, format, Clippy, and Markdown validation.

### Task 3: Prove tenancy isolation and append-only audit behavior

**Plaesy Task ID:** `high_feature-add-postgres-tenancy-isolation-tests`

**Objective:** Prove that organization, workspace, project, and audit boundaries hold in the real PostgreSQL adapter.

**Files to inspect/change:** `crates/plaesy/adapter/tenancy-postgres/tests/store_test.rs`, service tenancy port tests, and adapter implementation.

**Acceptance:**

- Cross-tenant reads and writes are denied.
- Workspace/project boundary violations are denied.
- Audit records are append-only and preserve the actor/action/result context.
- Duplicate requests are deterministic or explicitly rejected.
- Tests run against a clean FlyEnv-managed integration database.

**Verification:** focused PostgreSQL integration tests plus the existing service boundary tests.

### Task 4: Add backup, restore, and migration-recovery evidence

**Plaesy Task ID:** `high_chore-verify-postgres-backup-restore-and-migration-recovery`

**Objective:** Prove that a PostgreSQL persistence failure can be recovered without claiming production readiness.

**Files to inspect/change:** operational documentation under `docs/`, task evidence, and any repository-supported backup/restore scripts.

**Acceptance:**

- Backup artifact format and ownership are documented.
- Restore into an isolated database is demonstrated.
- Row counts/checksums and audit continuity reconcile after restore.
- Failed migration recovery and rollback boundary are documented.
- Retention, encryption, secret handling, and production ownership remain marked `UNKNOWN` until approved.

**Verification:** reproducible local drill using FlyEnv-managed PostgreSQL and a sanitized evidence report.

### Task 5: Freeze the tenancy HTTP/API boundary

**Plaesy Task ID:** `high_chore-freeze-tenancy-http-api-contract`

**Objective:** Define an API contract that allows web and mobile clients to consume tenancy operations without coupling them to PostgreSQL tables.

**Files to inspect/change:** `crates/plaesy/interface/http/`, DTO crates, service ports, and API documentation.

**Acceptance:**

- Requests use stable DTOs and IDs, not database models.
- Authorization failures and validation errors have stable response semantics.
- Idempotency and audit behavior are documented.
- Contract tests run without requiring a production deployment.
- Web/mobile implementation remains downstream of this contract.

**Verification:** HTTP contract tests, service boundary tests, and Markdown validation.

### Task 6: Define production readiness and release gate

**Plaesy Task ID:** `high_chore-define-postgres-production-readiness-gate`

**Objective:** Convert the verified local persistence path into an explicit release checklist without guessing deployment decisions.

**Files to inspect/change:** `.plaesy/decisions.md`, `docs/platform/decisions/`, release/deployment documentation, and the corresponding task contract.

**Acceptance:**

- Target deployment, network exposure, secret manager, TLS, backup retention, rollback owner, observability, and SLO thresholds are each decided or explicitly blocked.
- No production external effect is enabled by local success.
- Release gate requires migration, isolation, recovery, and API evidence.
- GitHub Project status and local task status are reconciled before completion.

**Verification:** task validation with current receipts, fresh GitHub Project read-back, and a release-readiness review.

## Suggested execution protocol

1. Reconcile each Project item by `Plaesy Task ID` before creating or editing.
2. Implement one dependency-ready task at a time.
3. Write the failing test before implementation for code-producing tasks.
4. Run the exact contract command and focused tests.
5. Update local evidence and move lifecycle state only after verification.
6. Read the exact Project item back after every status mutation.
7. Keep the Project private and leave `Public Ready = No`.
