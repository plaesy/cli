# Rencana uji integrasi klien dan backend

Status: rencana. Belum ada tes yang ditulis. Sebagian skenario butuh autentikasi backend (slice 4 cli-137), yang belum ada.

## Prasyarat

- Server backend cli-137 berjalan di `127.0.0.1:8790` (slice 1 ada di `758266b`; autentikasi belum aktif). Sebelum slice 4, skenario yang butuh token dan pairing tidak bisa dijalankan.
- Kode pairing dibuat dari CLI server (`PAIR-...`, sekali pakai, berlaku 5 menit). Nama perintahnya belum final.
- Project yang diberikan ke perangkat sudah ada (`prj_...`).
- Variabel lingkungan: `PLAESY_SERVER_URL` untuk base URL dan `PLAESY_TEST_PROJECT`, `PLAESY_TEST_CODE` untuk skenario pairing. Tanpa variabel ini, tes dilewati dengan pesan yang jelas, sesuai konvensi tes yang butuh layanan luar.

## Skenario

Setiap skenario disebut dengan kode yang akan dipakai di tes.

| Kode | Skenario | Langkah | Hasil yang diharapkan |
|---|---|---|---|
| H1 | Kesehatan | GET `/v1/health`, GET `/v1/ready` | 200 keduanya |
| P1 | Pairing berhasil | POST `/v1/pairing/exchange` dengan kode valid | 200, body `{token, expires_at}` |
| P2 | Kode salah | POST dengan kode tidak dikenal | 401 |
| P3 | Kode dipakai ulang | POST dua kali dengan kode yang sama | Kedua kali 401 untuk kali kedua |
| P4 | Kode kedaluwarsa | POST setelah 5 menit | 401 |
| A1 | Tanpa token | GET dokumen tanpa Authorization | 401 |
| A2 | Token salah | GET dengan Bearer tidak dikenal | 401 |
| A3 | Token kedaluwarsa | GET dengan token setelah masa berlaku | 401 `token_expired`, klien menampilkan pesan rotasi |
| A4 | Rotasi | POST `/v1/devices/self/rotate`, lalu GET dengan token lama dan baru | Token baru 200; token lama 200 selama 5 menit, lalu 401 |
| D1 | Muat dokumen | GET dokumen | 200, header ETag `"rev-N"`, body JSON |
| D2 | Simpan dengan If-Match benar | PUT dengan ETag terbaru | 200, ETag baru `rev-N+1` |
| D3 | Simpan dengan ETag basi | PUT dengan ETag lama setelah D2 | 412, body `{error: "revision_conflict", current: {etag, document}}` |
| D4 | Simpan tanpa If-Match | PUT ke dokumen yang sudah ada tanpa If-Match | 428 |
| D5 | Body terlalu besar | PUT dengan body lebih dari 1 MiB | 413 |
| D6 | IR tidak valid | PUT dokumen yang gagal validasi | 422 |
| V1 | Validasi valid | POST `/v1/validate` dengan dokumen valid | 200, `valid: true` |
| V2 | Validasi tidak valid | POST dengan dokumen rusak | 200, `valid: false`, `errors` berisi pesan |
| V3 | Validasi tanpa token | POST `/v1/validate` tanpa Authorization, setelah autentikasi aktif | 401 |
| R1 | Rate limit | Permintaan beruntun melampaui batas | 429 dengan Retry-After |
| S1 | Project lain | GET `/v1/projects/{project_lain}/documents/...` | 404 (bukan 403, agar keberadaan project tidak bocor) |
| C1 | CORS, origin diizinkan | Permintaan dengan Origin di allowlist | Header `Access-Control-Allow-Origin` sesuai origin |
| C2 | CORS, origin tidak diizinkan | Permintaan dengan Origin lain | Tanpa header CORS |
| C3 | CORS default | Server tanpa konfigurasi allowlist | Tanpa header CORS untuk origin mana pun |

## Pemetaan ke tes

- Tes klien yang sudah ada (tanpa server): `adapter/http/contract_test.rs` untuk pemetaan status, `classify`, pairing, dan konflik.
- Tes integrasi baru: `crates/plaesy/interface/client/tests/server_contract_test.rs`, dijalankan hanya bila `PLAESY_SERVER_URL` diset. Skenario H1, P1 sampai P4, A1 sampai A4, D1 sampai D6, V1 sampai V3, dan S1 dicakup di sini.
- Uji R1, C1 sampai C3 lebih cocok di crate backend karena bergantung pada konfigurasi server. Klien hanya memeriksa bahwa galat 429 dipetakan dengan benar (sudah ada di `contract_test.rs`).
- Uji UI (tes visual Playwright, `tests/web_visual_test.rs`) butuh `PLAESY_WEB_URL` dan Microsoft Edge. Dijalankan cli-113, bukan sesi ini.

## Siapa menjalankan apa

- Sesi ini tidak menjalankan Cargo. Semua tes integrasi dijalankan cli-113 dengan server yang sudah hidup.
- cli-137 menentukan apakah skenario C1 sampai C3 dan R1 dicakup di crate backend.

## Urutan

1. Sebelum slice 4 backend: H1, D1 sampai D6 bisa dijalankan tanpa token bila autentikasi dimatikan untuk tes. Ini hanya untuk verifikasi bentuk kontrak, bukan keamanan.
2. Setelah slice 4: P1 sampai P4, A1 sampai A4, V3.
3. Setelah slice 6 atau sesuai jadwal cli-137: C1 sampai C3, R1.

## Risiko

- Skenario P4 dan A4 butuh menunggu 5 menit. Tes perlu diberi timeout yang sesuai, atau dibuat dengan jam yang bisa diatur di server.
- Tes D2 sampai D3 bergantung pada urutan. Setiap tes harus membuat dokumen sendiri dengan id unik, bukan memakai contoh bersama.
