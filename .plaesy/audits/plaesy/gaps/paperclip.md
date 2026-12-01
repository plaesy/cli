# Paperclip: gap analysis

- **Revisi upstream:** `7685b7a4fc00fb5469c4e1fb38b1d8ba534322af`.
- **Ledger:** [README](../../paperclip/README.md).
- **Baris:** 250 unik (235 belum, 15 sebagian). Indeks mencatat 265 karena 15 baris bukti menduplikasi ID inventori.
- **Disposisi:** tugas, MCP, persetujuan, CLI, agen, rutinitas, eksekusi, biaya, rahasia, inbox, dalam domain. Kategori dokumen (spesifikasi, rencana, klaim roadmap) bukan fitur terukur.

## Sebagian terverifikasi

Bukti dari tabel bukti (4 kolom: ID, path, tes, catatan). Tabel bukti ini tidak punya kolom status, jadi status `sebagian` diambil dari inventori.

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| PPC-026 | Riwayat run dan usage | `adapter/runstore/src/file.rs`, `adapter/runtime/src/runtime/usage.rs` | Log dan state sesi adapter tidak dicakup |
| PPC-029 | Checkout atomik | `support/tasks/src/tasks/claim.rs` (`concurrent_workers_claim_a_task_only_once`) | Tidak ada execution lock per run. Tes ini flaky menurut `.plaesy/context.md` (akar masalah belum ditemukan) |
| PPC-034 | Run dalam kontainer | `adapter/runtime/src/runtime/container.rs` | Tidak ada provider sandbox cloud |
| PPC-037 | Runner native | `adapter/runtime/src/runtime/native.rs` | Runner plaesy, bukan runner Paperclip |
| PPC-041 | Sub-tugas | `support/tasks/src/tasks/issue.rs`, `issue_test.rs:344` | Induk lewat metadata; tidak ada kartu tautan di umpan |
| PPC-044 | Blocker antar tugas | `issue_test.rs:344` (`detects_missing_references_and_cycles`) | Semantik blocker dan status blocked belum sama |
| PPC-047 | Label | `issue_test.rs:330` | Grup label eksklusif tidak ada |
| PPC-048 | Status tugas | `support/tasks/src/tasks/movement.rs`, `claim_test.rs:42` | Folder todo, doing, done; status Paperclip lain tidak ada |
| PPC-053 | Prioritas | `tasks_test.rs:282`, `tasks_test.rs:617` | Urutan prioritas plaesy, bukan skala Paperclip |
| PPC-082 | Redaksi rahasia di log | `domain/identity/src/secrets/mod.rs`, `secrets_test.rs:4` (`approval_secret_redacts_values_from_logs`) | Tidak ada progres Slack |
| PPC-126 | Biaya per panggilan | `adapter/runtime/src/runtime/usage.rs`, `usage_test.rs`; anggaran harian per provider di `support/loop/src/delegate/usage.rs:210,228` | Tidak ada budget per perusahaan atau agen |
| PPC-161 | Redaksi nilai rahasia di run | `secrets_test.rs:4` | Sama dengan PPC-082 |
| PPC-162 | Ekspor audit tanpa nilai rahasia | `domain/identity/src/authz/export.rs`, `export_test.rs:6` | Tabel `secret_access_events` tidak ada |
| PPC-180 | Install, update, uninstall dari CLI | `support/common/src/installer/path_cleanup_test.rs`; `interface/cli/src/cli/mod.rs` | |
| PPC-184 | Perintah issue dari CLI | `interface/cli/src/cli/tasks.rs`, `tasks_create_test.rs:36` | Komentar, lampiran, dan pembatalan interaksi belum ada |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| Tugas | 21 | dalam, parsial | Lihat sebagian di atas |
| Gateway MCP dan koneksi | 17 | dalam, parsial | `interface/mcp`, `interface/cli/src/cli/mcp.rs` |
| Persetujuan dan tata kelola | 16 | dalam, parsial | `policy/approvals.rs` (terhubung), `authz` (library) |
| CLI | 14 | dalam, parsial | |
| Chat | 13 | dalam, parsial | `plaesy chat` |
| Skill | 12 | dalam, parsial | `interface/cli/src/cli/skills.rs` |
| Agen | 12 | dalam | |
| Konektor (dokumen perilaku) | 11 | | Dokumen, dinilai per isi |
| Target model (TASKS.md) | 9 | | Dokumen internal Paperclip |
| Spesifikasi (dokumen v1) | 8 | | Dokumen |
| Dokumen dan berkas | 8 | dalam, parsial | |
| Akses dan privasi | 8 | dalam | `authz` (library) |
| Organisasi | 7 | dalam | `domain/identity/src/tenancy` (terhubung ke `server.rs`) |
| Deployment dan auth | 7 | | |
| Rencana (diklaim terimplementasi) | 6 | | Klaim dokumen; tidak diverifikasi |
| Rutinitas | 5 | dalam, parsial | `automation.rs` |
| Rencana (belum rilis) | 5 | | Rencana |
| Kasus (eksperimental) | 5 | | |
| Inbox | 5 | dalam, parsial | `adapter/relay` |
| Eksekusi | 5 | dalam, parsial | `adapter/runstore`, `adapter/runtime` |
| Biaya | 5 | dalam, parsial | `runtime/usage.rs` |
| Workspace dan runtime | 4 | dalam, parsial | `runtime/container.rs`, `native.rs` |
| Telemetri dan observability | 4 | dalam, parsial | `telemetry.rs` |
| Rahasia | 4 | dalam, parsial | `domain/identity/src/secrets` |
| Portabilitas | 4 | dalam, parsial | `export` |
| Pencarian | 4 | dalam, parsial | `adapter/memory/src/search` |
| Pengumuman | 3 | luar | |
| Notifikasi | 3 | dalam, parsial | `notify.rs` |
| Plugin dan ekstensi | 2 | dalam, parsial | `plugin/sdk` |
| Aktivitas | 2 | dalam | |
| Akses dan auth | 2 | dalam | |
| Klaim roadmap | 2 | | Klaim dokumen |
| Identitas dan akses | 1 | dalam | |
| Eksperimental | 1 | | |

## Diskrepansi

- **Jumlah baris:** indeks 265, inventori unik 250. Yang 15 lagi adalah duplikasi di tabel bukti.
- **Kategori dokumen:** Spesifikasi, Rencana, Klaim roadmap, dan Target model adalah klaim dokumen. Tidak dihitung sebagai celah fitur sebelum ada perilaku yang bisa diuji.
