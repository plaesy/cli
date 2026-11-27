# Protokol agent internal: desain dan status implementasi

Status: sebagian sudah diimplementasikan (lihat "Status implementasi"). Bagian yang belum ada ditandai secara eksplisit sebagai desain.

## Tujuan

Agent di Plaesy mengirim pesan dan menerima hasil secara realtime, tanpa menunggu dependensi pihak ketiga. Tidak ada broker, tidak ada library A2A, tidak ada layanan terpisah yang harus dipasang.

## Yang sudah ada dan dipakai ulang

- **Relay lokal** (`plaesy relay`): antrean SQLite per tujuan. Pesan tahan lama dan harus di-ack.
- **Listener berbasis perubahan berkas** di `plaesy chat` dan `plaesy gateway serve`: bangun saat database relay berubah.
- **Server HTTP tanpa dependensi** (`plaesy remote serve`): sudah menangani loopback, token bearer untuk bind non-loopback, dan SSE.

## Bentuk protokol

Nama dan bentuk mengikuti pola yang sama dengan A2A supaya pemetaan nanti mudah. Ini bukan klaim kepatuhan terhadap A2A.

- **Agent Card**: `GET /.well-known/agent.json`, berisi `name`, `description`, `version`, `capabilities`, dan daftar `skills`.
- **Pesan**: `POST /message:send`. Bentuk utama: `{ "id", "from", "to", "text" }`. Bentuk alternatif: `{ "id", "from", "to", "parts" }` dengan `parts` berisi item `{ "kind": "text", "text" }` atau `{ "kind": "data", "data": {...} }`. Balasan `201` berisi `{ "id", "from", "to", "state" }`.
- **Tugas**: `GET /tasks/{from}/{id}` mengembalikan `{ "id", "from", "state" }`. Tugas diidentifikasi oleh pengirim dan ID, bukan ID saja, karena ID hanya unik per pengirim.
- **Push**: `GET /tasks/{from}/{id}/events` sebagai SSE, dengan event `task` setiap state berubah. Stream ditutup saat state terminal, dan `event: error` dikirim jika tugas tidak ada.
- **Batal**: `POST /tasks/{from}/{id}:cancel`. Mengembalikan `409` jika state tidak boleh berpindah ke `canceled`.
- **Minta input**: `POST /tasks/{from}/{id}:request-input` dengan `{ "agent", "leaseToken", "text" }`. Pekerja harus memegang lease dari klaim (`plaesy relay claim`), dan token itu dikirim ke rute ini. Balasan `200` berisi state `input-required`. Token basi, body tidak valid, atau tugas yang tidak dimiliki pengirim pada path mengembalikan error tanpa mengubah tugas, dan lease tetap berlaku. Klaim tidak tersedia lewat HTTP.
- **Jawaban input**: `POST /tasks/{from}/{id}:input` dengan `{ "text" }`. Hanya tugas `input-required` yang menerimanya; state lain mengembalikan `409`, teks kosong `400`, tugas tidak ada `404`. Balasan `200` berisi `{ "id", "from", "state" }` dengan state `working`.
- **Pertanyaan**: `GET` dan event SSE menyertakan `prompt` selama tugas `input-required`. Event SSE dikirim ulang bila seluruh isinya berubah, termasuk pertanyaan baru pada state yang sama.

Yang masih desain, belum ada di kode: artefak pada balasan tugas, dan part `file`.

## Status implementasi

Yang sudah ada dan teruji:

- Server: `plaesy agent serve` (default port 8765, hanya loopback). Jika `PLAESY_AGENT_TOKEN` diisi, setiap permintaan wajib `Authorization: Bearer <token>`.
- Tugas disimpan di tabel `relay_tasks` di database relay yang sama dengan pesan. Pesan dan tugas dibuat dalam satu transaksi, sehingga pesan tidak pernah ada tanpa tugasnya.
- `parts` (paling banyak 16 item) diterima sebagai alternatif `text`, tidak boleh keduanya. Pesan wajib punya minimal satu part `text` yang tidak kosong, supaya pembaca lama tetap bisa menampilkannya. Isi yang disimpan adalah `{"depth":0,"text":<gabungan part text dipisah baris baru>,"parts":[...]}`. Kunci objek `data` diurutkan, sehingga pengiriman ulang dengan urutan kunci berbeda tetap idempoten. Pengiriman `text` menyimpan byte yang sama seperti sebelumnya.
- Pengiriman ulang dengan ID dan isi yang sama bersifat idempoten: tidak ada pesan ganda, dan balasannya berisi state tugas saat ini (`201`). Isi yang berbeda untuk ID yang sama ditolak dengan `409`.
- Agent Card di `GET /.well-known/agent.json` berisi `name`, `description`, `version` (dari `CARGO_PKG_VERSION`), `capabilities`, dan `skills`. Kartu tidak memuat token, path database, atau path repositori. Kartu berada di balik aturan token yang sama dengan route lain: bila `PLAESY_AGENT_TOKEN` diisi, permintaan tanpa token yang benar ditolak `401`. `inputRequired` bernilai `true`. Kapabilitas yang belum ada (`pushNotifications`, `artifacts`) dinyatakan `false`.

