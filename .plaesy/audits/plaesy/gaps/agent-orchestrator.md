# Agent Orchestrator: gap analysis

- **Revisi upstream:** `0d22e2cd06e95f80e18fd9b13f7df19a39a9d445`.
- **Ledger:** tidak ada. Analisis hanya dari [inventori](../../agent-orchestrator/features/README.md).
- **Baris:** 191. belum 139, sebagian 51, ada 1 (tidak berubah setelah verifikasi).
- **Disposisi:** sebagian besar kategori dalam domain (orkestrasi, PR/SCM, worktree, daemon, tracker, otomasi). Mobile, browser, chat UI, dan cloud luar atau parsial.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| AOR-003 | `ao doctor` memeriksa git dan tmux | `interface/cli/src/cli/doctor.rs`, `doctor_test.rs` | Tidak memeriksa config dan file DB seperti upstream |
| AOR-017 | `ao project` list, get, set-config, rm | `interface/cli/src/cli/projects.rs` (lokal) | Tanpa rute daemon `/api/v1/projects` |
| AOR-030 | Konteks proyek berurutan | `--project`, `PLAESY_PROJECT`, direktori kerja (catatan inventori) | Belum ada `AO_PROJECT_ID` atau `AO_SESSION_ID` (plaesy belum punya sesi) |
| AOR-035 | `sessions list` dengan branch dan umur | `support/common/src/sessions.rs`, `sessions_test.rs` | PR, CI, review, thread, aktivitas, dan `--json` belum |
| AOR-136 | Klaim tugas dengan lock | `support/tasks/src/tasks/claim.rs`, `claim_test.rs` | Hanya tugas lokal, bukan PR |
| AOR-149 | Automation terjadwal dengan prompt, agen, peran, zona waktu | `interface/cli/src/cli/automation.rs` (create, ls, pause, resume, rm, runs, run-due) | Tanpa edit, zona waktu IANA, template, dan eksekusi agen |
| AOR-150 | Jadwal cron lima field atau RRULE | `automation.rs` memakai `schedule::cron` (UTC) | Plaesy menerima rentang dan langkah, yang upstream tolak. RRULE belum ada |
| AOR-152 | Run yang sedang berjalan tidak dimulai dua kali; hapus automation menghapus riwayat | `automation.rs` (`run-due` memakai lock, mencatat `last_run` sebelum antre) | Belum ada status `running`; hapus automation tetap menghapus riwayat |
| AOR-156 | Job memori berbasis interval | `adapter/memory/src/schedule/mod.rs`, `schedule_test.rs` (`due_only_after_the_interval`) | Bukan cron, RRULE, atau prompt agen |
| AOR-161 | Antrean SQLite antar-agen | `adapter/relay/src/relay.rs`, `relay_test.rs` (`claim_excludes_other_consumers_and_ack_requires_current_token`) | Bukan sesi terminal atau Chat |
| AOR-082..121 (41 baris) | Harness terdaftar | `support/common/src/harness.rs`, `harness_test.rs`; `plaesy harness ls/check` | Hanya pendaftaran, PATH, dan versi. Klaim "TUI ya, Chat ya, reviewer ya" tidak didukung (catatan inventori: "tanpa spawn, TUI, chat, atau reviewer") |

Baris `ada`: AOR-153 (prompt dibatasi 4.096 byte). Bukti: `interface/cli/src/cli/automation.rs:28,168`; tes `automation_test.rs:46-47`.

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| orkestrasi agen | 27 | dalam, parsial | `adapter/relay/src/relay.rs:195-430` (task, input, dan status); belum ada dispatch dan worker daemon |
| mobile | 12 | luar | |
| chat | 12 | dalam, parsial | `plaesy chat`; lihat `cross-product/chat-subset.md` |
| review | 10 | dalam | Belum ditemukan padanan review otomatis per PR |
| browser | 10 | luar | |
| worktree | 9 | dalam, parsial | `interface/cli/src/cli/chat_subagent.rs:22` (worktree per `/subagent`), bukan orkestrasi |
| daemon | 9 | dalam, parsial | `interface/cli/src/cli/remote.rs:217` (`/health`); belum ada `running.json`, `/readyz` |
| PR/SCM | 9 | dalam, parsial | `support/common/src/common/git.rs:263` (teks PR, tanpa jaringan) |
| konfigurasi | 6 | dalam | |
| distribusi | 6 | dalam, parsial | `support/common/src/installer.rs` |
| terminal | 5 | dalam, parsial | `adapter/pty` |
| proyek | 5 | dalam, parsial | `interface/cli/src/cli/projects.rs` (lokal, tanpa rute daemon) |
| tracker | 4 | dalam, parsial | Tugas lokal saja |
| otomasi | 4 | dalam, parsial | `automation.rs` (lihat sebagian di atas) |
| cloud | 4 | luar | `adapter/tenancy-postgres` hanya library |
| notifikasi | 3 | dalam, parsial | `interface/cli/src/cli/notify.rs` (durable). `interface/client/src/state/notifications.rs` tanpa tes |
| agen | 3 | dalam | |
| telemetri | 1 | dalam, parsial | `interface/cli/src/cli/telemetry.rs` (opt-in lokal) |

## Diskrepansi

- **Harness (41 baris):** `sebagian` hanya untuk bagian pendaftaran. Klaim TUI, chat, dan reviewer di baris itu melebihi bukti. Perlu diperbaiki di inventori atau dipecah per fitur.
- **AOR-150:** perilaku Plaesy berlawanan dengan upstream pada rentang dan langkah cron. Baris tetap `sebagian` karena bagian cron lima field ada, tetapi batas itu perlu dicatat di inventori.
- **Indeks:** hitungan `sebagian` 0 di `.plaesy/audits.md` salah; sudah dikoreksi ke 51 mentah.
