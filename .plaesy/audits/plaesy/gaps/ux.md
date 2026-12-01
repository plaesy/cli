# Gap UX di Plaesy: alur CLI dan MCP yang membingungkan

Berkas ini mencatat gap pada alur CLI dan MCP, pesan error, dan keadaan yang tidak tertangani. Prinsipnya adalah prinsip usability: pesan harus menjelaskan keadaan dan langkah berikutnya, dan satu konsep dijelaskan dengan satu nama. Aturan severitas, label bukti, dan ID ada di [README gaps](README.md#temuan-di-plaesy). Observasi tidak masuk tabel.

Revisi kode yang ditinjau: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`. Tanggal: 2026-12-01.

| ID | Lokasi | Kondisi pemicu | Prinsip atau aturan yang dilanggar | Severitas | Bukti | Status | Rekomendasi |
|---|---|---|---|---|---|---|---|
| UX-AUTO-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:514-515` (pesan "run-due skipped: another pass is active"), `:360-395` (`PassLock`) | Lock `.run-due.lock` tertinggal setelah crash. Penjadwalan diam sampai 24 jam. | Prinsip: pesan harus menjelaskan keadaan dan langkah berikutnya. Pesan tidak menyebut umur lock, lokasi berkas, atau cara membersihkannya. | 2 | source-reviewed | open | Tampilkan umur lock, path berkas, dan perintah atau langkah untuk membersihkannya jika umurnya lebih dari beberapa menit. |
| UX-CLI-001 | `crates/plaesy/interface/cli/src/cli/mod.rs:157,159,185` (Automation, ChatSchedule), `crates/plaesy/adapter/memory/src/schedule/mod.rs` | Pengguna ingin menjadwalkan agen. Tiga modul dengan nama mirip tersedia. | Prinsip: satu konsep, satu nama. Tiga penjadwalan (`automation`, `chat-schedule`, jadwal memori) tanpa penjelasan tentang perbedaannya. | 1 | documented (komentar `///` di `automation.rs:45-97`, `chat_schedule.rs`), source-reviewed | open | Tulis perbedaan ketiganya di `--help` dan `docs/commands/`. Pertimbangkan menggabungkan jika fungsinya tumpang tindih. |

## Observasi (bukan pelanggaran, tidak masuk tabel)

- **Error dari `run-due` tidak menyebut automation mana yang gagal.** Ini terkait BUG-AUTO-001, yang sudah mencatat perilakunya. Perbaikan BUG-AUTO-001 otomatis memperbaiki bagian ini.
- **Pesan error `hygiene --strict`** (`crates/plaesy/adapter/memory/src/cli/dispatch.rs:73`) mencetak detail kegagalan ke stderr sebelum keluar. Ini sesuai aturan stdout. Tidak ada gap yang tercatat.