Lifecycle tugas yang diterapkan oleh relay:

| Peristiwa di relay | Tugas |
| --- | --- |
| Pesan dikirim | `submitted` |
| Penerima mengklaim pesan (lease) | `working` |
| Penerima mengakui pesan (ack) | `completed`; lewat `working` bila masih `submitted` |
| Chat menampilkan pesan lalu mengakuinya sebagai tampilan (`ack --displayed`) | `displayed`; lewat `working` bila masih `submitted` |
| Klaim dilepas dan masih ada percobaan | tetap `working` |
| Klaim dilepas pada percobaan terakhir | `failed` |
| Lease diperpanjang (`renew`) | tetap `working` |
| Pengirim membatalkan | `canceled` |
| Penerima meminta input lewat lease yang masih berlaku | `input-required` |
| Pengirim menjawab (`:input`) | `working`; pesan bisa diklaim lagi dan jawabannya ikut di klaim berikutnya |

Aturan lease:

- Ack, pelepasan, dan perpanjangan hanya berlaku untuk pemilik lease yang belum kedaluwarsa. Token lama setelah klaim ulang ditolak.
- Perpanjangan (`renew`) mengganti waktu kedaluwarsa dengan `now + lease_seconds` (1..=86400). Perpanjangan tidak mengubah jumlah percobaan dan tidak mengubah state tugas. Lease yang sudah kedaluwarsa tidak bisa dihidupkan lagi lewat perpanjangan, meskipun belum ada klaim ulang.
- Perpanjangan tidak otomatis. Penerima yang butuh waktu lebih harus memanggil `plaesy relay renew` sebelum lease habis.

Aturan state terminal (`completed`, `displayed`, `failed`, `canceled`):

- Tidak ada transisi keluar dari state terminal. Pembatalan tugas yang sudah `completed` atau `failed` ditolak `409`.
- Perpindahan state dibaca dan ditulis dalam satu transaksi, sehingga dua penulis di koneksi berbeda tidak bisa menimpa state terminal.

`displayed` terminal dan hanya bisa dicapai dari `working`. Artinya pesan sudah ditampilkan kepada orang, bukan pekerjaan yang diminta sudah selesai. Pekerjaan itu tetap dilaporkan lewat tugas atau pesan lain.

Batasan yang perlu diketahui:

- Ack berarti penerima sudah menerima dan menangani pesan. Ack tidak berarti pekerjaan yang diminta berhasil.
- Lease terakhir yang kedaluwarsa membuat pesan berstatus `gagal`, dan tugasnya menjadi `failed` saat tugas dibaca atau saat salah satu operasi relay berikutnya dijalankan. Hasil ini disimpan, sehingga pembacaan berikutnya tidak menulis ulang. Tugas `canceled` tetap `canceled` walau lease terakhirnya kedaluwarsa.
- Tugas `canceled` tidak dikirim lagi: pesannya tidak bisa diklaim dan tidak muncul di inbox. Klaim yang sudah dipegang sebelum pembatalan boleh di-ack, dan state tetap `canceled`.
- Selama `input-required`, pesan berstatus `menunggu-input` dan tidak bisa diklaim atau di-ack. Lease dilepas saat meminta input.
- Ack lewat jalur lama (`acknowledge`) tidak menerima pesan yang sedang menunggu input.
- Penerima meminta input lewat `plaesy relay request-input` atau `:request-input`, dengan lease dari `plaesy relay claim`. Klaim tidak tersedia lewat HTTP, jadi pekerja yang memakai HTTP tetap perlu CLI untuk klaim.
- Retensi tidak otomatis. Tugas dan pesan selesai dihapus hanya saat `plaesy agent gc` dijalankan (lihat "Retensi dan `plaesy agent gc`"). Setelah dihapus, `GET /tasks/{from}/{id}` memberi `404`, dan stream SSE untuk tugas itu ditutup dengan `event: error`.
- `relay inbox` dan `relay wait` hanya membaca (peek). Keduanya tidak mengklaim pesan dan tidak memindahkan tugas, sehingga tugas yang hanya dibaca lewat keduanya tetap `submitted`. Jalur pengiriman resmi adalah `relay claim`. Ack tanpa token hanya untuk pesan yang belum pernah diklaim.
- Listener chat mengklaim pesan dengan `relay claim --display`, menampilkannya, lalu mengakuinya dengan `relay ack --displayed`. Klaim tampilan tidak memakai percobaan, jadi pesan yang ditampilkan tidak pernah gagal karena itu. Setelah ditampilkan, pesan tidak muncul lagi di `relay inbox` atau `/agent inbox`.
- Kompatibilitas: skema database tidak berubah, jadi database lama dibuka tanpa migrasi. State `displayed` hanya ditulis oleh binary baru. Baris tugas dengan state yang tidak dikenal dilaporkan sebagai error penyimpanan (`500` lewat HTTP), bukan sebagai tugas yang tidak ada. Binary lama tidak mengenali `displayed` dan melaporkan error yang sama untuk tugas tersebut. Retensi (`purge_completed`) menghapus pesan `displayed` yang sudah tua seperti pesan selesai lainnya; state tugas tetap `displayed`, dan ID yang sudah dihapus tidak bisa dibuka lagi.

## Penyimpanan dan pengiriman

- Pesan tetap disimpan di relay SQLite. Itu sumber kebenaran, sehingga pesan yang belum terkirim tidak hilang saat proses mati.
- Perubahan state ditulis ke tabel yang sama. Listener SSE membaca lewat perubahan berkas, bukan polling.

## Keamanan

- Default bind ke loopback. Bind non-loopback wajib token bearer, sama seperti `remote serve`.
- Pesan dari agent lain ditampilkan, tidak pernah dijalankan otomatis. Tindakan tetap butuh persetujuan orang.

## Di luar cakupan

- Tidak ada RabbitMQ, Kafka, atau WebSocket.
- Tidak ada adapter jaringan (Telegram, Slack). Itu keputusan terpisah dan belum disetujui.
- Tidak ada klaim kepatuhan A2A. Kalau nanti perlu bicara dengan agent vendor lain, pemetaan dilakukan sebagai pekerjaan terpisah.

## Pertanyaan terbuka

1. Siapa yang menjalankan server: satu proses per repo, atau per sesi chat?
2. Berapa lama pesan dan riwayat tugas disimpan? Default 30 hari sudah diimplementasikan, tetapi belum disetujui pemilik.
3. Apakah `remote serve` dipakai ulang atau dibuat perintah baru, misalnya `plaesy agent serve`?

## Langkah berikutnya setelah disetujui

1. Tipe tugas dan state: sudah ada (`plaesy-adapter-relay::task`), dengan tes unit.
2. Tabel tugas di relay SQLite: sudah ada (`relay_tasks`, dibuat dengan `CREATE TABLE IF NOT EXISTS`). Belum ada migrasi versi.
3. Endpoint `message:send`, `tasks/{from}/{id}`, dan SSE: sudah ada, dengan tes pada socket lokal.
4. `/agent send` dan `@nama`: membuka tugas di database relay yang sama lewat store, bukan lewat HTTP.

Yang masih terbuka: artefak.

## Retensi dan `plaesy agent gc`

`plaesy agent gc` menghapus tugas dan pesan yang sudah selesai dan lebih tua dari masa retensi. Masa retensinya 30 hari (`--older-than-days` mengubahnya, minimal 1). `--dry-run` hanya menghitung, dan selain itu melaporkan jumlah pesan belum selesai yang lebih tua dari 30 hari sebagai observasi. Laporan itu tidak mengubah data pesan atau tugas. Membuka database lama yang belum punya kolom baru dapat menjalankan migrasi skema yang sudah ada, jadi `--dry-run` tidak sepenuhnya read-only pada database seperti itu. Perintah ini dijalankan manual; `agent serve` tidak menghapus apa pun. Perintah ini tidak punya route HTTP. Penghapusan lewat jaringan, meski ber-token, tidak dibuat.

