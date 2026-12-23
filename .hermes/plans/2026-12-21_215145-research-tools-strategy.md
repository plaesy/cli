# Plaesy CLI — Research Tools dan Strategi Penyelesaian

**Tanggal:** 21 Desember 2026  
**Tujuan:** Menentukan toolchain dan urutan kerja yang paling aman untuk membawa Plaesy dari repository besar dengan banyak `UNKNOWN`/blocked task menuju capability parity dengan Hermes Agent melalui CLI/TUI, Web UI penuh, dan API/protocol yang runnable, teruji, dan dapat dikembangkan tanpa runtime logic yang terduplikasi.

**Status dokumen:** Rencana/research saja. Tidak ada kode produk yang diubah.

## Temuan repository yang sudah diverifikasi

- Repository adalah Rust workspace besar dengan banyak crate di `crates/plaesy/`, tetapi `default-members` hanya facade `plaesy`.
- Toolchain dipin pada Rust 1.99.1 melalui `rust-toolchain.toml`; `Cargo.lock` committed; aturan lokal meminta build/test dengan `--locked`.
- CI saat ini menjalankan `cargo fmt`, workspace Clippy, workspace tests, release build, packaging, install E2E, dan upload artifact pada Linux, macOS, dan Windows: `.github/workflows/ci.yml`.
- `deny.toml` sudah ada, tetapi CI belum menjalankan `cargo deny`; `Makefile` sudah menyediakan target `audit` untuk `cargo audit`.
- Vertical slice yang sudah diadopsi adalah control-plane tenancy melalui CLI + versioned HTTP API: SQLite untuk local development, PostgreSQL untuk shared/production, bearer auth untuk HTTP authenticated paths, external effects tetap disabled sampai readiness gate lulus. Sumber: `docs/platform/decisions/first-replacement-vertical-slice.md`.
- Banyak pekerjaan lain—incumbent parity, design-code IR, OS automation, document authoring, external work-management adapters, remote relay—secara eksplisit berada di luar vertical slice pertama dan harus tetap terpisah.
- Task backlog saat ini mencampur tiga kelas pekerjaan: (1) research/audit, (2) implementasi kecil yang bounded, (3) production/readiness evidence. Jangan mengerjakan semuanya sebagai satu milestone.
- Checkout memiliki perubahan lokal yang sudah ada dan harus dianggap protected: beberapa file `.hermes/plans/` serta `plugins/hermes-plugin/ao_bridge/*` berstatus deleted. Jangan melakukan reset/cleanup otomatis.

## Rekomendasi utama

**Selesaikan satu vertical slice end-to-end dari agent runtime sampai Web UI lebih dahulu, lalu naikkan quality gates dan capability parity secara bertahap.** Local-first berarti cara menjalankan dan menguji, bukan membatasi scope produk. Target akhirnya mencakup capability parity dengan Hermes Agent, tetapi setiap capability harus memiliki contract, surface, dan evidence yang terpisah.

Urutan terbaik:

1. **Baseline dan execution** — gunakan scope vertical slice yang sudah tercatat, pisahkan task research dari implementation, dan pastikan setiap task memiliki acceptance scenario yang observable. Jangan menunggu approval tambahan untuk pekerjaan lokal yang sudah berada dalam scope.
2. **Focused correctness** — jalankan test per crate/flow, perbaiki blocker nyata, dan tambahkan integration tests pada boundary HTTP/tenancy/runstore.
3. **Local vertical slice** — SQLite local + authenticated HTTP + tenancy authorization + audit + restart/recovery.
4. **PostgreSQL integration** — migration, tenancy isolation, backup/restore drill, dan HTTP contract; jangan menyebut production-ready sebelum environment receipts ada.
5. **Release engineering** — install/upgrade/uninstall E2E, checksums, provenance/attestation, dan cross-platform verification.
6. **Hardening dan confidence** — dependency/security policy, coverage, mutation sampling, performance baseline, dan operational runbook.
7. **Capability parity expansion** — lanjutkan seluruh capability Hermes melalui tracks terpisah, bukan satu milestone raksasa: agent loop/provider routing, Web UI, tools/permissions, memory/skills, delegation, tasks/schedules, browser/web, relay/gateway, media, lalu plugins/connectors/deployment.

## Tool strategy

### Tier 0 — gunakan sekarang, tanpa menambah dependency

