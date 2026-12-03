# ADR 0001: Skema IR desain-kode dan target pertama

- Status: accepted
- Tanggal: 2026-12-03
- Pengambil keputusan: owner repositori (keputusan pemilik, 2026-12-03)
- Berlaku untuk: `design-ir/1`, konversi desain ↔ IR ↔ kode, dan target codegen pertama
- Terkait: task vault `chore-decide-design-code-ir-schema-and-target-adr`; ADR 0010 dan 0009 di vault (`projects/plaesy-cli/decisions/`)

## Context

Plaesy perlu mengubah desain menjadi kode dan kode menjadi desain tanpa menyimpan dua sumber kebenaran. Sebelum importer, exporter, atau codegen dibuat, perlu kepastian tentang:

- format IR yang kanonik dan versinya;
- kumpulan node dan token yang didukung;
- cara setiap arah konversi menangani konstruksi yang tidak bisa dipetakan;
- sumber desain dan target kode pertama;
- kebijakan edit untuk perubahan manual di kedua sisi.

Keadaan saat ini:

- Skema yang berlaku ada di `crates/plaesy/adapter/design-ir/tests/fixtures/irvalidate/schemas/design-ir-1.schema.json`. Skema memakai `const: "design-ir/1"` dan enum kind node `frame`, `rect`, `text`, `image`, `vector`, `instance`, `opaque`.
- Token sudah memakai bentuk W3C DTCG (`$value`, `$type`, alias `{...}`).
- Modul `crates/plaesy/adapter/design-ir/src/designir/` memiliki validasi, lenient reader, codegen Rust/Dioxus, round trip struktural, dan blok terkelola dengan source map.
- Korpus sintetis berisi 20 fixture di `crates/plaesy/adapter/design-ir/tests/fixtures/design/corpus/design-ir-1/`.
- Dua ADR desain lama (vault 0001 dan 0007) sudah digantikan oleh ADR 0010 (vault), yang menyatakan sumber dan target pertama sebagai keputusan delegasi. ADR 0010 juga memuat pernyataan bahwa sumber dan target "tidak boleh dipilih di ADR ini", sehingga ada pertentangan internal yang perlu diselesaikan di sini.

## Decision

### 1. Skema dan versi

- IR desain kanonik adalah JSON UTF-8 dengan `version: "design-ir/1"`.
- Skema validasi bentuk adalah berkas JSON Schema (draft 2020-12) yang tercantum di Context. Skema ini adalah artefak yang diuji; perubahannya mengikuti aturan versi di bawah.
- Aturan versi lintas-IR (MAJOR/MINOR, field `extensions`, ID, laporan kehilangan, batas input 5 MB dan kedalaman 64) mengikuti ADR 0009 di vault. ADR ini tidak mengubahnya.
- Perubahan yang mengubah arti (rename, hapus kind, ubah makna field) menaikkan MAJOR. Penambahan kind atau field opsional menaikkan MINOR.

### 2. Model node

Setiap node memiliki `id` stabil dan `type` (kind). Enum kind pada skema adalah:

| Kind | Field wajib | Catatan |
|---|---|---|
| `frame` | `id`, `children` | Kontainer; boleh memiliki `layout` |
| `rect` | `id` | Bentuk dasar |
| `text` | `id`, `text` | `text` tidak boleh kosong |
| `image` | `id`, `src` | `src` merujuk aset |
| `vector` | `id` | Path yang tidak dipetakan disimpan sebagai data opaque |
| `instance` | `id`, `component`, `variant` | `component` harus merujuk `cp_` yang ada |
| `opaque` | `id`, `construct`, `source` | Konstruksi tak terpetakan dengan lokasi sumber |

- `x`, `y`, `width`, `height` opsional dan hanya dipakai bila `layout.mode` bukan `auto`.
- `layout.mode`: `none` atau `auto`. `auto` wajib memiliki `direction`; `gap`, `padding`, `align`, `wrap` opsional.
- `style`: `fill`, `stroke`, `radius`, `shadow`, `opacity`, `font`, `text_color`. Setiap nilai berupa rujukan token atau literal.

### 3. Token

- Grup: `color`, `space`, `radius`, `font`, `shadow`. Nama berformat `kategori.nama`.
- Rujukan token harus ada dan kategorinya harus sesuai tempat pemakaian.
- Nilai literal hanya dipakai bila tidak ada token yang cocok.

### 4. Komponen dan variant

- `components` berisi `id` (`cp_...`), `name`, `root` (satu node), dan `variants`.
- Komponen tidak boleh merujuk dirinya sendiri, langsung maupun lewat instance di dalamnya.
- Nilai `variant` pada instance harus berasal dari daftar variant komponennya.

### 5. Aturan semantik

Aturan ini diperiksa oleh `domain/design` dan adapter `design-ir`, dan dibuktikan oleh fixture negatif per aturan:

- `id` node dan komponen unik dalam satu desain;
- setiap node memiliki paling banyak satu induk;
- `instance.component` dan `instance.variant` valid;
- rujukan token valid dan kategorinya cocok;
- `layout.mode = auto` wajib memiliki `direction`;
- node `text` memiliki teks dan node `image` memiliki `src`.

