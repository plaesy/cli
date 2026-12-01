# Nimbalyst: gap analysis

- **Revisi upstream:** `30482d5b719cd7609fb02645008c2f5088565ab9`.
- **Ledger:** [README](../../nimbalyst/README.md), tanpa tabel leaf.
- **Baris:** 661. belum 634, sebagian 27 (NMB-006 turun dari `ada`), ada 0.
- **Disposisi:** kolaborasi, tracker, agen, CLI, sesi, super loop, MCP, dan penyedia AI dalam domain. Editor, mobile, jendela, navigasi, tema, dikte, dan lisensi luar.

## Sebagian terverifikasi

Bukti dari bagian "Bukti status plaesy (baris bukan `belum`)" di [inventori](../../nimbalyst/features/README.md). Semua jalur relatif terhadap `crates/plaesy/`.

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| NMB-006 | Konten sebagai berkas biasa | `adapter/memory/src/storage/storage_test.rs` (berkas, bukan fungsi) | Turun dari `ada`; perlu nama tes |
| NMB-007 | Sesi paralel bisa dicari dan dilanjutkan | `interface/cli/src/cli/chat_history.rs`, `chat_history_test.rs` | Berjalan satu per satu, tidak paralel |
| NMB-110, NMB-111 | Penyedia Anthropic dan OpenAI | `adapter/model-anthropic-tools/src/anthropic_test.rs`, `adapter/model-openai-tools/src/openai_test.rs` | Tidak ada UI chat |
| NMB-140 | Sesi dilanjutkan setelah restart | `plaesy/tests/run_crash_recovery.rs` | Ini run tugas, bukan sesi AI |
| NMB-176 | Persetujuan bertahan setelah restart | `domain/workflow/src/policy/approvals_test.rs` | Gerbang persetujuan aksi, bukan prompt izin alat |
| NMB-195 | Pesan antar agen | `adapter/relay/src/relay_test.rs` | Lokal, tanpa UI |
| NMB-209, NMB-210 | Super loop dengan learnings | `support/loop/src/loop_run/driver_test.rs`, `completion_test.rs` | Berkas `learnings.md`, bukan `progress.json`; tanpa worktree per loop atau panel |
| NMB-249 | Pemantauan berkas | `adapter/memory/src/indexer/indexer_test.rs` | Dampak ke indeks, bukan muat ulang editor |
| NMB-269 | Log audit | `domain/identity/src/authz/authz_test.rs` | Hanya library (authz tanpa pemanggil); sifat append-only belum diverifikasi |
| NMB-309, NMB-310 | Wiki lokal dan backlink | `adapter/memory/src/storage/storage_test.rs`, `graph/graph_test.rs`, `mcp/mcp_test.rs` | Tanpa validasi sintaks proyek |
| NMB-331 | Replika sinkron | `adapter/sync/src/sync_test.rs` | Tanpa penyuntingan offline di UI |
| NMB-366 | `depends_on` dengan deteksi siklus | `support/tasks/src/tasks/issue_test.rs` | |
| NMB-381 | Izin per prinsipal dan proyek | `domain/identity/src/authz/authz_test.rs` | Hanya library |
| NMB-397 | Manifest kapabilitas plugin | `plugin/sdk/src/sdk_test.rs` | |
| NMB-431, NMB-448 | Pencarian hibrida | `adapter/memory/src/search/query.rs`, `search_test.rs` | Tanpa UI |
| NMB-523 | CLI membuat tugas | `interface/cli/src/cli/tasks_create_test.rs` | Status blocked dan ready ada di kode, tesnya belum dicocokkan |
| NMB-529 | Perintah memori untuk tulis dan cari | `adapter/memory/src/cli/definitions.rs`, `cli/cli_test.rs` | Tanpa init, move, atau daftar wiki |
| NMB-533 | Server MCP dengan tool memori | `adapter/memory/src/mcp/mcp_test.rs` | Tanpa tool tracker |
| NMB-536 | Validasi tautan dan pemindai memori | `storage_test.rs`, `cli/cli_test.rs` | Tidak memeriksa halaman yatim atau usang |
| NMB-584 | Pencarian hibrida pada Markdown | `adapter/memory/src/search/search_test.rs` | Tanpa cakupan Sessions atau Trackers |
| NMB-603 | SQLite dengan migrasi saat dibuka | `adapter/sqlite/src/sqlite_test.rs` | Tanpa migrasi dari PGLite |
| NMB-660 | Tambah tugas dan tolak symlink | `support/tasks/src/tasks/tasks_test.rs` | Pemindahan status dan `tasks validate` ada di kode, tesnya belum dicocokkan |
| NMB-661 | Tugas sebagai berkas `task.md` | `support/tasks/src/tasks/` | Tanpa UI |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| Kolaborasi | 66 | dalam, parsial | Audit, wiki, dan sinkron ada sebagian; tim dan izin belum |
| Editor | 61 | luar | |
| Editor lintas-editor | 40 | luar | |
| Sistem tracker | 34 | dalam, parsial | Tugas lokal |
| Mode agen | 32 | dalam, parsial | `chat` |
| Mobile iOS | 32 | luar | |
| CLI dan eksekusi jarak jauh | 32 | dalam, parsial | Perintah `nim` tidak ditemukan di `crates/`; `plaesy memory`, `tasks`, dan `mcp` ada |
| Ekstensi bawaan | 28 | dalam, parsial | `adapter/memory`, `support/plugins` |
| Penyedia AI | 18 | dalam, parsial | Dua adaptor, tanpa Ollama di daftar ini |
| Pemasangan, pembaruan, telemetri | 18 | dalam, parsial | `installer.rs`, `telemetry.rs` |
| Jendela dan aplikasi | 16 | luar | |
| Integrasi git | 16 | dalam, parsial | `support/common/src/common/git.rs` |
| Sesi AI | 14 | dalam, parsial | `chat_history.rs` |
| Mobile Android | 14 | luar | |
| Manajemen berkas | 14 | dalam, parsial | |
| Sistem ekstensi | 13 | dalam, parsial | `plugin/sdk` |
| Pengaturan | 12 | luar | |
| Mode suara | 12 | dalam, parsial | `interface/cli/src/cli/voice.rs`, parse saja |
| Worktree git | 11 | dalam, parsial | `chat_subagent.rs:22` |
| Workstream | 11 | dalam | |
| Web console | 11 | dalam, parsial | `interface/cli/src/cli/dashboard.rs`, statis |
| Tinjauan pull request | 11 | dalam, parsial | `git.rs:263`, teks saja |
| Server MCP internal | 11 | dalam, parsial | `interface/mcp` |
| Navigasi | 9 | luar | |
| Tracker kustom | 8 | dalam | |
| Terminal | 8 | dalam, parsial | `adapter/pty` |
| Onboarding dan bantuan | 8 | luar | |
| Dikte | 8 | luar | |
| Analitik | 7 | dalam, parsial | `telemetry.rs` |
| Umpan balik dan laporan bug | 6 | dalam, parsial | `interface/cli/src/cli/triage.rs` |
| Tab | 6 | luar | |
| Otomasi | 6 | dalam, parsial | `automation.rs` |
| Tema | 5 | luar | |
| Ringkasan README | 5 | | |
| Pesan dan umpan balik organisasi | 5 | dalam | |
| Multi-agen dan tim | 5 | dalam, parsial | `adapter/relay` |
| Tautan bersama | 4 | dalam | |
| Super loop | 4 | dalam, parsial | `support/loop` |
| Papan kanban sesi | 4 | dalam, parsial | `tasks board` |
| Lisensi dan komunitas | 4 | luar | |

## Diskrepansi

- **NMB-006:** `ada` ditulis dengan bukti berkas tes, bukan nama fungsi. Diturunkan.
- **NMB-523, NMB-660:** catatan bukti menyebut status blocked atau pemindahan ada di kode, tetapi tesnya belum dicocokkan. Keduanya bisa turun ke `belum` jika tes memang tidak ada.
- **Indeks:** `.plaesy/audits.md` mencatat 26 `sebagian` dan 1 `ada`. Setelah verifikasi: 27 `sebagian`, 0 `ada`.