| Tool | Peran | Cara pakai |
|---|---|---|
| `cargo fmt` | format gate | `cargo fmt --all -- --check` |
| `cargo clippy` | static correctness | scoped dulu: `cargo clippy -p <crate> --all-targets --locked -- -D warnings`; workspace hanya sebagai owner gate |
| `cargo test` | behavioral evidence | mulai dari integration target atau crate yang disentuh; pastikan filter mengeksekusi >0 test |
| `cargo build --locked` | compile evidence | default facade untuk loop cepat; `--workspace` hanya pada gate yang memang dibutuhkan |
| `cargo deny` config | license/source/advisory policy | aktifkan setelah policy exception dan CI scope disepakati |
| existing CI | cross-platform release evidence | pertahankan sebagai gate akhir, jangan jadikan feedback loop harian |
| `gh` | issue/CI inspection | gunakan untuk status checks dan issue state; tidak menggantikan evidence dari test lokal |

### Tier 1 — tambahkan untuk mempercepat feedback dan membuat evidence lebih jelas

1. **`cargo-nextest`** untuk test execution yang lebih cepat, isolasi proses yang lebih baik, dan output machine-readable. Integrasikan sebagai job tambahan atau pengganti `cargo test` setelah baseline command tetap dipertahankan sebagai fallback. Jangan menganggap migrasi ke nextest otomatis memberi coverage atau E2E evidence.
2. **`cargo-deny`** di CI untuk advisories, licenses, bans, dan sources. `deny.toml` sudah tersedia; mulai dengan report/fail hanya pada policy yang sudah owner-approved, lalu kecilkan warning debt secara terpisah.
3. **`cargo-audit`** untuk advisory scan terhadap `Cargo.lock`. Jalankan sebagai security job; jangan mencampur advisory remediation dengan feature work.
4. **`cargo-llvm-cov`** hanya pada crate/flow penting terlebih dahulu: HTTP tenancy, authz, migration, runstore, install lifecycle. Coverage dipakai untuk menemukan blind spots, bukan sebagai target tunggal atau bukti parity.
5. **GitHub Actions cache** untuk Cargo registry/git/target dengan key yang memasukkan OS, toolchain, dan lockfile hash. Ukur apakah cache benar-benar mengurangi durasi; hindari cache yang membuat artifact stale atau mengaburkan reproducibility.

### Tier 2 — gunakan setelah behavior stabil

- **`cargo-mutants`** pada domain rules dan authorization/migration logic yang unit-testable. Batasi path dan timeout; mutation score rendah adalah sinyal test gap, bukan alasan untuk menulis test dangkal.
- **Criterion** untuk retrieval, indexing, serialization, and other measured hot paths. Repository sudah memiliki dependency Criterion dan target `make bench`.
- **LongMemEval/relevance eval** untuk memory subsystem. Jalankan hanya bila perubahan menyentuh retrieval, ranking, chunking, atau tokenization; jangan jadikan benchmark memory sebagai blocker bagi vertical slice tenancy.
- **SBOM/provenance** pada release pipeline setelah artifact packaging stabil. GitHub artifact attestations dapat menjadi release evidence, tetapi tidak menggantikan checksum, install test, atau source/version pin.

### Jangan jadikan default dulu

- Full workspace compile/test pada setiap iterasi lokal: mahal dan bertentangan dengan scoped workflow yang sudah ditetapkan.
- Browser/UI E2E untuk fitur yang belum dipilih sebagai scope owner.
- Cross-product parity tooling sebelum incumbent audit dan Plaesy baseline keduanya punya evidence.
- Remote relay, external adapters, atau production side effects sebelum approval/gates dan rollback authority jelas.

## Hermes capability parity

Target produk mencakup capability parity dengan Hermes Agent melalui tiga surface:

1. CLI/TUI untuk operator dan power-user;
2. Web UI penuh untuk workflow utama;
3. API/protocol backend untuk integrasi dan menjaga satu sumber perilaku.

Semua surface harus memakai backend runtime bersama untuk session, message/event, agent turn, tool call, approval/denial, streaming, cancellation, persistence, retry, dan error semantics.

### Capability tracks

1. Agent loop, provider/model routing, session, dan event model.
2. Web UI chat, run state, streaming, history, dan reconnect.
3. Terminal/files/tools, permission, approval, denial, dan checkpoint.
4. Memory, context, skills, dan indexed project knowledge.
5. Delegation dan subagents.
6. Tasks, schedules, automation, dan recovery.
7. Browser/web tools.
8. Relay, gateway, messaging, dan cross-agent coordination.
9. Image, audio, TTS, dan media artifacts.
10. Plugins, connectors, shared deployment, PostgreSQL, OIDC, dan non-loopback hardening.

