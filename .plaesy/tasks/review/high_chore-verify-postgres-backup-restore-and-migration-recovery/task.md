---
spec: plaesy-agent-platform
topic: postgresql-runtime-delivery
title: Verify PostgreSQL backup restore and migration recovery
phase: verify
status: review
---

# Verify PostgreSQL backup restore and migration recovery

## Goal

Provide an evidence-backed, disposable PostgreSQL backup/restore drill and
forward migration recovery evidence for the tenancy adapter without claiming
live recovery when FlyEnv-managed PostgreSQL is unavailable.

## Scope

- Verify backup artifact integrity with a custom-format dump, checksum, and
  `pg_restore --list`.
- Restore into a disposable database and run the focused tenancy adapter tests.
- Verify forward recovery from the supported legacy marker and fail-closed
  behavior for unsupported, partial, and checksum-mismatched schemas.
- Record compile/test evidence separately from live FlyEnv evidence.

## Non-goals

- No production scheduler, remote backup store, HA, retention policy, RPO/RTO,
  or deployment rollback claim.
- No manual PostgreSQL lifecycle operation and no credential persistence.
- No commit or push as part of this task.

## Acceptance criteria

- [ ] FlyEnv MCP reports the PostgreSQL service healthy before the drill and
  verifies the service state after the drill.
- [ ] A non-empty custom-format backup passes checksum verification and
  `pg_restore --list`.
- [ ] The backup restores successfully into a disposable database and the
  focused adapter tests pass against the restored database.
- [x] The focused migration test covers fresh initialization, version `0`
  forward recovery, unsupported versions, partial schemas, and checksum
  mismatch fail-closed behavior.
- [x] Operational commands, safety boundaries, and evidence requirements are
  documented without credentials.
- [ ] Live recovery receipts are recorded; otherwise the blocker is explicit
  and this task remains in `review`.

## Evidence / receipts

- Documentation: `docs/development/postgresql-backup-restore-recovery.md`.
- Test: `crates/plaesy/adapter/tenancy-postgres/tests/store_test.rs`.
- `cargo fmt --all -- --check` — passed.
- `cargo clippy -p plaesy-adapter-tenancy-postgres --all-targets --locked -- -D warnings` — passed.
- `cargo test -p plaesy-adapter-tenancy-postgres --locked --test store_test -- --test-threads=1 --nocapture` — compiled; 3 tests returned `ok` after explicitly skipping because the URL was unset.
- `PLAESY_TEST_POSTGRES_URL='postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration' cargo test -p plaesy-adapter-tenancy-postgres --locked --test store_test -- --test-threads=1 --nocapture` — 3 tests passed against the supplied process-local URL, including checksum-mismatch fail-closed coverage.
- FlyEnv PostgreSQL 17.11 client binaries were found at the installed FlyEnv path. `pg_dump --format=custom` completed, checksum verification returned `OK`, and `pg_restore --list` succeeded. The dump was removed from the scratch directory after inspection.
- FlyEnv MCP `service_status(postgresql)` verified PostgreSQL 17.11 was running before the artifact drill. No lifecycle mutation was performed.
- Disposable restore was blocked at `createdb`: role `plaesy_test` lacks `CREATEDB` permission. No permission was changed implicitly and no restore was attempted over the source database.
- `cargo run --locked -- validate markdown docs/development/postgresql-backup-restore-recovery.md .plaesy/tasks/review/high_chore-verify-postgres-backup-restore-and-migration-recovery/task.md --no-baseline` — passed after adding the required final newline.
- `git diff --check` — passed for changed files.
- Live FlyEnv backup/restore evidence — not verified; FlyEnv MCP lifecycle capability and disposable restore permission are unavailable in this agent environment.

## Blocker

The current agent tool surface has no FlyEnv MCP lifecycle capability. The
installed FlyEnv PostgreSQL client binaries were available, but the disposable
restore role lacks `CREATEDB`; FlyEnv lifecycle health and post-drill state
therefore remain unverified. Do not start or stop PostgreSQL manually, change
permissions implicitly, or mark restore as verified. Compile/test and backup
artifact evidence remain valid independently.
