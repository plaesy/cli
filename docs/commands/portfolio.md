# plaesy portfolio

Proyek, paket kerja, status, waktu, jadwal, dan rekap, untuk subset workflow manajemen proyek yang dipilih pemilik.
Cakupannya sengaja kecil. Ini bukan klaim paritas dengan OpenProject.

Data disimpan di satu berkas JSON, default `.plaesy/portfolio.json` (ubah dengan `--store`). Berkas memuat `"schema": 1`.
Berkas dengan skema lain ditolak.

## Peran

Setiap perintah menerima `--as viewer|member|manager` (default `manager`). Ini peran lokal, bukan identitas yang diautentikasi.

| Aksi | viewer | member | manager |
|---|---|---|---|
| Lihat jadwal, rekap, ekspor | ya | ya | ya |
| Tambah atau ubah paket, ubah status, catat waktu, impor | tidak | ya | ya |
| Buat proyek | tidak | tidak | ya |

## Perintah

```sh
plaesy portfolio project-add web --name "Web"
plaesy portfolio package-add p1 --project web --title "Desain" --start 2026-01-01 --due 2026-01-05
plaesy portfolio package-add p2 --project web --title "Rilis" --due 2026-01-20 --depends-on p1
plaesy portfolio package-status p1 in-progress
plaesy portfolio time-log p1 --minutes 90 --author ani --date 2026-01-03
plaesy portfolio schedule web
plaesy portfolio report web --as-of 2026-01-10
plaesy portfolio import web paket.csv        # atau paket.json
plaesy portfolio export web --format csv     # atau --format json, --out berkas
```

`project-add` memerlukan ID proyek unik dan `--name`. `package-add` memerlukan ID paket unik di seluruh portfolio, `--project`, dan `--title`; `--start` dan `--due` memakai `YYYY-MM-DD`, sedangkan `--depends-on` boleh diulang. `time-log` memerlukan `--minutes` (1–1440) dan `--author`; `--date` default ke hari ini dan `--id` default ke ID entri otomatis. Format ekspor default adalah CSV; `--out` menulis ke berkas, jika tidak hasil dikirim ke stdout.

## Siklus status

```text
todo -> in-progress -> done
 |           |          |
 v           v          v
cancelled <- (dari todo atau in-progress)
done -> in-progress        (dibuka kembali)
cancelled -> todo          (dihidupkan kembali)
```

Transisi lain ditolak. Misalnya `todo` ke `done` harus lewat `in-progress`.

## Jadwal

- Paket mulai paling cepat sehari setelah semua dependensinya selesai. Dependensi harus di proyek yang sama.
- Tanggal mulai sendiri hanya bergeser ke belakang. Kolom `geser` mencatat berapa hari.
- Durasi dipertahankan (jatuh tempo dikurangi tanggal mulai asli). Tanpa tanggal mulai sendiri, durasinya nol.
- `terlambat` mencatat berapa hari selesai dijadwalkan melewati jatuh tempo.
- Dependensi melingkar ditolak dengan daftar ID yang terlibat.

## Impor dan ekspor

Kolom atau field: `id`, `title`, `status` (wajib); `start`, `due` (`YYYY-MM-DD`); `depends_on` (CSV: dipisah `;`; JSON: larik).

- ID yang sudah ada dengan isi sama: `tidak berubah`.
- ID yang sudah ada dengan isi berbeda: `konflik`. Data yang ada dipertahankan dan perbedaannya dicetak ke stderr.
- Baris tidak valid, atau dependensi yang tidak pernah terpenuhi: `ditolak`, beserta alasannya.
- Dependensi boleh merujuk baris lain di berkas yang sama.
- Kolom atau field yang tidak dikenal tidak diimpor. Namanya dicetak sebagai peringatan, bukan dibuang diam-diam.

## Batasan dan UNKNOWN

- Skala dan kinerja belum ditetapkan. Ambangnya menunggu tugas NFR yang disetujui. Tidak ada angka yang diklaim di sini.
- Identitas dan autentikasi belum terhubung ke `plaesy principal`. Peran diberikan lewat `--as`.
- Lisensi, edisi, dan modul OpenProject yang dipilih belum dicatat. Daftar fitur yang dicakup adalah keputusan delegasi yang dapat dicabut pemilik (`high_feature-deliver-selected-project-portfolio-management-workflow`).
- Tanggal acuan lewat tempo dan entri waktu memakai hari ini bila `--as-of` atau `--date` tidak diberikan. Hasil bergantung pada tanggal saat perintah dijalankan.
