# Gap analysis Plaesy terhadap produk audit

- **Sumber:** inventori `.plaesy/audits/<produk>/features/README.md` dan ledger `.plaesy/audits/<produk>/README.md` untuk 14 produk. Total 4.935 baris fitur unik.
- **Revisi Plaesy:** `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007` (HEAD saat analisis dibuat).
- **Tanggal:** 2026-12-01.
- **Status yang dipakai:** `belum`, `sebagian`, `ada`, sesuai skill audits. Disposisi lintas kategori (dalam atau luar domain) adalah lapisan analisis ini, bukan status audit.
- **Bukan:** klaim paritas, cakupan yang disetujui, atau daftar tugas implementasi. Pemetaan ke RP/backlog tidak dibuat karena tabel RP-001..046 tidak ada di checkout ini.

## Batas bukti

- Tidak ada build atau tes yang dijalankan. Verifikasi berbasis pembacaan kode dan nama tes (`source-reviewed` atau `test-read`), bukan `test-executed`.
- `docs/platform/` tidak ada di checkout ini. `.plaesy/context.md` menyebut `docs/platform/server-tenancy-auth.md`, yang juga tidak ada di worktree ini. `.plaesy/spec/` dan `.plaesy/plan/` adalah desain target; keduanya tidak dipakai sebagai bukti implementasi.
- Ledger: hanya `headroom` yang punya tabel leaf. Produk lain hanya punya ringkasan dan crosswalk. `agent-orchestrator` dan `openbot` tidak punya ledger sama sekali, jadi analisisnya hanya dari inventori.

## Metode

1. **Hitung ulang status.** Parser kolom menangani pipa yang di-escape. Hitungan mentah pada indeks `.plaesy/audits.md` dikoreksi (lihat "Catatan indeks").
2. **Path bukti.** 59 path `crates/` yang dikutip di inventori dan catatan diperiksa. Semuanya ada.
3. **Nama tes.** Nama fungsi yang dikutip di catatan (476 kandidat dengan backtick) dicari sebagai `fn <nama>` di `crates/`. Nama Plaesy yang dikutip ditemukan. Yang tidak ditemukan adalah nama tool dan fitur upstream (adb, frida, kanban, dsb.), bukan bukti Plaesy.
4. **Baris `sebagian` dan `ada`.** Setiap catatan bukti dibaca. Modul yang disebut dicocokkan dengan perilaku yang diklaim. Bagian bukti yang tidak punya path di baris sendiri ada di judul "Bukti status plaesy" (hermes, nimbalyst, openproject, herald-os) atau "Catatan" (openproject).
5. **Baris `belum`.** Diklasifikasi per kategori, bukan per baris. Untuk kategori dalam domain, dilakukan pencarian kata kunci di `crates/` dan kandidat diberi `file:line`. Dari 4.733 baris `belum`, tidak semuanya diperiksa satu per satu. Klasifikasi per kategori adalah titik awal, bukan verifikasi tiap baris.

## Disposisi kategori

- **Dalam domain Plaesy:** agen, orkestrasi, sesi, tugas, memori, model dan provider, izin, otomasi, MCP dan ACP, CLI, plugin, notifikasi, rahasia.
- **Luar domain:** editor desain dan dokumen, mobile, browser, UI desktop, computer use, reverse engineering, produk konsumen, dan kategori sejenis. Ini bukan celah produk Plaesy, jadi tidak dianalisis lebih jauh.

## Hitungan per produk

Kolom "verifikasi" adalah hitungan setelah pemeriksaan (lihat "Koreksi"). Pada 14 produk tidak ada baris `sebagian` yang diturunkan ke `belum`.

| Produk | Baris unik | belum | sebagian | ada | Berkas gap |
|---|---:|---:|---:|---:|---|
| Agent Orchestrator | 191 | 139 | 51 | 1 | [agent-orchestrator.md](agent-orchestrator.md) |
| Craft Anything | 442 | 433 | 9 | 0 | [craft-anything.md](craft-anything.md) |
| DeckCraft | 366 | 365 | 1 | 0 | [deckcraft.md](deckcraft.md) |
| DeepSeek Harness | 153 | 148 | 5 | 0 | [deepseek-harness.md](deepseek-harness.md) |
| FigCraft | 239 | 233 | 6 | 0 | [figcraft.md](figcraft.md) |
| Headroom | 48 | 43 | 5 | 0 | [headroom.md](headroom.md) |
| Herald OS | 402 | 394 | 8 | 0 | [herald-os.md](herald-os.md) |
| Hermes Agent | 608 | 578 | 30 | 0 | [hermes-agent.md](hermes-agent.md) |
| Nimbalyst | 661 | 634 | 27 | 0 | [nimbalyst.md](nimbalyst.md) |
| OpenBot | 270 | 260 | 10 | 0 | [openbot.md](openbot.md) |
| OpenProject | 366 | 347 | 18 | 1 | [openproject.md](openproject.md) |
| Orca | 451 | 437 | 14 | 0 | [orca.md](orca.md) |
| Paperclip | 250 | 235 | 15 | 0 | [paperclip.md](paperclip.md) |
| WordCraft | 488 | 487 | 1 | 0 | [wordcraft.md](wordcraft.md) |
| **Total** | **4.935** | **4.733** | **200** | **2** | |

Baris `ada` ada dua: AOR-153 (`automation.rs:28,168`, tes `automation_test.rs:46-47`) dan OPN-012 (tes `update_preserves_unspecified_fields`).

## Koreksi selama verifikasi

