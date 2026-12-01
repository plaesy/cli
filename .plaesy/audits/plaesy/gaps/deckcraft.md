# DeckCraft: gap analysis

- **Revisi upstream:** `5c698493bc1f7ec36f90deb29df247b93330e654`.
- **Ledger:** [README](../../deckcraft/README.md).
- **Baris:** 366. belum 365, sebagian 1. Tidak ada `ada`.
- **Disposisi:** luar domain. Produk ini editor presentasi (teks, slide, animasi, transisi, tema, master, bagan, SmartArt, presenter).

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| DCK-005 | Membaca struktur paket `.pptx` (OPC, content types, relasi, `presentation.xml`) dan jumlah slide | `support/analysis/src/validate/pptx.rs`, `pptx_test.rs` | Hanya membaca struktur untuk validasi; tidak ada penyuntingan |

## Belum per kategori

Kategori tidak dirinci per baris. Sebaran: Teks 44, Presenter 43, Berkas 33, Susun 23, Animasi 21, Tampilan 19, Transisi 18, Gambar 18, Format 18, Slide 16, Ekspor 16, Tabel 12, Media 12, Bentuk 12, Tema 11, Platform 10, Master 10, Bagan 10, Otomasi 9, Tinjauan 6, SmartArt 3, Layout 1.

Disposisi semua luar domain. Plaesy tidak punya editor presentasi, dan tidak ada rencana itu dalam inventori Plaesy.

## Diskrepansi

- **Tag tidak konsisten:** teks DCK-005 memuat "[DeckCraft: ada]", padahal statusnya `sebagian`. Tag itu perlu dihapus dari teks inventori.
