# Skeleton inventori fitur (`<product>/features/README.md`)

Salin ke `.plaesy/audits/<product>/features/README.md` dan isi semua bagian. File ini berbahasa Indonesia.

```markdown
# <Product>: inventori fitur

**Produk:** <nama produk>
**Commit yang disematkan:** `<sha penuh>`
**Tanggal inventori:** <YYYY-MM-DD>
**Cakupan:** <area yang dicakup dan yang tidak>
**Metode:** <dokumen dan kode yang dibaca; tidak ada build atau tes kecuali diotorisasi>

**Arti status:**
- `belum`: tidak ada kode yang cocok dengan tes.
- `sebagian`: kode dan tes cocok, tetapi hanya sebagian perilaku; bukti ada di catatan di bawah tabel.
- `ada`: perilaku lengkap tercakup; hanya dipakai jika sudah diverifikasi.

Prefiks ID: `<PREFIX>`, nomor tiga digit. ID tidak pernah dipakai ulang.

| ID | Fitur (perilaku yang bisa diuji) | Sumber | Kategori | Status di plaesy |
|---|---|---|---|---|
| <PREFIX>-001 | <satu perilaku yang bisa diuji> | <permalink ke commit yang disematkan> | <kategori> | belum |

## Catatan bukti untuk status `sebagian` dan `ada`

- **<PREFIX>-001**: modul `crates/<path>` dan tes `<nama tes>` mencakup <bagian perilaku>. Bagian yang belum tercakup: <...>.

## Catatan

- <baris yang dikeluarkan, duplikat yang digabung, atau hal lain yang perlu diketahui pembaca>.
```