- **NMB-006**: `ada` → `sebagian`. Bukti hanya menyebut berkas `storage_test.rs`, tanpa nama fungsi. Turun sampai ada nama tes.
- **Harness AOR-082..121 (41 baris)**: tetap `sebagian`, tetapi hanya untuk bagian "terdaftar, dicek di PATH, versi". Klaim "TUI ya, Chat ya, reviewer ya" tidak didukung kode (catatan bukti sendiri menyatakan "tanpa spawn, TUI, chat, atau reviewer"). Ini tercatat di berkas produk.
- **HRM-196, HRM-320**: tetap `sebagian`. Rantai provider ada (`support/loop/src/delegate/providers.rs:50`, `fallback_models`), tetapi perintah pengelola `hermes fallback` tidak ada.
- **HRM-378**: tetap `sebagian`. Plugin hanya dimuat dengan grant kapabilitas (`plugin/sdk/src/lib.rs:4,97`).
- **OPN-012**: tetap `ada`.
- **ORC-451**: dicurigai berlebih. Bukti menunjuk `interface/client/src/state/notifications.rs`, yang menurut catatan agent-orchestrator tidak punya tes. Pemilik perlu memutuskan apakah bukti `notify_test.rs` (CLI) lebih tepat.

## Catatan indeks

- `.plaesy/audits.md` menulis "Tidak ada baris ada" dan "none recorded yet". Itu tidak benar: ada dua baris `ada`.
- Hitungan `sebagian` untuk Agent Orchestrator di indeks adalah 0. Hitungan mentah dari inventori 51. Indeks dikoreksi ke 51 dan merujuk ke folder ini.
- Paperclip: indeks mencatat 265 baris. Itu termasuk 15 baris tabel bukti yang menduplikasi ID inventori. Baris inventori unik 250.

## Keterhubungan modul ke binary

AGENTS.md menyatakan modul `identity`, `authz`, `policy`, `secrets`, dan lainnya "tidak terhubung ke binary". Pemeriksaan pemanggil di `interface/cli`, `interface/http`, dan `service`:

- `ApprovalStore` dipakai `interface/cli/src/cli/approvals.rs:9,28-31`. Terhubung lewat `plaesy approvals`.
- `Tenancy` dipakai `interface/cli/src/cli/server.rs:17` dan `interface/http/src/tenancy.rs:34-35`. Terhubung.
- `redact_text` dipakai `interface/cli/src/cli/triage.rs:7`. Terhubung untuk triage.
- `authz` tidak punya pemanggil di ketiga lokasi. Hanya library. Baris yang bergantung padanya (misalnya OPN-161..166, NMB-381, NMB-269, HLD-233) hanya berlaku di tingkat library.

Catatan "belum terhubung" di AGENTS.md perlu diperbarui untuk `policy`, `secrets`, dan `tenancy`. Ini di luar lingkup audit.

## Tema lintas produk

**1. Celah yang tidak ada di kode (diperiksa dengan kata kunci):**

- Board kanban dengan basis data. Yang ada: board berbasis folder (`plaesy tasks board`, `interface/cli/src/cli/tasks.rs:59`).
- Integrasi PR/SCM. Yang ada: penyusunan teks PR tanpa jaringan (`support/common/src/common/git.rs:171,263`).
- Orkestrasi worktree per agen. Yang ada: `/subagent` membuat worktree terpisah (`interface/cli/src/cli/chat_subagent.rs:22`).
- Anggaran biaya per perusahaan atau proyek. Yang ada: anggaran harian per provider (`support/loop/src/delegate/usage.rs:210,228`) dan penghitung pemakaian (`adapter/runtime/src/runtime/usage.rs`).
- Gantt, board, pencatatan waktu, anggaran, dan lampiran work package (OpenProject). Dicek di catatan openproject.
- Integrasi tracker eksternal (Linear, Jira). Kata kunci cocok di dua berkas, tetapi tidak ada integrasi. Berkas itu tidak dibaca lebih lanjut.

**2. Kandidat yang belum dihitung di inventori.** Ini bukan klaim status baru. Setiap kandidat perlu tes per perilaku sebelum naik.

- `chat_subagent.rs` (worktree), `tasks board` (`tasks.rs:59`), `memory_backlinks` (`adapter/memory/src/mcp/mod.rs:363`, diuji `mcp_test.rs:222`), `notify.rs` (notifikasi durable), `dashboard.rs` (HTML statis), `gateway.rs` (listener lokal), `skills.rs` (salin skill antar provider), `triage.rs` (bundle diagnostik), `voice.rs` (parse saja, tanpa audio), `images.rs` (satu backend), `chat_tools.rs:475` (web_search di chat).

**3. Permukaan CLI yang ada.** Subcommand di `interface/cli/src/cli/mod.rs:97-195` mencakup approvals, audit, security, gateway, notify, skills, dashboard, voice, triage, harness, automation, delegate, loop, reach, install/update/uninstall, acp, mcp, dan remote. Banyak baris `belum` di kategori CLI mungkin bisa naik setelah tiap perintah diperiksa terhadap tesnya.

## Keputusan untuk pemilik

1. Apakah integrasi PR/SCM (buat PR, status CI) masuk lingkup Plaesy? Saat ini hanya teks PR.
2. Apakah `authz` perlu dipasang ke CLI? Itu menentukan status sekitar 8 baris OPN, NMB, dan HLD.
3. Apakah kategori luar domain tetap dicatat sebagai inventori atau dipindah ke arsip?
4. Tabel RP-001..046 tidak ada di checkout ini. Pemetaan RP dan backlog ditunda sampai tabel itu tersedia.
