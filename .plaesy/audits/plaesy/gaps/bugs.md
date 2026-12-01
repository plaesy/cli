# Bug di Plaesy: pelanggaran kontrak atau invarian

Berkas ini mencatat perilaku yang melanggar kontrak, invarian, atau konvensi yang tertulis di kode atau di AGENTS.md.

Revisi kode yang ditinjau: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007` (`crates/` tidak berubah sejak itu). Tanggal: 2026-12-01.

**ID.** `<JENIS>-<AREA>-NNN`, dengan NNN tiga digit mulai 001 per area. ID tidak pernah dipakai ulang. AREA adalah area modul Plaesy: `CHAT`, `AUTOMATION`, `RELAY`, `MEM`, `TASK`, `CLI`, `MCP`, `ACP`, `IDENT`, `AUTHZ`, `RUN`.

**Pelanggaran dan observasi.** Setiap baris tabel adalah pelanggaran: ada prinsip, kontrak, atau aturan yang dilanggar. Observasi tidak melanggar prinsip, hanya dicatat di bagian akhir, dan tidak masuk tabel.

**Skala severitas, 0 sampai 4.** Dihitung dari dampak dan frekuensi.

- 0: tidak ada masalah.
- 1: kecil. Ketidaknyamanan atau kasus jarang, dan ada jalan keluar.
- 2: sedang. Alur salah atau terblokir, atau dampak pada data yang bisa dipulihkan, dan jalan keluarnya tidak jelas.
- 3: serius. Hasil salah atau paparan keamanan pada kondisi yang wajar, atau kehilangan data pada alur normal.
- 4: katastrof. Kehilangan data atau kompromi keamanan pada konfigurasi default tanpa tindakan pengguna.

Jika dua penilai berbeda, pakai nilai yang lebih tinggi kecuali ada alasan kuat. Penilaian saat ini dibuat oleh satu penilai dan belum ditinjau ulang.

**Label bukti.** `documented` (dokumen atau komentar `///`), `source-reviewed` (kode dibaca, perilaku tidak dijalankan), `test-read` (assertion tes dibaca), `test-executed` (tes dijalankan dengan perintah scoped).

**Status.** `open`, `fixed`, atau `won't-fix`.

| ID | Lokasi | Kondisi pemicu | Prinsip atau aturan yang dilanggar | Severitas | Bukti | Status | Rekomendasi |
|---|---|---|---|---|---|---|---|
| BUG-CHAT-001 | `crates/plaesy/interface/cli/src/cli/chat_tools.rs:457-464` (`web_fetch`), `crates/plaesy/support/common/src/chat_webhook.rs:76` | Flag `--tools --web` aktif. Model memanggil `web_fetch` pada URL `https` publik yang redirect ke `http://127.0.0.1/...` atau alamat privat. | Invarian: URL dicek (`https` untuk host mana pun, `http` hanya loopback). Aturan webhook: implementasi tidak mengikuti redirect. Pemeriksaan hanya sekali di awal, lalu `ureq` mengikuti redirect secara default. | 3 | source-reviewed (perilaku default `ureq` 3 belum diuji) | open | Matikan redirect pada agen `ureq`, atau validasi setiap hop. Tambah tes dengan server loopback yang redirect ke alamat non-loopback. |
| BUG-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:347-349` (`is_job_due`), `:413-421` (loop `run_due`) | Satu berkas automation berisi cron yang tidak bisa di-parse, misalnya karena diedit tangan atau parser berubah. `create` memvalidasi cron (`:187`), jadi ini hanya lewat edit. | Invarian: satu definisi rusak tidak menghentikan automation lain. `run_due` memakai `?` di dalam loop. | 2 | source-reviewed | open | Tangkap error per automation, catat namanya, lalu lanjutkan ke automation berikutnya. |
| BUG-AUTOMATION-002 | `crates/plaesy/interface/cli/src/cli/automation.rs:406-439` (`run_due`), pemanggil `:514` | `save` atau `append_run` gagal pada automation kedua. Automation pertama sudah tercatat dan `last_run`-nya sudah tersimpan. | Invarian: run yang sudah tercatat harus terlihat oleh pengguna. `run_due` mengembalikan `Err` tanpa daftar hasil parsial. | 1 | source-reviewed | open | Kembalikan hasil parsial bersama error, atau cetak hasil sebelum error. |
| BUG-AUTOMATION-003 | `crates/plaesy/interface/cli/src/cli/automation.rs:32` (`LOCK_MAX_AGE` 24 jam), `:360-395` (`PassLock`) | Proses `run-due` dihentikan paksa (SIGKILL atau terminasi) saat pass berjalan. `Drop` tidak berjalan dan `.run-due.lock` tertinggal. | Invarian: kunci tidak boleh memblokir penjadwalan lebih lama dari yang wajar. Batas 24 jam membuat penjadwalan diam selama satu hari. | 2 | source-reviewed | open | Simpan PID dan cek apakah proses masih hidup, atau pakai kunci OS yang otomatis lepas saat proses mati. |
| BUG-MEM-001 | `crates/plaesy/adapter/memory/src/cli/dispatch.rs:73,271`, `crates/plaesy/adapter/memory/src/config/mcp.rs:36` | `hygiene --strict` gagal, atau nama aplikasi di `mcp` tidak dikenal. | Konvensi AGENTS.md: kode library mengembalikan error bertipe (`thiserror`), tidak keluar dari proses. `std::process::exit` di kode adapter melewatkan destruktor dan tidak bisa diuji sebagai fungsi. | 1 | source-reviewed | open | Kembalikan error ke `interface/cli`. Hanya `main` atau lapisan CLI yang boleh memanggil `exit`. |

## Observasi (bukan pelanggaran, tidak masuk tabel)

- **Tes flaky `concurrent_workers_claim_a_task_only_once`** (`crates/plaesy/support/tasks/src/tasks/claim_test.rs:30-39`). Dua tes lulus di build pertama. Pengulangan 40 kali di `plaesy-tasks` lulus semua (`test-executed`, tanpa perubahan kode). Akar masalah yang dicatat di `.plaesy/context.md` belum ditemukan. Tidak ada pelanggaran yang bisa ditunjuk dari kode.
- **`unwrap` dan `expect` di kode library** (81 pemakaian). Hampir semuanya regex statis atau invariant bertanda. `designlint` tidak punya panic dari masukan pengguna. Tidak ada pelanggaran.
- **Keluaran protokol stdout** di `interface/mcp`, `interface/acp`, dan `adapter/memory/src/serve`. Tidak ada `println!` di jalur protokol. Hanya `eprintln!` di `interface/http/src/auth.rs`, yang sesuai aturan stdout.

## Pemeriksaan tanpa temuan

- `unwrap` dan `expect` di kode library (81 pemakaian) hampir semuanya regex statis atau invariant bertanda. `designlint` tidak punya panic dari masukan pengguna.
- `claim_one` (`support/tasks/src/tasks/claim.rs:97-110`) menangani sumber yang hilang sebagai `Ok(false)` lewat `NotFoundIn` dan `WrongStatus`.
- Lease relay kedaluwarsa dengan benar (`adapter/relay/src/relay.rs:550-590`).
- Pesan stdout di jalur protokol (MCP, ACP, dan service) tidak melanggar aturan.
