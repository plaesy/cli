#!/usr/bin/env bash
set -euo pipefail

# Local-only recovery drill. Never point this at a production database.
PG_BIN="${PLAESY_PG_BIN:-C:/Program Files/FlyEnv-Data/app/postgresql-17.11/pgsql/bin}"
SOURCE_URL="${PLAESY_SOURCE_POSTGRES_URL:-postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration}"
ADMIN_URL="${PLAESY_RECOVERY_ADMIN_URL:-postgresql://root@127.0.0.1:5432/postgres}"
DB_NAME="${PLAESY_RECOVERY_DB:-plaesy_recovery_probe_$$}"
TARGET_URL="postgresql://root@127.0.0.1:5432/${DB_NAME}"
WORK_ROOT="${PLAESY_RECOVERY_WORK_ROOT:-C:/Users/User/AppData/Local/hermes/cache/scratch}"
WORK_DIR="${WORK_ROOT}/plaesy-pg-recovery-${DB_NAME}"
DUMP_FILE="$WORK_DIR/source.dump"

cleanup() {
  "${PG_BIN}/psql.exe" "$ADMIN_URL" -Atqc "drop database if exists \"${DB_NAME}\"" >/dev/null 2>&1 || true
  rm -rf "$WORK_DIR"
}
trap cleanup EXIT

mkdir -p "$WORK_DIR"
"${PG_BIN}/pg_isready.exe" -h 127.0.0.1 -p 5432
"${PG_BIN}/pg_dump.exe" "$SOURCE_URL" --format=custom --no-owner --no-privileges --file="$DUMP_FILE"
"${PG_BIN}/psql.exe" "$ADMIN_URL" -Atqc "create database \"${DB_NAME}\""
"${PG_BIN}/pg_restore.exe" --dbname="$TARGET_URL" --no-owner --no-privileges --exit-on-error "$DUMP_FILE"

PLAESY_TEST_POSTGRES_URL="$TARGET_URL" \
  cargo test -p plaesy-adapter-tenancy-postgres --locked --test store_test -- --test-threads=1

"${PG_BIN}/psql.exe" "$ADMIN_URL" -Atqc "select 1" >/dev/null
echo "PostgreSQL disposable recovery drill passed: ${DB_NAME}"