Setiap capability dicatat dalam matrix dengan kolom: reference behavior, Plaesy equivalent, status (`shipped`/`partial`/`missing`/`blocked`), surface, contract, acceptance test, dan evidence artifact.

### First complete workflow

```text
Web UI
→ prompt
→ provider/model routing
→ streaming response
→ terminal/file tool
→ approval or denial
→ tool result kembali ke agent
→ final response
→ session/event tersimpan
→ history tampil setelah reload
```

Workflow ini adalah backbone capability parity. Feature berikutnya boleh dikerjakan paralel setelah runtime/event contract stabil, tetapi tidak boleh membuat agent logic kedua yang hanya hidup di Web UI atau CLI.

## Strategi pelaksanaan per fase

### Fase 1 — Baseline dan backlog hygiene

**Tujuan:** mengubah backlog besar menjadi dependency graph yang dapat dieksekusi.

- Kelompokkan task menjadi `research`, `implement`, `verify`, dan `blocked-by-owner`.
- Gunakan acceptance scenario vertical slice pertama yang sudah tercatat di `docs/platform/decisions/first-replacement-vertical-slice.md`; langsung eksekusi dan revisi hanya jika ditemukan blocker nyata atau kontradiksi teknis.
- Tandai task parity/audit sebagai evidence work; jangan membuat implementation task dari `UNKNOWN` saja.
- Reconcile task status dan receipts. Task yang belum punya evidence tidak boleh dipindah ke `done`.
- Buat satu dashboard ringkas: blockers, next executable task, required environment, expected receipt.

**Output:** satu critical path dan daftar task yang sengaja ditunda.

### Fase 2 — Local control-plane slice

Urutan implementasi yang disarankan:

1. Config/runtime selection dan persistence parity antara SQLite local dan PostgreSQL adapter.
2. Authenticated HTTP request path.
3. Tenant authorization sebagai domain-owned rule.
4. Append-only audit behavior.
5. Restart/reopen behavior dan migration status.
6. Integration test melalui HTTP boundary, bukan hanya helper/domain test.
7. Operator-facing errors tanpa credentials, SQL, token, atau unbounded remote payload.

**Acceptance:** fresh local install → configure → authenticated request → tenant-scoped read/write → audit evidence → restart → state tetap benar.

### Fase 3 — PostgreSQL evidence

- Jalankan focused adapter tests dengan disposable database.
- Verifikasi fresh migration, supported forward migration, unsupported version, partial schema, checksum mismatch, dan tenancy isolation.
- Buat backup custom-format, checksum, `pg_restore --list`, restore ke database disposable, lalu jalankan focused tests.
- Pisahkan compile/test evidence dari live FlyEnv/deployment evidence.
- Task tetap `review` bila role/permission/environment menghalangi restore atau bila secret/private-network/rollback receipts belum ada. Ini hanya menahan klaim production readiness, bukan pekerjaan lokal, focused tests, atau dokumentasi recovery.

**Larangan:** jangan mengubah permission, memulai/menghentikan service, atau mengklaim production recovery tanpa authorized environment evidence.

### Fase 4 — Install dan release lifecycle

- Re-run release binary pada tiga platform CI.
- Verifikasi install, memory initialization, repair, upgrade, uninstall, dan PATH behavior.
- Validasi checksum dan artifact contents.
- Tambahkan provenance/attestation setelah bundle reproducibility dan verification script stabil.
- Pertahankan release artifact sebagai immutable evidence dengan commit SHA dan platform.

### Fase 5 — Security, confidence, performance

- `cargo audit` dan `cargo deny` sebagai separate security gates.
- `cargo-llvm-cov` untuk critical path coverage report.
- `cargo-mutants` pada authz/migration/domain invariants.
- Criterion/latency probes untuk hot paths yang benar-benar terukur.
- Review secrets, logs, network exposure, and external-effect defaults.

## Prioritas backlog yang disarankan

### P0 — selesaikan sebelum expansion

- Runtime selection dan persistent tenancy parity.
- HTTP tenancy contract + authz + audit behavior.
- Schema migration lifecycle.
- Focused PostgreSQL isolation/recovery evidence.
- Install/backup/restore/rollback evidence untuk local profile.
- Production readiness gate tetap `review` sampai deployment receipts nyata tersedia.

### P1 — setelah P0 stabil

