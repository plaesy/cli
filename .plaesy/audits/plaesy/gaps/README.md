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
| DeepSeek Harness | 153 | 147 | 6 | 0 | [deepseek-harness.md](deepseek-harness.md) |
| FigCraft | 239 | 233 | 6 | 0 | [figcraft.md](figcraft.md) |
| Headroom | 48 | 43 | 5 | 0 | [headroom.md](headroom.md) |
| Herald OS | 402 | 394 | 8 | 0 | [herald-os.md](herald-os.md) |
| Hermes Agent | 608 | 577 | 30 | 1 | [hermes-agent.md](hermes-agent.md) |
| Nimbalyst | 661 | 634 | 27 | 0 | [nimbalyst.md](nimbalyst.md) |
| OpenBot | 270 | 260 | 10 | 0 | [openbot.md](openbot.md) |
| OpenProject | 366 | 347 | 18 | 1 | [openproject.md](openproject.md) |
| Orca | 451 | 437 | 14 | 0 | [orca.md](orca.md) |
| Paperclip | 250 | 235 | 15 | 0 | [paperclip.md](paperclip.md) |
| WordCraft | 488 | 487 | 1 | 0 | [wordcraft.md](wordcraft.md) |
| **Total** | **4.935** | **4.731** | **201** | **3** | |

Baris `ada` ada tiga: AOR-153 (`automation.rs:28,168`, tes `automation_test.rs:46-47`), OPN-012 (tes `update_preserves_unspecified_fields`), dan HRM-172 (`chat_test.rs:420-421,484`).

## Koreksi selama verifikasi

- **NMB-006**: `ada` → `sebagian`. Bukti hanya menyebut berkas `storage_test.rs`, tanpa nama fungsi. Turun sampai ada nama tes.
- **Harness AOR-082..121 (41 baris)**: tetap `sebagian`, tetapi hanya untuk bagian "terdaftar, dicek di PATH, versi". Klaim "TUI ya, Chat ya, reviewer ya" tidak didukung kode (catatan bukti sendiri menyatakan "tanpa spawn, TUI, chat, atau reviewer"). Ini tercatat di berkas produk.
- **HRM-196, HRM-320**: tetap `sebagian`. Rantai provider ada (`support/loop/src/delegate/providers.rs:50`, `fallback_models`), tetapi perintah pengelola `hermes fallback` tidak ada.
- **HRM-378**: tetap `sebagian`. Plugin hanya dimuat dengan grant kapabilitas (`plugin/sdk/src/lib.rs:4,97`).
- **OPN-012**: tetap `ada`.
- **ORC-451**: dicurigai berlebih. Bukti menunjuk `interface/client/src/state/notifications.rs`, yang menurut catatan agent-orchestrator tidak punya tes. Pemilik perlu memutuskan apakah bukti `notify_test.rs` (CLI) lebih tepat.

- **HRM-172** (`/quit`, alias `/exit`): `belum` -> `ada`. Tes `chat_test.rs:420-421` menguji kedua perintah dan `chat_test.rs:484` menguji bahwa sesi berhenti setelah `/exit`.
- **DSH-061** (`/compact`): `belum` -> `sebagian`. `chat_test.rs:871-877` menguji ringkasan riwayat; opsi memangkas output tool belum diuji.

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

## Cakupan

Bagian ini menyatakan seberapa jauh setiap baris `belum` diperiksa. Dua cara dipakai dan dilaporkan terpisah.

**Pemeriksaan per baris.** Dilakukan untuk 699 baris `belum` di produk domain yang punya identifier dalam backtick (agent-orchestrator 71, hermes-agent 419, openbot 95, deepseek-harness 98, headroom 16). Setiap identifier dicari persis di `crates/plaesy/**/*.rs`, dibedakan antara kode dan tes. Hasilnya ada di `cek-belum-per-baris.tsv`:

| Hasil | Baris | Arti |
|---|---:|---|
| identifier tidak ada | 516 | Tidak ada satu pun identifier baris itu di `crates/`. Ini bukti negatif untuk nama, bukan untuk kapabilitas. |
| hanya kata umum atau flag | 108 | Identifier cocok, tetapi hanya dengan kata seperti `list`, `all`, `--json`. Bukan bukti. |
| ditinjau pada tingkat identifier | 73 | Identifier spesifik cocok. Teks baris penuh tidak dibaca. Semua tetap `belum`, dengan alasan per baris di TSV. |
| naik status | 2 | HRM-172 ke `ada`, DSH-061 ke `sebagian`, dengan bukti tes. |

Total per-baris: 699 baris, 697 tetap `belum`.

**Pemeriksaan per kategori.** Baris lainnya tidak diperiksa satu per satu. Untuk produk berikut, status `belum` dinyatakan per kategori, dengan disposisi dan kandidat di file produk masing-masing:

