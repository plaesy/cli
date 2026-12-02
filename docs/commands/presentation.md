# plaesy presentation

Membaca dan menulis presentasi PPTX untuk subset workflow presentation yang dipilih pemilik.
Cakupannya sengaja kecil. Ini bukan klaim fidelitas PPTX umum.

## Perintah

```sh
plaesy presentation import deck.pptx --out deck.json   # atau tanpa --out untuk stdout
plaesy presentation export deck.json --out deck.pptx
plaesy presentation render deck.pptx                    # juga menerima deck.json
```

- `import` membaca `.pptx` menjadi deck JSON.
- `export` menulis deck JSON menjadi `.pptx`.
- `render` mencetak outline teks deterministik. Keluaran ini dibandingkan persis dengan korpus referensi.

## Yang didukung

| Bagian | Impor | Ekspor |
|---|---|---|
| Urutan slide | ya | ya |
| Judul (placeholder `title`/`ctrTitle`) | ya | ya |
| Paragraf teks (kotak teks dan placeholder isi) | ya | ya |
| Nama layout | ya | ya; layout kosong memakai `Kosong` |
| Nama tema | ya | ya; deck tanpa tema memakai `Plaesy` |
| Catatan pembicara | ya | ya; baris kosong tidak dipertahankan |

## Yang tidak didukung

Gambar, grafik, tabel, media, objek tertanam, animasi, transisi, grup, dan konektor tidak dibaca.
Setiap kemunculannya dicatat sebagai `lost` (nomor slide, jenis, keterangan). Perintah mencetaknya ke stderr,
dan keluaran `render` menampilkannya di bagian "Tidak didukung". Ekspor tidak menulis bagian ini.

## Batas

| Batas | Nilai |
|---|---|
| Ukuran berkas `.pptx` | 32 MiB |
| Ukuran satu bagian setelah dekompresi | 8 MiB |
| Total setelah dekompresi | 64 MiB |
| Jumlah entri ZIP | 2000 |
| Rasio dekompresi per bagian | 100 |
| Slide per deck | 500 |
| Teks per slide | 64 KiB |

Pelanggaran batas menghasilkan galat bertipe dan tidak pernah menulis keluaran parsial.

## Paket keluaran

Paket yang ditulis adalah paket minimal: satu master, satu tema per nama, satu layout per nama layout, dan satu master catatan.
Kompatibilitas dengan Microsoft PowerPoint belum diverifikasi. Pengujian hanya membaca ulang paket dengan pembaca Plaesy.

## Keputusan dan batasan

- Cakupan subset adalah keputusan delegasi yang dapat dicabut pemilik. Lihat `high_feature-deliver-selected-presentation-authoring-workflow`.
- Ambang fidelitas terhadap korpus PPTX nyata belum ditetapkan. Korpus di repositori hanya berisi deck buatan.
- Tidak ada rendering visual. `render` hanya menghasilkan outline teks.
