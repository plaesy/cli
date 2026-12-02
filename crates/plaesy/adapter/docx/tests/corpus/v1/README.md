# Corpus DOCX v1

Empat dokumen OOXML (WordprocessingML) yang ditulis tangan dengan bentuk elemen yang
biasa dihasilkan Word. Setiap folder adalah isi paket DOCX tanpa pembungkus ZIP. Tes
membungkusnya saat dijalankan.

- `basic`: heading, run tebal/miring/garis bawah, tab, bookmark, paragraf kosong.
- `lists`: daftar berpeluru dan bernomor dengan level, `numId` tanpa definisi, dan `numId` 0.
- `tables`: tabel dengan baris tidak rata dan sel berparagraf ganda.
- `unsupported`: konstruksi di luar model (gambar, tautan, bidang, catatan kaki, komentar,
  simbol, formatting yang tidak dimodelkan, `sectPr`), yang harus muncul di laporan kehilangan.

`expected.json` berisi jumlah blok dan laporan kehilangan yang diharapkan.

Corpus ini tidak dibuat oleh Word. Corpus ini menguji perilaku pembaca terhadap bentuk
elemen yang sudah diketahui. Ambang fidelitas terhadap corpus DOCX yang disetujui
pemilik belum ada.
