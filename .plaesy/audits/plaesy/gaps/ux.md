# Gap UX di Plaesy: alur CLI dan MCP yang membingungkan

Berkas ini mencatat gap pada alur CLI dan MCP, pesan error, dan keadaan yang tidak tertangani. Prinsipnya adalah prinsip usability: pesan harus menjelaskan keadaan dan langkah berikutnya, dan satu konsep dijelaskan dengan satu nama.

Revisi kode yang ditinjau: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`. Tanggal: 2026-12-01.

**ID.** `<JENIS>-<AREA>-NNN`, dengan NNN tiga digit mulai 001 per area. ID tidak pernah dipakai ulang. AREA adalah area modul Plaesy: `CHAT`, `AUTOMATION`, `RELAY`, `MEM`, `TASK`, `CLI`, `MCP`, `ACP`, `IDENT`, `AUTHZ`, `RUN`.

**Pelanggaran dan observasi.** Setiap baris tabel adalah pelanggaran: ada prinsip, kontrak, atau aturan yang dilanggar. Observasi tidak melanggar prinsip, hanya dicatat di bagian akhir, dan tidak masuk tabel.

**Skala severitas, 0 sampai 4.** Dihitung dari dampak dan frekuensi.

- 0: tidak ada masalah.
- 1: kecil. Ketidaknyamanan atau kasus jarang, dan ada jalan keluar.
- 2: sedang. Alur salah atau terblokir, atau dampak pada data yang bisa dipulihkan, dan jalan keluarnya tidak jelas.
- 3: serius. Hasil salah atau paparan keamanan pada kondisi yang wajar, atau kehilangan data pada alur normal.
- 4: katastrof. Kehilangan data atau kompromi keamanan pada konfigurasi default tanpa tindakan pengguna.

Jika dua penilai berbeda, pakai nilai yang lebih tinggi kecuali ada alasan kuat. Penilaian saat ini dibuat oleh satu penilai dan belum ditinjau ulang.

**Label bukti.** `documented` (dokumen atau komentar `///`), `source-reviewed` (kode dibaca, perilaku tidak dijalankan), `test-read` (assertion tes dibaca), `test-executed` (tes dijalankan dengan perintah scoped), `runtime-verified` (perilaku diamati saat program berjalan), `UNKNOWN` (belum diverifikasi).

**Status.** `open`, `fixed`, atau `won't-fix`.

| ID | Lokasi | Kondisi pemicu | Prinsip atau aturan yang dilanggar | Severitas | Bukti | Status | Rekomendasi |
|---|---|---|---|---|---|---|---|
| UX-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:514-515` (pesan "run-due skipped: another pass is active"), `:360-395` (`PassLock`) | Lock `.run-due.lock` tertinggal setelah crash. Penjadwalan diam sampai 24 jam. | Prinsip: pesan harus menjelaskan keadaan dan langkah berikutnya. Pesan tidak menyebut umur lock, lokasi berkas, atau cara membersihkannya. | 2 | source-reviewed | open | Tampilkan umur lock, path berkas, dan perintah atau langkah untuk membersihkannya jika umurnya lebih dari beberapa menit. |
| UX-CLI-001 | `crates/plaesy/interface/cli/src/cli/mod.rs:157,159,185` (Automation, ChatSchedule), `crates/plaesy/adapter/memory/src/schedule/mod.rs` | Pengguna ingin menjadwalkan agen. Tiga modul dengan nama mirip tersedia. | Prinsip: satu konsep, satu nama. Tiga penjadwalan (`automation`, `chat-schedule`, jadwal memori) tanpa penjelasan tentang perbedaannya. | 1 | source-reviewed (komentar `///` di `automation.rs:45-97` dan `chat_schedule.rs` ikut dibaca) | open | Tulis perbedaan ketiganya di `--help` dan `docs/commands/`. Pertimbangkan menggabungkan jika fungsinya tumpang tindih. |

## Observasi (bukan pelanggaran, tidak masuk tabel)

- **Error dari `run-due` tidak menyebut automation mana yang gagal.** Ini terkait BUG-AUTOMATION-001, yang sudah mencatat perilakunya. Perbaikan BUG-AUTOMATION-001 otomatis memperbaiki bagian ini.
- **Pesan error `hygiene --strict`** (`crates/plaesy/adapter/memory/src/cli/dispatch.rs:73`) mencetak detail kegagalan ke stderr sebelum keluar. Ini sesuai aturan stdout. Tidak ada gap yang tercatat.
