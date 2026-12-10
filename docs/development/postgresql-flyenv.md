# PostgreSQL lokal melalui FlyEnv

Panduan ini menjelaskan setup PostgreSQL lokal untuk integration test adapter tenancy.

## Prasyarat

- FlyEnv terpasang dan menyediakan PostgreSQL 17.x.
- PostgreSQL dikelola melalui FlyEnv MCP; jangan menjalankan `pg_ctl` secara langsung untuk lifecycle service.
- Port lokal default: `127.0.0.1:5432`.

## Database integration

Gunakan database terpisah dari database aplikasi atau data lama. Contoh kredensial lokal yang dipakai oleh test:

```text
user: plaesy_test
database: plaesy_integration
host: 127.0.0.1
port: 5432
```

Jangan commit password, connection string bercredential, atau file environment lokal.

## Menjalankan test

Set `PLAESY_TEST_POSTGRES_URL` hanya untuk proses test:

```sh
PLAESY_TEST_POSTGRES_URL='postgresql://plaesy_test@127.0.0.1:5432/plaesy_integration' \
  cargo test -p plaesy-adapter-tenancy-postgres --locked -- --nocapture
```

Test akan dilewati jika variabel tidak tersedia. Dengan database baru yang owner-nya `plaesy_test`, test round-trip dan append-only audit dapat membuat serta membersihkan schema tanpa mengambil alih ownership tabel dari database lain.

## Verifikasi minimum

```sh
cargo test -p plaesy-adapter-tenancy-postgres --locked
cargo fmt --all -- --check
cargo clippy -p plaesy-adapter-tenancy-postgres --all-targets --locked -- -D warnings
```

Status service harus diverifikasi kembali melalui FlyEnv MCP setelah start/stop. Konfigurasi ini hanya untuk development dan test lokal; deployment production memerlukan secret manager, role migration terpisah, TLS, backup, dan approval deployment.
