# FigCraft: gap analysis

- **Revisi upstream:** `e1883565479f3c763488fe0d7a149fafee33ebb9`.
- **Ledger:** [README](../../figcraft/README.md).
- **Baris:** 239. belum 233, sebagian 6. Tidak ada `ada`.
- **Disposisi:** luar domain. FigCraft adalah editor desain antarmuka (kanvas, auto layout, komponen, variabel, prototipe, Dev Mode). Kategori ekspor dan impor, serta platform dan otomasi, punya irisan parsial dengan `codegen-*` dan `design-ir`.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| FGC-001 | Zoom mempertahankan titik di bawah kursor | Kanvas tidak ada di `crates/`; catatan inventori | Luar domain |
| FGC-036 | Undo dan redo tak terbatas | `interface/client/src/shared/canvas/history.rs` | Riwayat kanvas, bukan dokumen desain |
| FGC-153 | Variabel warna, angka, string, boolean dalam koleksi dan mode | Tidak dipetakan ke path di sini (lihat catatan inventori) | |
| FGC-155 | Alias merujuk token yang ada | Tidak dipetakan ke path di sini | |
| FGC-160 | Ikatan variabel ke properti sesuai tipe | Tidak dipetakan ke path di sini | |
| FGC-178 | Kode CSS, SwiftUI, Compose, Flutter untuk layer | `crates/plaesy/adapter/codegen-*` (HTML, React, Vue, Leptos tidak dicakup) | Target bahasa berbeda |

## Belum per kategori

| Kategori | Jumlah | Disposisi |
|---|---:|---|
| Auto layout | 40 | luar |
| Komponen dan variant | 29 | luar |
| Ekspor dan impor | 26 | dalam, parsial (`codegen-*`, `import-*`) |
| Seleksi dan transformasi | 20 | luar |
| Style dan variabel | 15 | luar, parsial (`design-ir`) |
| Teks | 14 | luar |
| Platform dan otomasi | 14 | luar |
| Kanvas dan navigasi | 14 | luar |
| Prototipe | 13 | luar |
| Paint dan efek | 11 | luar |
| Layer dan struktur | 10 | luar |
| Kolaborasi | 10 | dalam, parsial (sinkron `adapter/sync`) |
| Dev Mode | 9 | luar |
| Vektor dan bentuk | 8 | luar |

## Diskrepansi

- **Catatan bukti tidak dipetakan:** lima dari enam baris sebagian tidak punya path di baris sendiri. Catatan di inventori perlu dibaca untuk memastikan buktinya.
