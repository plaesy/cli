# Fitur yang kurang di Plaesy untuk kemampuan yang sudah ada

Berkas ini mencatat kemampuan yang seharusnya ada karena Plaesy sudah punya modul atau perintah yang terkait. Kemampuan ini tidak harus ada di produk pesaing mana pun.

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
| FTR-RELAY-001 | `crates/plaesy/adapter/relay/src/relay.rs:650` (`release_claim`), `crates/plaesy/interface/cli/src/cli/relay.rs:21-56` (Send, Inbox, Wait, Claim, Ack) | Consumer yang mengklaim pesan mati. Klaim ditahan sampai lease habis (default 300 detik). | Kemampuan: `release_claim` ada di domain dan dipakai lewat HTTP agen (`interface/cli/src/cli/agent_http.rs:129,568-580`), tetapi `plaesy relay` tidak punya perintah release. | 1 | source-reviewed | open | Tambah `plaesy relay release` yang memakai token klaim, sejajar dengan `ack`. |
| FTR-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:45-97` (varian `Action`), `:316-327` (`remove` menghapus `.runs.jsonl`) | Pengguna ingin mengubah jadwal atau prompt automation. | Kemampuan: `pause` dan `resume` sudah ada, tetapi definisi tidak bisa diubah. Pengguna harus `rm` lalu `create`, dan `rm` menghapus riwayat run. | 2 | source-reviewed | open | Tambah `automation edit` yang mempertahankan riwayat run dan memvalidasi jadwal dengan cara yang sama seperti `create`. |
| FTR-AUTOMATION-002 | `crates/plaesy/interface/cli/src/cli/automation.rs:97-100` (`RunDue { path }`) | Pengguna ingin melihat automation yang jatuh tempo tanpa mengantrekan. | Kemampuan: `run-due` langsung mengantrekan dan menandai `last_run`. Tidak ada cara pratinjau. | 1 | source-reviewed | open | Tambah `--dry-run` yang menghitung daftar tanpa menulis apa pun. |
| FTR-RELAY-002 | `crates/plaesy/adapter/relay/src/relay.rs:737` (`purge_completed`) | Pesan relay yang sudah selesai menumpuk di `relay.sqlite`. | Kemampuan: `purge_completed` ada di domain, tetapi tidak punya pemanggil di `crates/plaesy` di luar `relay.rs` (pencarian nama fungsi). | 1 | source-reviewed | open | Ekspos lewat `plaesy relay purge --older-than <durasi>`, atau jadwalkan pembersihan di `run-due`. |

## Observasi (bukan kekurangan, tidak masuk tabel)

- **Relay memakai lease yang kedaluwarsa.** Klaim yang lease-nya habis kembali ke `menunggu`. Ini perilaku yang benar. Yang kurang hanya cara melepas klaim lebih awal (FTR-RELAY-001).
- **Hapus notifikasi per ID sudah ada.** `notify clear --id` (`interface/cli/src/cli/notify.rs:37-42`) memenuhi kebutuhan yang tadinya dicurigai kurang.
