# PostgreSQL Runtime and Production Baseline

**Status:** approved direction from the product owner on 2026-12-10. The baseline is intended to avoid a later technology-stack or persistence-strategy rewrite. It does not authorize public deployment or production data migration by itself.

## Decision

Plaesy lets the operator select SQLite or PostgreSQL explicitly for tenancy persistence. SQLite is the default development/local path to keep end-to-end feedback fast; PostgreSQL remains the authoritative backend for shared and production tenancy data. The domain remains persistence-neutral; the service layer owns the tenancy port; each adapter owns its SQL, migrations, transactions, and recovery behavior.

Local development uses a persistent SQLite tenancy file by default when selected explicitly. PostgreSQL integration tests run against a FlyEnv-managed PostgreSQL instance. SQLite is not silently substituted for PostgreSQL in shared or production mode.

## Fixed baseline

| Area | Decision |
|---|---|
| Production persistence | PostgreSQL |
| Shared deployment | PostgreSQL required |
| Local-only mode | SQLite is the fast persistent development path; in-memory remains test-only |
| Adapter selection | User/operator selects `sqlite:` or `postgresql://`; no silent fallback in shared/production mode |
| Domain boundary | Domain crates do not depend on PostgreSQL or other I/O |
| Application boundary | Service ports select adapters; interfaces consume service contracts |
| Database roles | Application uses a least-privilege role; no superuser |
| Tenant authority | Service/application authorization is authoritative; database isolation is defense-in-depth |
| Network | PostgreSQL private-only; never directly exposed to the public internet |
| API exposure | HTTPS through a reverse proxy or equivalent edge |
| Client boundary | Web and mobile use the versioned HTTP API; neither accesses PostgreSQL directly |
| Secrets | Runtime injection through environment/OS/deployment secret storage; never Git, task files, Project bodies, logs, or binaries |
| Migrations | Explicit release step; forward-compatible expand/contract; no destructive automatic rollback |
| Recovery | Restore from verified backup is the recovery path for destructive schema/data failure |
| External effects | Disabled until migration, isolation, recovery, and release gates pass |
| Project visibility | Internal delivery Project remains private; unfinished work stays draft |

## Migration policy

1. Every schema change has a versioned migration and a compatibility statement.
2. Production migrations run before the application version that requires them.
3. Destructive changes use expand/contract and a later cleanup migration.
4. Startup fails closed when the schema version is unsupported or partially applied.
5. Application rollback and schema rollback are separate operations.
6. No migration is declared production-ready without a fresh-database test, upgrade test, failure test, and recovery evidence.

## Backup and recovery policy

Backups must be encrypted, access-controlled, and restorable into an isolated database. The release gate requires row-count/checksum reconciliation and audit-continuity verification after restore. Retention, RPO, and RTO are deployment-specific operational parameters, but they must be measured and recorded before production enablement rather than guessed in code.

## Security and tenancy policy

- Tenant context is required at the service boundary for shared data operations.
- Cross-tenant reads and writes are denied by tests against the real PostgreSQL adapter.
- Audit records are append-only from the application contract.
- Database credentials are separate from user identity and are not represented as application users.
- Public network binding remains refused unless authentication, TLS, and the approved deployment boundary are present.

## Explicitly not authorized by this decision

This baseline does not by itself authorize:

- public hosting;
- a specific cloud provider;
- a specific secret manager;
- production cutover or incumbent shutdown;
- a final RPO/RTO number;
- external user migration;
- automatic data deletion;
- unreviewed third-party identity provider integration.

Those are release execution details that must be evidenced against the baseline. They must not cause a change of database technology or application persistence strategy.

## Verification reference

The implementation plan is `.hermes/plans/2026-12-10_113500-postgresql-runtime-and-delivery.md`. Local FlyEnv setup and integration-test procedure are documented in `docs/development/postgresql-flyenv.md`.