| Kelompok | Produk | Baris `belum` |
|---|---|---:|
| Domain, tanpa identifier dalam backtick | agent-orchestrator 68, hermes-agent 159, openbot 165, deepseek-harness 50, headroom 27, nimbalyst 634, orca 437, paperclip 235 | 1.775 |
| Luar domain atau campuran | herald-os 394, openproject 347, craft-anything 433, deckcraft 365, figcraft 233, wordcraft 487 | 2.259 |

Jumlah keseluruhan: 697 (per baris) + 1.775 + 2.259 = 4.731 baris `belum`.

**Pemetaan permukaan Plaesy.** Inventaris kemampuan Plaesy ada di [`plaesy-inventaris.md`](plaesy-inventaris.md): 62 perintah CLI tingkat atas, 201 varian subcommand, 16 tool MCP memori, 4 tool dokumen, 14 rute HTTP, 7 metode ACP, dan 49 crate dengan 2.247 fungsi tes. Bagian G di sana memuat padanan yang buktinya sudah dibaca. Bagian A sampai F hanya kandidat kata kunci.

## Temuan di Plaesy sendiri

Bagian ini mencari gap di Plaesy, bukan memetakan produk pesaing. Dibagi tiga jenis dengan ID tetap: `PLB` (bug atau perilaku salah), `PLF` (fitur yang seharusnya ada untuk kemampuan yang sudah ada), dan `PLX` (gap UX). Severitas: `high` (keamanan atau data), `medium` (perilaku salah yang terlihat atau fitur yang memblokir alur), `low` (kerapian atau kemudahan), `info` (catatan tanpa bukti reproduksi).

Label bukti: `source-reviewed` (kode dibaca, perilaku tidak dijalankan), `test-executed` (tes dijalankan dengan `cargo test -p plaesy-tasks --locked`), atau `test-read` (assertion dibaca). Tidak ada temuan yang diklaim tereproduksi kecuali ditulis demikian.

Hasil negatif yang diperiksa dan bukan temuan: `unwrap`/`expect` di kode library (81 pemakaian) hampir semuanya regex statis atau invariant bertanda, dan `designlint` tidak punya panic dari masukan; `claim_one` menangani sumber yang hilang sebagai `Ok(false)`; lease relay kedaluwarsa dengan benar; `run_due` mengembalikan `last_run` saat run gagal dicatat.

### Jenis 1: bug atau perilaku salah

| ID | Sev | Temuan | Bukti | Label | Pemicu |
|---|---|---|---|---|---|
| PLB-001 | high | `web_fetch` memvalidasi URL hanya sekali di awal. Agent HTTP `ureq` mengikuti redirect secara default, jadi URL tujuan redirect tidak divalidasi lagi. Dari `https` publik, redirect ke `http://127.0.0.1` atau host privat tidak tertahan. Aturan webhook justru mewajibkan tidak mengikuti redirect. | `interface/cli/src/cli/chat_tools.rs:457-460` (validasi lalu `agent.get`, tanpa pengaturan redirect); `support/common/src/chat_webhook.rs:76` (aturan tidak mengikuti redirect) | `source-reviewed` (perilaku default `ureq` 3 belum diuji) | Flag `--tools --web` aktif dan model mengambil URL yang redirect ke alamat internal |
| PLB-002 | medium | Satu jadwal cron yang tidak bisa di-parse menghentikan seluruh pass `run-due`. Automation yang namanya lebih besar tidak pernah diantrekan selama berkas rusak itu ada. | `interface/cli/src/cli/automation.rs:349` (`CronSpec::parse(expr)?` di `is_job_due`), dipanggil dari loop `run_due` pada `:413-437`. Pesan error tidak menyebut nama automation. | `source-reviewed` | Berkas automation diedit tangan. `create` memvalidasi cron (`:187`), jadi cron rusak hanya masuk lewat edit atau perubahan parser |
| PLB-003 | low | Error di tengah pass `run-due` membuang daftar run yang sudah diantrekan. Run dan `last_run` sudah tersimpan, tetapi pemanggil hanya menerima error. | `automation.rs:406-439` (`Err` tanpa hasil parsial); pemanggil `automation.rs:513` (`run_due(...)?`) | `source-reviewed` | `save` atau `append_run` gagal pada automation kedua |
| PLB-004 | medium | Kunci `.run-due.lock` yang tertinggal setelah proses mati memblokir penjadwalan sampai 24 jam. `Drop` tidak berjalan saat proses dibunuh paksa. | `automation.rs:31` (`LOCK_MAX_AGE` 24 jam), `:372-393` (`PassLock::acquire`), `:515` (pesan "skipped") | `source-reviewed` | Proses `run-due` dihentikan paksa (SIGKILL atau terminasi) saat berjalan |
| PLB-005 | info | Tes flaky `concurrent_workers_claim_a_task_only_once` tidak tereproduksi. Dua tes lulus di build pertama, dan 40 dari 40 pengulangan lulus. Akar masalah yang dicatat di `.plaesy/context.md` belum ditemukan. | `support/tasks/src/tasks/claim_test.rs:30-39`; `claim.rs:26-110`; `movement.rs:36` (graph lock yang blocking) | `test-executed` (tanpa perubahan kode) | Belum diketahui. Mungkin hanya terjadi di bawah beban CI |

