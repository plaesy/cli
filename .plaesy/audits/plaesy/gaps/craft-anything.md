# Craft Anything: gap analysis

- **Revisi upstream:** `ba46f341abf0c31e83d050bbc0f0d7ebba295367`.
- **Ledger:** [README](../../craft-anything/README.md).
- **Baris:** 442. belum 433, sebagian 9. Tidak ada `ada`.
- **Disposisi:** sebagian besar luar domain. Produk ini adalah toolkit reverse engineering dan analisis program (native, Apple, Android, Frida, .NET, Java, Electron, Telepon). Kategori yang dalam domain: keamanan, agen AI, penyedia AI, plugin, distribusi, pemasangan, berkas, dan pemeriksaan.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| CRA-008 | Gerbang persetujuan untuk tindakan dengan efek eksternal | `domain/workflow/src/policy/policy_test.rs` (dan `policy/approvals.rs`, terhubung lewat `plaesy approvals`) | Tindakan yang ditolak tanpa persetujuan eksplisit perlu dicek per tindakan |
| CRA-058 | Claude Code sebagai pembangun, memakai login sendiri | `support/common/src/config/delegate_test.rs` | Lihat catatan inventori |
| CRA-070 | Penyedia Anthropic | `adapter/model-anthropic-tools/src/anthropic_test.rs` | |
| CRA-071 | Penyedia OpenAI | `adapter/model-openai-tools/src/openai_test.rs` | |
| CRA-074 | Server lokal OpenAI-compatible | Tidak dipetakan ke path di sini (lihat catatan inventori) | |
| CRA-089 | Server MCP lewat stdin dan stdout | `interface/mcp/src/mcp_test.rs` | |
| CRA-100 | Berkas bernomor versi dan migrasi bertingkat | `adapter/sqlite/src/sqlite_test.rs` | Tes ini menguji migrasi **basis data**, bukan berkas proyek. Kesetaraan perlu ditinjau |
| CRA-101 | Berkas versi lebih baru ditolak | `adapter/sqlite/src/sqlite_test.rs` | Sama dengan CRA-100 |
| CRA-108 | Dua tema yang bisa dipilih | `interface/client/src/state/preferences_test.rs` | Antarmuka desktop luar domain |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Catatan |
|---|---:|---|---|
| Tool: Program native | 36 | luar | Reverse engineering |
| Tool: Format berkas | 36 | luar | |
| Tool: Esensial | 36 | luar | |
| Tool: Telepon (adb) | 24 | luar | |
| Tool: Situs (browser) | 24 | luar | |
| Tool: Proyek | 21 | luar | |
| Tool: Perbandingan dan rebuild | 17 | luar | |
| Keamanan | 15 | dalam, parsial | `policy`, `secrets` (redaksi terhubung di `triage.rs`) |
| Aplikasi desktop | 15 | luar | |
| Agen AI | 15 | dalam, parsial | `chat`, `delegate` |
| Tool: Program berjalan (runtime) | 14 | luar | |
| Tool: Apple | 14 | luar | |
| Tool: Android | 14 | luar | |
| Distribusi | 14 | dalam, parsial | `installer.rs` |
| Antarmuka | 12 | luar | |
| Tool: Electron dan JavaScript | 11 | luar | |
| Tool: rebuild (crates/ai) | 10 | luar | |
| Tool: Frida | 9 | luar | |
| Tool: Engine dan pengaturan | 9 | luar | |
| Tool: .NET | 8 | luar | |
| Plugin | 7 | dalam, parsial | `plugin/sdk` |
| Tool: Java | 6 | luar | |
| Tool: Build | 6 | luar | |
| Berkas | 5 | dalam, parsial | |
| Tool: setup (crates/setup) | 4 | luar | |
| Pemeriksaan | 4 | dalam | |
| Pemasangan | 4 | dalam, parsial | `installer.rs` |
| Penyedia AI | 3 | dalam, parsial | Tiga adaptor |
| Lokalisasi | 3 | luar | |
| Tool: kunci aset (crates/ai) | 3 | luar | |
| Tool: model AI (crates/ai) | 2 | luar | |
| Studi | 2 | | |
| Produk, Mode, Bangun | 5 | | |
| Tool: Basis data | 1 | luar | |
| Pengembang | 1 | dalam | |
| Pelaporan, Bukti, Aset | 3 | | |

## Diskrepansi

- **CRA-100 dan CRA-101:** bukti berupa tes migrasi SQLite, bukan tes berkas proyek craft. Turunkan jika kesetaraan tidak bisa dibuktikan.
- **Kategori luar domain:** sekitar 360 baris. Tidak dicek per baris karena produk ini tidak menjadi target Plaesy.