- Durable task/run/artifact/event lifecycle yang sudah memiliki contract.
- Operator observability dan recovery controls.
- Satu bounded external work-management adapter hanya setelah contract/provider UNKNOWNs diselesaikan.

### P2 — jangan campur dengan P0

- Incumbent audits dan capability ledgers.
- Design-code IR/import/export.
- Creative authoring, document authoring, presentation workflows.
- Remote/mobile/relay parity dan OS automation expansion.

## Gate definition of done

Satu slice hanya boleh disebut selesai jika semua ini benar:

- behavior diuji melalui runtime boundary yang digunakan user;
- focused tests benar-benar mengeksekusi test (>0), bukan hanya filter yang exit 0;
- error, denied, retry/recovery, dan persistence semantics memiliki evidence;
- artifact/install path diverifikasi pada target platform yang diklaim;
- task receipt menunjuk ke output/command yang bisa dibaca ulang;
- `UNKNOWN` tetap `UNKNOWN` bila environment atau owner decision belum tersedia;
- documentation dan task state konsisten dengan evidence;
- tidak ada external side effect enabled tanpa secret, network, rollback, dan recovery receipts yang diperlukan. Approval hanya menjadi gate untuk mengaktifkan side effect production, bukan prasyarat mengerjakan atau menguji implementasi lokal.

## Risiko dan trade-off

- **Workspace besar:** full gates lambat; mitigasi dengan scoped crate tests dan satu owner-only workspace gate.
- **Banyak task research:** mudah terlihat progres padahal runtime belum bertambah; mitigasi dengan membatasi audit output dan memaksa satu executable slice per milestone.
- **PostgreSQL environment:** local permission/restore blocker dapat menunda evidence; jangan workaround dengan privilege escalation—record blocker dan siapkan disposable role/profile yang benar.
- **Parity pressure:** capability incumbent bukan scope approval; gunakan audit sebagai input acceptance, bukan sebagai alasan meng-clone semua fitur.
- **Tool sprawl:** setiap tool baru harus memiliki job, output artifact, owner, dan keputusan fail/warn; jika tidak, jangan ditambahkan.

## Urutan command yang disarankan untuk implementer

```sh
# Fast local loop
cargo fmt --all -- --check
cargo test -p <touched-crate> --locked <focused-filter>
cargo clippy -p <touched-crate> --all-targets --locked -- -D warnings

# Targeted integration
cargo test -p plaesy --locked --test <integration_file> -- --nocapture

# Security
cargo audit
cargo deny check

# Confidence (selected critical paths)
cargo llvm-cov --package <crate> --all-features --workspace --lcov --output-path lcov.info
cargo mutants --package <crate> --file <narrow-path>

# Release/owner gate
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --release --locked --bin plaesy
```

Command availability/version flags must be checked against the installed tool and CI image before codifying them in Makefile/CI.

## Research sources

Primary sources consulted:

- Rust Cargo Book — workspaces and profiles: https://doc.rust-lang.org/cargo/reference/workspaces.html and https://doc.rust-lang.org/cargo/reference/profiles.html
- cargo-nextest official repository/documentation: https://nexte.st/ and https://github.com/nextest-rs/nextest
- cargo-deny official repository: https://github.com/EmbarkStudios/cargo-deny
- cargo-audit official repository: https://github.com/RustSec/cargo-audit
- cargo-llvm-cov official repository: https://github.com/taiki-e/cargo-llvm-cov
- cargo-mutants official repository: https://github.com/sourcefrog/cargo-mutants
- GitHub Actions artifact attestations: https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations-to-establish-provenance-for-builds
- Repository evidence: `.github/workflows/ci.yml`, `Cargo.toml`, `deny.toml`, `Makefile`, `docs/platform/decisions/first-replacement-vertical-slice.md`, `docs/platform/workflow-acceptance-crosswalk.md`, and `.plaesy/tasks/**`.

## Immediate next action

Pekerjaan awal sudah menghasilkan `docs/platform/hermes-capability-matrix.md` dan `crates/plaesy/plaesy/tests/server_e2e.rs`. Structured transcript persistence/reload juga sudah diimplementasikan pada chat thread store, loopback history route, dan Web UI state. Next: jalankan browser E2E untuk reload transcript terstruktur, selesaikan BFF history proxy, lalu lanjutkan capability tracks berdasarkan matrix. Jangan menunggu owner approval tambahan. PostgreSQL, OIDC, dan shared deployment tetap menjadi track lanjutan, bukan blocker local development.