### Jenis 2: fitur yang seharusnya ada untuk kemampuan yang sudah ada

| ID | Sev | Temuan | Bukti | Label | Kaitan modul |
|---|---|---|---|---|---|
| PLF-001 | low | `release_claim` ada di domain relay dan dipakai lewat HTTP agen, tetapi `plaesy relay` tidak punya perintah release. Klaim yang ditahan consumer yang mati hanya bisa dilepas lewat HTTP atau menunggu lease habis (default 300 detik). | `adapter/relay/src/relay.rs:650`; `interface/cli/src/cli/agent_http.rs:129,568-580`; `interface/cli/src/cli/relay.rs:21-56` (Send, Inbox, Wait, Claim, Ack) | `source-reviewed` | `adapter/relay`, `interface/cli/relay` |
| PLF-002 | medium | Automation tidak bisa diedit. Mengubah jadwal atau prompt berarti `rm` lalu `create`, dan `rm` menghapus riwayat run. | `interface/cli/src/cli/automation.rs:45-97` (varian Create, Ls, Pause, Resume, Rm, Runs, RunDue); `:316-327` (`remove` menghapus `.runs.jsonl`) | `source-reviewed` | `interface/cli/automation` |
| PLF-003 | low | `run-due` tidak punya mode pratinjau. Tidak ada cara melihat automation yang jatuh tempo tanpa mengantrekan dan menandai `last_run`. | `automation.rs:97-100` (`RunDue { path }`) | `source-reviewed` | `interface/cli/automation` |
| PLF-004 | low | `purge_completed` ada di relay tetapi tidak punya pemanggil di mana pun. Tidak ada jalur retensi untuk pesan relay yang sudah selesai. | `adapter/relay/src/relay.rs:737`; pencarian pemanggil di `crates/plaesy` kosong di luar `relay.rs` | `source-reviewed` | `adapter/relay` |

### Jenis 3: gap UX

| ID | Sev | Temuan | Bukti | Label | Dampak |
|---|---|---|---|---|---|
| PLX-001 | medium | Pesan "run-due skipped: another pass is active" tidak menyebut umur kunci, lokasi `.run-due.lock`, atau cara membersihkannya. Pengguna harus menebak, dan sampai 24 jam penjadwalan diam. | `automation.rs:515-516`; `:372-393` | `source-reviewed` | Terkait PLB-004 |
| PLX-002 | low | Tiga modul penjadwalan dengan nama mirip. `plaesy automation`, `plaesy chat-schedule`, dan jadwal memori di `adapter/memory/src/schedule` berdiri sendiri. Pengguna tidak tahu mana yang dipakai untuk jadwal agen. | `interface/cli/src/cli/mod.rs:157,159,185`; `adapter/memory/src/schedule/mod.rs` | `source-reviewed` (teks `--help` belum dibandingkan) | Keputusan pengguna dan dokumentasi |
| PLX-003 | low | Keluar paksa dengan `std::process::exit` dari kode adapter dan library. Destruktor tidak berjalan dan fungsi tidak bisa mengembalikan error ke pemanggil. | `adapter/memory/src/cli/dispatch.rs:73,271`; `adapter/memory/src/config/mcp.rs:36`; `interface/cli/src/cli/approvals.rs:102`; `interface/cli/src/cli/doctor.rs:523` | `source-reviewed` | Pemanggilan dari kode lain tidak bisa diuji atau ditangani |

Ringkasan: 5 temuan `PLB` (satu `info`), 4 `PLF`, dan 3 `PLX`. Empat dari lima `PLB` dan semua `PLF` dan `PLX` berlabel `source-reviewed`; hanya `PLB-005` yang dijalankan.

## Keputusan untuk pemilik

1. Apakah integrasi PR/SCM (buat PR, status CI) masuk lingkup Plaesy? Saat ini hanya teks PR.
2. Apakah `authz` perlu dipasang ke CLI? Itu menentukan status sekitar 8 baris OPN, NMB, dan HLD.
3. Apakah kategori luar domain tetap dicatat sebagai inventori atau dipindah ke arsip?
4. Tabel RP-001..046 tidak ada di checkout ini. Pemetaan RP dan backlog ditunda sampai tabel itu tersedia.
