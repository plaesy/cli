# OpenProject: gap analysis

- **Revisi upstream:** `729734e478b19b009b856c96d53eaad89d436254`.
- **Ledger:** [README](../../openproject/README.md).
- **Baris:** 366. belum 347, sebagian 18, ada 1 (OPN-012).
- **Disposisi:** work package, proyek, izin dan peran, relasi, wiki, API, dan notifikasi dalam domain (parsial). Gantt, sprint, waktu, rapat, anggaran, BIM, kalender, forum, dan berita luar (produk manajemen proyek, bukan target Plaesy).

## Sebagian terverifikasi

Bukti dari bagian "Catatan verifikasi" di [inventori](../../openproject/features/README.md) (diperiksa ulang 2026-11-23).

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| OPN-006 | Tipe work package | `support/tasks/src/tasks/issue_test.rs::rejects_unknown_types_and_duplicate_metadata` | Daftar tipe berbeda |
| OPN-017 | Relasi Blocks, tolak referensi hilang atau diri sendiri | `issue_test.rs::detects_missing_references_and_cycles`, `cycle_detection_handles_shared_children_self_edges_and_disconnected_nodes` | Tidak ada relasi "Blocks by" bernama |
| OPN-021 | Ubah induk, tolak siklus | `interface/cli/src/cli/tasks_issue_test.rs::rejected_parent_cycle_restores_original_json` | Satu induk per work package |
| OPN-071 | Pencarian teks penuh, hasil gabungan | `adapter/memory/src/search/search_test.rs::test_rrf_prefers_docs_in_both_lists_and_dedupes` | Hanya catatan Markdown |
| OPN-073 | Filter pada hasil pencarian | `adapter/memory/src/search/filter_test.rs` (`path_prefix`) | Padanan parsial |
| OPN-143 | Tautan wiki `[[...]]` | `adapter/memory/src/mcp/mcp_test.rs::backlinks_hygiene_and_stats_tools` | Sintaks `[[Project identifier:...]]` belum ada |
| OPN-144 | Backlink | `mcp_test.rs::backlinks_hygiene_and_stats_tools` | |
| OPN-148 | Hapus halaman wiki | `adapter/memory/src/cli/cli_test.rs::forget_requires_confirmation_and_a_structured_reason` | Dengan alasan terstruktur, bukan menu More |
| OPN-161 | Izin per peran | `domain/identity/src/identity/identity_test.rs`, `authz/authz_test.rs` | Grant per tool, bukan matriks peran OpenProject; authz tanpa pemanggil |
| OPN-163 | Non-member ditolak tanpa grant | `authz_test.rs::identity_policy_denies_tool_without_grant_and_audits_it` | Hanya library |
| OPN-164 | Pencabutan berlaku aksi berikutnya | `authz_test.rs::identity_policy_revoked_grant_is_denied_on_next_action` | Hanya library |
| OPN-165 | Hak hanya di proyek terdaftar | `authz_test.rs::identity_policy_other_project_cannot_act_on_this_project` | Hanya library |
| OPN-166 | Tambah, ubah, hapus anggota | `identity_test.rs::identity_policy_grant_then_revoke_is_recorded` | Hanya library |
| OPN-210 | Server MCP dengan tool | `adapter/memory/src/mcp/mcp_test.rs::search_tool_returns_cited_text_and_structured_hits` | Tanpa tool tracker |
| OPN-309 | Metrik Prometheus | `adapter/memory/src/metrics/metrics_test.rs::test_render_prometheus` | Hanya metrik memori |
| OPN-310 | Endpoint kesehatan | `interface/http/src/http_test.rs::http_health_is_ok` | Hanya `{"ok": true}`, tanpa cek basis data |
| OPN-315 | Migrasi skema saat upgrade | `adapter/sqlite/src/sqlite_test.rs::sqlite_migrates_an_unversioned_database_on_open` | Berlaku untuk SQLite plaesy |
| OPN-317 | Pasang, perbaiki, perbarui, copot | `plaesy/tests/install_e2e.rs::release_bundle_installs_repairs_upgrades_and_uninstalls_with_the_real_os_path` | Untuk plaesy, bukan OpenProject |

Baris `ada`: OPN-012 (assignee dipertahankan saat field lain diubah). Bukti: `interface/cli/src/cli/tasks_issue_test.rs::update_preserves_unspecified_fields`. Penghapusan assignee lewat `--clear-assignee` tidak punya tes tersendiri.

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| API | 58 | dalam, parsial | `interface/http` |
| work package | 29 | dalam, parsial | Tugas lokal; status folder (`support/tasks/src/tasks/mod.rs`) dan label (`issue.rs`) ada tanpa tes |
| proyek | 29 | dalam, parsial | `interface/cli/src/cli/projects.rs` (lokal) |
| admin | 25 | luar | Antarmuka admin |
| izin/peran | 16 | dalam, parsial | `authz` (library) |
| sprint | 15 | luar | |
| integrasi | 15 | dalam | |
| waktu | 13 | luar | Pencatatan waktu tidak ditemukan |
| notifikasi | 13 | dalam, parsial | `notify.rs` |
| rapat | 12 | luar | |
| migrasi | 12 | dalam, parsial | `sqlite` (migrasi saat dibuka) |
| mobile | 11 | luar | |
| wiki | 10 | dalam, parsial | `adapter/memory` |
| akun | 9 | dalam, parsial | `domain/identity` |
| operasi | 8 | dalam, parsial | `remote.rs`, `http_health_is_ok` |
| gantt | 8 | luar | Tidak ditemukan |
| tampilan | 7 | luar | |
| aktivitas | 7 | dalam | `authz/export.rs` (log izin, bukan aktivitas work package) |
| ekspor | 6 | dalam, parsial | `authz/export.rs` |
| BIM | 6 | luar | |
| konfigurasi | 5 | dalam | |
| board | 5 | dalam, parsial | `tasks board` (folder) |
| anggaran | 5 | luar | Tidak ditemukan |
| relasi | 4 | dalam, parsial | `issue.rs` |
| kalender | 4 | luar | |
| instalasi | 4 | dalam, parsial | `installer.rs` |
| pencarian | 3 | dalam, parsial | `adapter/memory/src/search` |
| dokumen | 3 | dalam, parsial | |
| impor | 1 | dalam | |
| forum, berita, aksesibilitas, AI | 4 | luar | |

## Diskrepansi

- **Keterhubungan authz:** tujuh baris sebagian (OPN-161, 163, 164, 165, 166, dan lainnya) bergantung pada `authz`, yang tidak punya pemanggil dari CLI atau HTTP. Ini kekuatan library, bukan fitur yang bisa dipakai pengguna.
- **Gantt, anggaran, waktu:** pencarian kata kunci tidak menemukan padanan. Inventori sudah mencatat ini.
- **Indeks:** `.plaesy/audits.md` mencatat 18 `sebagian` dan 1 `ada`. Cocok dengan hitungan mentah.
