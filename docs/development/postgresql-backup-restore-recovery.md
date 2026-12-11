# PostgreSQL backup, restore, and migration recovery

This runbook covers the PostgreSQL tenancy adapter only. It does not claim a
production backup scheduler, remote retention policy, HA, or an RPO/RTO.

## Safety boundaries

- PostgreSQL lifecycle is managed by FlyEnv MCP. Do not use `pg_ctl`, service
  managers, Docker, or manual start/stop commands for the FlyEnv instance.
- Use a disposable database for restore drills. Never restore over the source
  database.
- The integration URL is process-local and non-secret:
  `postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration`.
- Do not put passwords, credential-bearing URLs, dump files, or environment
  files in the repository or task receipts.

## Backup artifact integrity

Run these commands from a disposable working directory after the FlyEnv MCP
reports PostgreSQL as running and healthy:

```sh
umask 077
mkdir -p "$TMPDIR/plaesy-pg-drill"
cd "$TMPDIR/plaesy-pg-drill"

pg_dump --format=custom --no-owner --no-privileges \
  --file=plaesy-integration.dump \
  'postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration'
sha256sum plaesy-integration.dump > plaesy-integration.dump.sha256
sha256sum --check plaesy-integration.dump.sha256
pg_restore --list plaesy-integration.dump > plaesy-integration.dump.contents
test -s plaesy-integration.dump
test -s plaesy-integration.dump.contents
```

Evidence required for a passing artifact-integrity check:

- `sha256sum --check` reports `OK`.
- `pg_restore --list` succeeds and lists `schema_migrations` plus the tenancy
  tables.
- The dump and checksum are created outside the repository and are removed
  after the drill.

## Restore into a disposable database

Create the target database through the FlyEnv-managed PostgreSQL connection,
not by starting another PostgreSQL server. The role used for the drill must be
allowed to create a database; if it is not, record that as a blocker rather
than changing permissions implicitly.

```sh
createdb 'postgresql://plaesy_test@127.0.0.1:5432/plaesy_restore_drill'
sha256sum --check plaesy-integration.dump.sha256
pg_restore --exit-on-error --no-owner --no-privileges \
  --dbname='postgresql://plaesy_test@127.0.0.1:5432/plaesy_restore_drill' \
  plaesy-integration.dump

PLAESY_TEST_POSTGRES_URL='postgresql://plaesy_test@127.0.0.1:5432/plaesy_restore_drill' \
  cargo test -p plaesy-adapter-tenancy-postgres --locked --test store_test \
  -- --test-threads=1 --nocapture
```

The restore is accepted only when `pg_restore` exits zero, the checksum still
matches, and the adapter tests pass against the restored database. Compare the
row counts or a known tenancy snapshot before deleting the target database.
Then remove the disposable database through the FlyEnv-supported database
operation and verify its absence through FlyEnv MCP.

For the local FlyEnv drill used by the task validator, run the repository
script. It creates a uniquely named disposable database, restores the dump,
runs the adapter tests, and removes the database in a shell trap:

```sh
bash scripts/verify-postgres-recovery.sh
```

## Forward migration recovery

The adapter records schema version and checksum in `schema_migrations` and
applies the current schema in one transaction. The recovery drill uses a
disposable database:

1. Start with an empty database and run the adapter tests. Confirm the current
   schema version is recorded.
2. Recreate the database with a version `0` migration marker and no tenancy
   tables. Opening the adapter must apply the current schema and advance to
   `SCHEMA_VERSION`.
3. Recreate the database with an unsupported version. Opening the adapter must
   fail closed and leave the schema untouched.
4. Recreate the database with only one tenancy table and a version `0` marker.
   Opening the adapter must fail closed as partially applied.
5. Recreate the database with `SCHEMA_VERSION` and a wrong checksum. Opening
   the adapter must fail closed as partially applied.

The focused Rust test encodes steps 1–5 and is the compile/test evidence:

```sh
PLAESY_TEST_POSTGRES_URL='postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration' \
  cargo test -p plaesy-adapter-tenancy-postgres --locked --test store_test \
  -- --test-threads=1 --nocapture
```

The test resets only the named disposable database. It must not be run against
an application database.

## Evidence boundary

| Check | Evidence state | Required receipt |
| --- | --- | --- |
| Backup dump is non-empty, checksummed, and listable | Verified locally through FlyEnv PostgreSQL 17.11 | Exact command, exit code, checksum result, and dump listing summary |
| Restore into disposable PostgreSQL database | Verified locally through FlyEnv PostgreSQL 17.11 | Disposable database created with the existing local administrative role; restore exit code and adapter test result |
| Version `0` advances to current schema | Test-covered; live execution UNKNOWN | Focused test output and live FlyEnv receipt if available |
| Unsupported/partial/checksum-mismatched state fails closed | Test-covered; live execution UNKNOWN | Focused test output and live FlyEnv receipt if available |
| Production backup scheduling, retention, HA, RPO/RTO | UNKNOWN | Requires an approved deployment profile and separate operational artifacts |
