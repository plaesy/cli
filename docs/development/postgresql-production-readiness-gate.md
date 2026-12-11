# PostgreSQL production readiness gate

This gate is the release evidence contract for shared and production tenancy
runtime. It preserves PostgreSQL as the production persistence strategy and does
not authorize deployment, data migration, public exposure, or external effects.

A gate is **verified** only when its named receipt is present for the intended
release and environment. Documentation, compile evidence, or a local test does
not substitute for unavailable target-environment evidence. Unknown or blocked
gates keep the task in `review`.

## Release rule

Production remains unavailable while any required gate is `UNKNOWN`, `BLOCKED`,
or missing its receipt. External effects remain disabled until every required
gate below is verified by an authorized reviewer. Local integration tests may
use the FlyEnv-managed PostgreSQL instance for development only; FlyEnv is not
a production deployment or production receipt.

## Required gates

### 1. Runtime selection

- PostgreSQL is selected explicitly for shared and production tenancy runtime.
- No silent SQLite, in-memory, or other fallback is permitted in production.
- Configuration parsing and backend consumption are tested without logging
  credentials or credential-bearing URLs.

**Receipt:** runtime-selection task evidence, focused configuration tests, and
an environment configuration review naming PostgreSQL as the selected backend.

**Current evidence:** implementation and focused tests are recorded by
`high_feature-wire-postgres-runtime-selection`. This gate is locally evidenced;
production deployment is not claimed.

### 2. Schema migration

- The release contains a versioned migration and compatibility statement.
- Fresh initialization, supported forward upgrade, unsupported version,
  partial-schema, and checksum-mismatch behavior are tested.
- Production migrations run as an explicit release step before application code
  that requires them.
- No destructive automatic rollback is used.

**Receipt:** migration test output, migration status, release ordering, and
reviewed compatibility statement for the release.

**Current evidence:** the PostgreSQL migration lifecycle task and focused tests
cover the adapter behavior. A production migration execution receipt is not
claimed here.

### 3. Tenancy isolation

- Tenant context is required at the service boundary for shared-data operations.
- Cross-tenant reads and writes are denied against the real PostgreSQL adapter.
- Audit records remain append-only through the application contract.
- Database isolation is defense-in-depth; application/service authorization is
  authoritative.

**Receipt:** focused PostgreSQL tenancy-isolation test output and review of the
service authorization boundary.

**Current evidence:** `high_feature-add-postgres-tenancy-isolation-tests` is
recorded as done. The gate does not imply production traffic verification.

### 4. HTTP contract

- Clients use the versioned HTTP API and never access PostgreSQL directly.
- Tenant identity and authorization outcomes are represented by the frozen HTTP
  contract, including denial of cross-tenant access.
- Contract tests pass for the supported tenancy routes and error outcomes.

**Receipt:** versioned HTTP contract, focused contract-test output, and edge
configuration review showing HTTPS through the approved reverse proxy or
 equivalent.

**Current evidence:** `high_chore-freeze-tenancy-http-api-contract` is recorded
as done. Edge deployment evidence is not claimed.

### 5. Backup and restore

- Backups are encrypted, access-controlled, and stored outside the application
  host according to the approved deployment profile.
- A non-empty backup passes checksum and format/list verification.
- The backup restores into an isolated disposable database without overwriting
  the source.
- Row counts or a known tenancy snapshot and audit continuity reconcile after
  restore.
- Retention, RPO, and RTO are measured and recorded; they are not inferred from
  code or documentation.

**Receipt:** target-environment backup health, backup checksum and listing,
disposable restore output, adapter tests against the restored database,
reconciliation result, cleanup result, and approved retention/RPO/RTO record.
Development-only FlyEnv health may support a local drill but cannot substitute
for this production receipt.

**Current evidence:** backup artifact integrity and focused migration tests are
recorded in `high_chore-verify-postgres-backup-restore-and-migration-recovery`.
Development-only FlyEnv verified PostgreSQL 17.11 was running before the local
artifact drill, and the custom-format dump/checksum/list checks passed.
Disposable restore remains unavailable because the current role lacks `CREATEDB`;
no production backup lifecycle, restore, retention, RPO, or RTO claim is made.

### 6. Secrets

- Database credentials are injected at runtime through approved OS, deployment,
  or secret-manager facilities.
- Passwords, credential-bearing URLs, secret values, and authorization headers
  never appear in Git, task files, project bodies, logs, receipts, test fixtures,
  or binaries.
- The application role is least privilege and is not a superuser.

**Receipt:** deployment secret-reference review, redaction/log review, and a
role privilege review that records the principal and permissions without
recording secret material.

**Current evidence:** repository policy and runtime-selection behavior document
this boundary. Deployment secret-manager and role-review receipts are not
available; this gate remains unverified.

### 7. Private database network exposure

- PostgreSQL binds only to the approved private network boundary.
- PostgreSQL is never directly exposed to the public internet.
- TLS, authentication, and the approved deployment boundary are present before
  any exception to local-only binding is considered.
- Clients reach the service through HTTPS and do not connect to PostgreSQL.

**Receipt:** deployment network policy, listener/binding inspection, firewall or
security-group review, and an approved HTTPS edge configuration.

**Current evidence:** the production baseline documents private-only PostgreSQL
and HTTPS at the edge. No deployment listener or firewall receipt is available;
this gate remains unverified.

### 8. Rollback and recovery authority

- Application rollback and schema rollback are separate operations.
- The release owner and incident authority for restore, rollback, and data-loss
  decisions are named before enablement.
- Recovery uses a verified backup and an isolated restore path; automatic
  destructive rollback is not permitted.
- The recovery decision records the selected backup, authorization, observed
  impact, reconciliation, and follow-up migration work.

**Receipt:** approved rollback/recovery runbook, named authority, restore
approval path, and a completed recovery drill or explicit target-environment
receipt.

**Current evidence:** the repository documents the separation of application
rollback from schema recovery and the backup/restore procedure. Named authority
and live recovery receipts are not present; this gate remains unverified.

### 9. External-effects enablement

- External effects are disabled by default for production until gates 1–8 are
  verified.
- Enabling effects requires an explicit approved release decision referencing
  the completed receipts.
- A failed, expired, or revoked receipt disables effects again; it does not
  silently fall back to a different database or authorization path.

**Receipt:** release approval naming the verified gate receipts and the exact
external-effects configuration, plus a post-enable audit check.

**Current evidence:** the production baseline explicitly keeps external effects
disabled until migration, isolation, recovery, and release gates pass. No
production enablement is claimed.

## Evidence record

| Gate | Current state | Evidence boundary |
| --- | --- | --- |
| Runtime selection | Locally evidenced | No deployment claim |
| Schema migration | Locally evidenced | No production execution claim |
| Tenancy isolation | Locally evidenced | No production traffic claim |
| HTTP contract | Locally evidenced | No edge deployment claim |
| Backup/restore | Blocked | `CREATEDB` blocks local restore; FlyEnv is development-only |
| Secrets | Documented, unverified | Deployment secret and role receipts required |
| Private DB network | Documented, unverified | Listener and firewall receipts required |
| Rollback/recovery authority | Documented, unverified | Named authority and drill receipt required |
| External effects | Disabled | Explicit approval required after gates 1–8 |

## Safety boundary

Do not start or stop PostgreSQL manually, change database permissions
implicitly, persist credentials, restore over a source database, expose the
private database publicly, or enable external effects to compensate for missing
receipts. The current evidence supports review only, not deployment readiness.