Aturannya, dengan `cutoff = sekarang - masa retensi`, berjalan dalam satu transaksi:

| Baris | Dihapus bila |
| --- | --- |
| Pesan | selesai (di-ack, atau `gagal` setelah percobaan terakhir) dan waktunya tidak lebih baru dari cutoff, serta tugasnya (bila ada) sudah selesai dan lebih tua dari cutoff |
| Tugas | `completed`, `displayed`, `failed`, atau `canceled`, `updated_at` tidak lebih baru dari cutoff, dan tidak ada pesan dengan ID yang sama |
| Tugas `submitted`, `working`, `input-required` | tidak pernah |
| Pesan yang masih menunggu atau diklaim | tidak pernah, meski tugasnya `canceled` |

Catatan:

- Tugas dengan `updated_at` yang tidak bisa dibaca dibiarkan dan dilaporkan.
- Lease terakhir yang kedaluwarsa dicatat sebagai `failed`, untuk pesan dan tugasnya, saat direkonsiliasi: ketika tugas dibaca (`task_state`, `task_view`) atau ketika operasi relay pada penerima atau pesan itu berjalan. `plaesy agent gc` tidak merekonsiliasi lebih dulu. Tugas yang masih tersimpan `working` karena belum pernah dibaca atau disentuh tidak dihapus; baru setelah direkonsiliasi ke `failed` dan melewati masa retensi ia ikut terhapus.
- ID yang sudah dihapus tidak lagi dideduplikasi. Pengiriman ulang dengan ID itu membuka tugas baru. Karena itu, masa retensi harus lebih panjang daripada jendela percobaan ulang pengirim mana pun.

## Keputusan default (didelegasikan, bisa dicabut pemilik)

- Bentuk `parts` hanya `text` dan `data`. Part `file` belum ada, karena cara membawa berkas (inline atau URI) dan batas ukurannya belum diputuskan.
- Pesan dengan `parts` wajib punya minimal satu part `text` non-kosong. Pesan yang hanya `data` ditolak.
- Artefak pada balasan tugas belum dibangun. Siapa yang boleh menghasilkan artefak, lewat route mana, dan disimpan di mana belum diputuskan, jadi `artifacts` pada Agent Card tetap `false`.

1. Server berjalan satu per repo, bukan per sesi chat.
2. Pesan dan riwayat tugas yang sudah selesai disimpan 30 hari, lalu dihapus saat `plaesy agent gc`. Pesan dan tugas yang belum selesai (`submitted`, `working`, `input-required`, menunggu, atau diklaim) tidak dihapus oleh retensi.
3. Perintah baru `plaesy agent serve` dibuat, bukan memakai `plaesy remote serve`, karena `remote` hanya read-only.

Keputusan sementara untuk pesan belum selesai yang tua (pemilik, bisa direvisi):

- Opsi C dipilih sementara: pesan belum selesai dibiarkan tersimpan. `plaesy agent gc --dry-run` melaporkan jumlahnya sebagai observasi, dengan ambang 30 hari. Ambang ini bukan TTL: tidak ada pesan yang ditandai gagal atau dihapus karenanya.
- Opsi A belum dipilih: menandai gagal atau menghapus pesan menunggu yang lebih tua dari N hari. Opsi ini dibahas hanya setelah laporan observasi memberi data jumlah dan umur, dan setelah ada rencana notifikasi pengirim serta percobaan ulang.
- Opsi B (tanpa laporan) adalah perilaku sebelumnya dan sudah tidak berlaku.

Keputusan default untuk permintaan input (bisa dicabut pemilik):

1. Lease tidak diperpanjang selama menunggu jawaban. Penerima melepas lease saat meminta input, dan pesan tidak diklaim ulang sampai dijawab. Menunggu manusia tidak menghabiskan percobaan.
2. Percobaan yang meminta input dikembalikan, sehingga pertanyaan tidak mendorong pesan ke `gagal`.
3. Membatalkan tugas `input-required` menghapus pertanyaan. Pesan tidak bisa diklaim lagi, sama seperti tugas `canceled` lainnya: pesan dari tugas `canceled` tidak dikirim.
4. Jawaban disimpan di pesan dan dikirim bersama klaim berikutnya, bukan sebagai pesan relay baru.
