# WordCraft: gap analysis

- **Revisi upstream:** `29d862fabca05ba1e273a60041905c5ee8a7fb52`.
- **Ledger:** [README](../../wordcraft/README.md).
- **Baris:** 488. belum 487, sebagian 1. Tidak ada `ada`.
- **Disposisi:** luar domain. WordCraft adalah pengolah kata (format karakter, tabel, paragraf, referensi, surat massal, komentar, revisi, tinta, persamaan). Hanya inspeksi dokumen yang bersinggungan dengan Plaesy.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| WRD-377 | CLI `inspect`: membaca paragraf dan tabel sebagai JSON | `support/analysis/src/validate/docx.rs`, `docx_test.rs` | Hanya validasi struktur; tidak ada penyuntingan atau format WordCraft |

## Belum per kategori

Sebaran terbesar: Format karakter 38, Tabel 37, Tampilan 27, Paragraf 27, Referensi 25, Pencarian dan koreksi 22, Gambar 22, Surat massal 21, Tata letak halaman 20, Gaya 20, Sisipan 18, Makro dan agen 18, Riwayat versi 16, Bidang dan konten 16, Revisi 14, Ekspor 14, Berkas 14, Impor 13, Bentuk dan teks 13, Lain-lain 12, Daftar 12, Bagan dan SmartArt 12, Pembanding dan pembatasan 11, Komentar 11, Header dan footer 11, Tinta 7, Persamaan 6, Aksesibilitas 6, Cetak 4.

Semua luar domain. Kategori "Makro dan agen" (18) dan "Riwayat versi" (16) punya irisan konseptual dengan Plaesy, tetapi tidak ada padanan di `crates/` yang ditemukan.

## Diskrepansi

- Tidak ada diskrepansi yang dicatat di pemeriksaan ini.