### 6. Stabilitas ID

- ID node tidak diubah saat edit dan tidak dipakai ulang setelah dihapus.
- Impor dan ekspor mempertahankan ID yang sudah ada. ID baru dibuat hanya untuk node yang belum punya ID.

### 7. Source map dan koordinat

- Kode yang dihasilkan dibungkus blok terkelola dengan marker `// BEGIN plaesy design-ir/1 <id>` dan `// END plaesy design-ir/1`.
- Source map mencatat tiap node sebagai `(id, baris awal, baris akhir)`. Nomor baris dihitung di dalam blok, dengan baris `BEGIN` sebagai baris 1.
- Path semantik: `id` node adalah kunci; posisi di kode hanya diturunkan dari source map, tidak disimpan di IR.

### 8. Konversi dan kehilangan

| Arah | Masukan | Keluaran | Yang tidak didukung |
|---|---|---|---|
| desain → IR | format desain Plaesy (JSON) | `design-ir/1` | Dicatat sebagai `opaque` dengan `source` |
| IR → desain | `design-ir/1` | format desain Plaesy | Dilaporkan sebagai kehilangan; tidak dibuang diam-diam |
| IR → kode | `design-ir/1` | Rust modul dengan komponen Dioxus 0.7.10 | Dilaporkan sebagai kehilangan |
| kode → IR | Rust modul hasil codegen | `design-ir/1` | Kode di luar blok terkelola tidak diurai |

Aturan kehilangan:

- Tidak ada konstruksi yang dibuang tanpa laporan.
- Setiap kehilangan menyebut ID node (atau lokasi sumber), kind, dan alasannya.
- Node `opaque` menyimpan konstruksi asli agar ekspor ulang dapat mengembalikannya.

### 9. Kebijakan edit: B (guarded merge)

- Edit di dalam blok terkelola dibaca kembali lewat source map dan ID.
- Edit di luar blok terkelola dipertahankan apa adanya dan tidak diurai.
- Sinkronisasi dua arah penuh ditolak.

### 10. Target dan sumber pertama

- Sumber desain pertama: format JSON desain Plaesy sendiri (`design-ir/1`). Tidak ada alat desain pihak ketiga.
- Target kode pertama: Rust dengan komponen Dioxus, versi `=0.7.10` (sesuai `Cargo.toml` workspace). Ini sejalan dengan adapter codegen pertama di ADR 0002.
- Target dan sumber lain: `UNKNOWN`, lihat Consequences.

### 11. Metrik fidelity

- Metrik: round trip struktural per fixture, yaitu ID node, hierarki, kind, scope, dan nilai token harus identik setelah IR → modul Rust → IR.
- Ambang: 100% pada korpus 20 fixture.
- Agregasi: hasil dilaporkan per fixture dan agregat; satu kegagalan membuat run gagal.
- Fidelity piksel tidak diklaim.

## Consequences

- Positif: satu IR untuk app (ADR 0006 di vault) dan konversi kode; validator dan fixture negatif menjadi gerbang yang bisa dijalankan, bukan kata kunci saja.
- Positif: target dan sumber pertama sekarang tercatat sebagai keputusan, sehingga implementasi importer dan codegen baru boleh mulai di atas kontrak ini.
- Negatif: korpus masih sintetis. Klaim fidelity berlaku untuk korpus ini, belum untuk desain nyata.
- Negatif: field kind pada skema bernama `type`, bukan `kind` seperti di ADR 0010. Nama `type` dipertahankan untuk kompatibilitas dengan fixture yang ada.
- Konflik yang diselesaikan: ADR 0010 di vault menyatakan sumber dan target "tidak boleh dipilih" di bagian Keputusan, tetapi mencantumkannya sebagai keputusan delegasi di Open items. ADR ini menerima pilihan tersebut. ADR 0010 tidak diubah; ADR ini tidak menggantikannya karena isi konversi dan edit policy tetap sama.
- Tidak ada renderer lain yang dipilih. Target selain Rust/Dioxus tetap `UNKNOWN`.

### Open items

| Item | Status | Pemilik | Pemicu tinjauan |
|---|---|---|---|
| Korpus dari desain nyata (menggantikan korpus sintetis) | UNKNOWN | Owner repositori | Sebelum klaim fidelity di luar korpus sintetis |
| Fidelity piksel | Tidak diklaim | Owner repositori | Jika ada kebutuhan render identik |
| Sumber desain kedua (misalnya format desain pihak ketiga) | UNKNOWN; perlu ADR tersendiri | Owner repositori | Sebelum impor format kedua dimulai |
| Target kode kedua (selain Rust/Dioxus) | UNKNOWN | Owner repositori | Sebelum codegen target kedua dimulai |
| Edit policy untuk round trip kode → IR di luar blok terkelola | Tidak diurai (sesuai kebijakan B) | Owner repositori | Jika ada kebutuhan mengedit di luar blok |
