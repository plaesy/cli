# ADR 0013: Batas modul identitas (kode yang dipakai ulang vs IdP yang dikonfigurasi)

- Status: **diterima sebagian** (keputusan pemilik 2026-12-02 untuk IdP Keycloak, `/v1/messages`, BFF opsi B, D2, dan repo modul auth; sisa butir terbuka di Open items)
- Tanggal: 2026-12-02
- Pengambil keputusan: owner (keputusan sebagian, 2026-12-02)
- Berlaku untuk: `crates/plaesy/domain/identity`, `crates/plaesy/interface/http` (auth dan tenancy), `crates/plaesy/adapter/tenancy-postgres`, dan modul reusable yang belum dibuat
- Menggantikan: -
- Digantikan oleh: -
- Terkait: ADR 0003 (aturan dependensi crate), ADR 0011 (struktur klien), ADR 0012 (model tenant dan otorisasi); `.plaesy/decisions.md` (bagian "Autentikasi dan TLS server", 2026-12-01, dan "Backend server: jalur jaringan", D2, 2026-11-27); `.plaesy/plan/plaesy-backend-server/threat-model.md` (asumsi soal cookie)

## Ringkasan

- Plaesy memisahkan dua hal: kode yang dipakai ulang lintas proyek (verifikasi token OIDC, BFF, middleware autentikasi dan izin, serta modul tenancy di database Plaesy), dan IdP (Keycloak, Zitadel, Google, Entra) yang cukup dipasang dan dikonfigurasi.
- Alasannya: satu implementasi untuk semua proyek (DRY), tanpa membangun IdP atau kriptografi OAuth sendiri, dan supaya ganti IdP cukup lewat konfigurasi.
- Status: diterima sebagian. Pemilik sudah memutuskan IdP (Keycloak), BFF (opsi B), token perangkat untuk klien non-browser bersama OIDC untuk login admin (D2 diterima), `/v1/messages` hanya localhost atau WireGuard, dan repo modul auth. Butir yang belum diputuskan ada di Open items.

## Konteks

Plaesy ingin modul yang bisa dipakai ulang lintas proyek: menggabungkan modul, mengatur alur, generate kode, dan deploy. Prinsip DRY berlaku, sehingga autentikasi tidak ditulis ulang di tiap proyek.

Kendala yang sudah tercatat:

- Server memverifikasi access token JWT dari identity provider (RS256 atau ES256; `iss`, `aud`, `exp`, `sub`; JWKS dengan pembaruan otomatis). Ini keputusan pemilik tanggal 2026-12-01 di `.plaesy/decisions.md`. IdP belum dipilih; Keycloak direkomendasikan, dan issuer URL, client ID, serta audience masih ditunggu dari pemilik.
- Model tenant tiga tingkat dan default-deny ada di ADR 0012. Setiap entitas punya tepat satu `owner_id` yang berupa prinsipal manusia.
- Aturan dependensi (ADR 0003): `plaesy-domain-*` tidak boleh menyentuh I/O. Mengambil JWKS, discovery, dan alur login adalah I/O.
- Plan `plaesy-backend-server` menyatakan klien tidak menyimpan token di cookie, dan bearer dikirim di header. Keputusan D2 (2026-11-27, didelegasikan dan bisa dicabut) memakai token per perangkat yang disimpan sebagai hash SHA-256 dan menunda OIDC. Keputusan 2026-12-01 memuat OIDC. Per 2026-12-02 keduanya berlaku bersama: token per perangkat untuk klien non-browser, OIDC untuk login admin (Open items nomor 4).
- Jalur `POST /v1/messages` di relay memakai envelope HMAC dan hanya bind ke loopback. Per 2026-12-02 jalur ini ditutup dari publik dan hanya bisa diakses dari localhost atau WireGuard (Open items nomor 2).

## Dorongan keputusan

- Keamanan: default-deny, fail closed, dan tidak ada kriptografi buatan sendiri.
- Portabilitas: mengganti atau mengekspor IdP tidak boleh memerlukan perubahan kode di domain.
- Pemakaian ulang: satu implementasi untuk semua proyek, dengan versi yang jelas.
- Batas dependensi: `domain/*` tetap bebas I/O (ADR 0003).
- Kepemilikan data: tabel tenancy, keanggotaan, dan audit tetap di database Plaesy.

## Opsi yang dipertimbangkan

| Opsi | Keuntungan | Kerugian | Keputusan |
|---|---|---|---|
| A. Bangun IdP sendiri di Plaesy | Kontrol penuh; tanpa dependensi luar | Beban keamanan besar (kata sandi, MFA, reset, rotasi kunci); di luar fokus produk | Ditolak |
| B. Modul reusable generik per issuer, IdP dikonfigurasi | Satu implementasi; ganti IdP lewat konfigurasi; tidak ada kriptografi buatan sendiri | Bergantung pada versi modul; konfigurasi harus benar; ekspor pengguna perlu rancangan | Diusulkan |
| C. SDK satu vendor langsung di kode | Integrasi cepat untuk satu IdP | Terkunci ke vendor; cabang kode per IdP | Ditolak |
| D. Menerima bearer yang ditempel pengguna sebagai jalur login | Sederhana untuk CLI | Token bisa bocor lewat riwayat terminal dan clipboard; tidak ada masa berlaku yang dikelola IdP | Ditolak |
| E. Menulis ulang alur OAuth 2.0 dan PKCE sendiri | Tanpa dependensi | Rawan salah di kriptografi dan validasi; melanggar batas "tanpa kriptografi sendiri" | Ditolak |

## Keputusan

Butir yang sudah disetujui pemilik pada 2026-12-02 ditandai *(disetujui)*. Butir tanpa tanda masih usulan.

1. **Dua kelas komponen.**
   - **Kode yang dipakai ulang** (butir a sampai d di repo terpisah https://github.com/plaesy/auth, **publik** (dibiarkan publik oleh pemilik 2026-12-02); butir e tetap di repo Plaesy):
     a. Verifikasi access token JWT per issuer: baca metadata discovery, cache JWKS, validasi `iss`, `aud`, `exp`, dan `sub`, serta allowlist algoritma (RS256, ES256). `alg: none` ditolak.
     b. Klien OIDC relying party untuk BFF: authorization code flow dengan PKCE, memakai library yang sudah ada. Alur OAuth tidak ditulis ulang.
     c. BFF *(disetujui, opsi B)*: sesi disimpan di server. Browser hanya menerima cookie `HttpOnly`, `Secure`, `SameSite=Strict` yang berisi id sesi opaque, bukan token. Permintaan yang mengubah data (POST, PUT, PATCH, DELETE) wajib membawa token CSRF dan lolos pemeriksaan header `Origin`. API dipanggil lewat proxy BFF dengan token dari sesi. Ini mengamandemen asumsi di threat model baris 69; lihat Open items nomor 3.
     d. Middleware autentikasi dan izin untuk API: mengubah token menjadi `Principal`, lalu memeriksa aksi per proyek lewat `authz`, dengan default-deny (ADR 0012).
     e. Modul tenancy dan keanggotaan di database Plaesy: organisasi, workspace, proyek, peran, dan pemetaan identitas eksternal (ADR 0012).
   - **Komponen IdP** (dipasang, tidak ditulis di Plaesy): Keycloak *(disetujui sebagai IdP server)*. Kandidat lain yang tidak dipilih: Zitadel, Google, atau Entra. Plaesy hanya menyimpan konfigurasi: `issuer`, `client_id`, `client_secret` (hanya untuk klien konfidensial BFF), dan `audience`. Tidak ada cabang kode per vendor. Jika sebuah IdP butuh perlakuan khusus, misalnya nama claim untuk peran, perlakuan itu dinyatakan sebagai pemetaan claim dalam konfigurasi. Jika pemetaan tidak cukup, itu tanda batas ini perlu diubah lewat ADR baru.

2. **Plaesy bukan IdP** *(disetujui)*. Plaesy tidak menyimpan kata sandi untuk login manusia. MFA, reset kata sandi, dan SCIM tidak dikerjakan di Plaesy. Dua jalur autentikasi berlaku, mengikuti D2 yang diterima:
   - **Login admin:** OIDC. Token dari IdP diverifikasi lewat modul auth (butir 1a).
   - **Klien non-browser (CLI, perangkat):** token per perangkat yang diterbitkan Plaesy, disimpan di DB sebagai hash SHA-256, dan dikirim sebagai `Authorization: Bearer`. Token ini tidak melalui OIDC. Masa berlaku 90 hari dan rotasi mengikuti kontrak di `.plaesy/plan/plaesy-backend-server/plan.md`. Pairing dan rotasi belum diimplementasikan (Open items nomor 4).

3. **Identitas internal adalah pasangan `(issuer, subject)`.** Email tidak dipakai sebagai kunci identitas dan tidak boleh menjadi kunci tabel tenancy. Pemetaan `(issuer, subject)` ke prinsipal internal disimpan di satu tabel, sehingga mengganti issuer hanya mengubah pemetaan itu.

4. **Batas dependensi.** Discovery, pengambilan JWKS, dan alur login berada di `adapter/` atau `interface/`. `domain/identity` hanya berisi aturan prinsipal, peran, dan izin, tanpa I/O.

5. **Port OIDC yang stabil.** Plaesy memakai satu port dengan dua kelompok operasi:
   - `verify_access_token(token) -> Result<Principal, AuthError>`, dipakai middleware API.
   - Operasi login, callback, dan logout untuk BFF, di belakang port penyimpanan sesi.

   `Principal` memuat `issuer`, `subject`, dan klaim yang sudah dipetakan. `AuthError` bertipe dengan `thiserror`, sesuai konvensi repo. Bentuk pasti port ditentukan saat implementasi, bukan di ADR ini.

6. **Konfigurasi per instance (usulan).** Satu instance Plaesy memakai satu issuer. Konfigurasi memuat issuer, audience, client ID, referensi ke secret (nilainya tidak pernah ditulis di repo), dan pemetaan claim. Konfigurasi per proyek tidak menambah issuer; proyek hanya mengatur grant di dalam tenant (ADR 0012). Dukungan banyak issuer ditunda sampai ada kebutuhan nyata.

## Yang tidak dibangun

- IdP sendiri: akun, kata sandi, MFA, reset, dan manajemen sesi di sisi IdP.
- Kriptografi OAuth sendiri: penandatanganan token untuk pengguna manusia, alur OAuth atau PKCE tulisan sendiri, dan validasi JWT buatan sendiri di luar library yang sudah teruji.
- Menerima bearer yang ditempel pengguna sebagai jalur autentikasi, baik di CLI maupun di web.
- SCIM dan SSO lintas organisasi. Keduanya tetap di luar ADR ini (lihat ADR 0012, bagian "Yang belum diputuskan").

## Konsekuensi

- Positif:
  - Mengganti atau menambah IdP cukup dengan konfigurasi dan tes issuer.
  - Satu implementasi verifikasi dan izin dipakai semua proyek.
  - Tidak ada kriptografi buatan sendiri yang harus diaudit.
  - Klien browser tidak memegang token OAuth; token ada di server, bukan di JavaScript.
- Negatif:
  - Login manusia tetap bergantung pada IdP. Jika IdP mati, login ikut mati.
  - Saat issuer berganti, setiap pengguna harus dipetakan ulang. Tidak semua IdP mengekspor hash kata sandi, sehingga pengguna mungkin harus login ulang atau reset kata sandi.
  - Risiko versi modul reusable: proyek yang memakai versi lama tertinggal patch keamanan, dan perubahan perilaku verifikasi bisa berdampak luas. Mitigasi usulan: versi semver, CHANGELOG, dan `Cargo.lock` yang dikunci per proyek.
  - Konfigurasi yang salah (issuer atau audience) menjadi sumber galat utama. Mitigasi: cek konfigurasi saat startup dan tes dengan fixture.
  - BFF menambah penyimpanan sesi di server dan dua jalur autentikasi (OIDC dan token perangkat) yang harus diuji terpisah.
  - Repo `plaesy/auth` bersifat publik (dibiarkan publik oleh pemilik 2026-12-02). Kode dan konfigurasi di repo itu bisa dibaca siapa saja, sehingga tidak boleh ada konfigurasi sensitif atau secret di dalamnya (Open items nomor 9).
- Netral:
  - Pilihan IdP tidak mengubah kode.
  - Pemisahan ini menambah satu lapisan port.

## Jalur keluar

- **Ekspor pengguna.** Pemetaan `(issuer, subject)` dan tabel tenancy bisa diekspor sebagai berkas terstruktur berisi `(issuer, subject, organisasi, workspace, peran)`. Email hanya ikut sebagai data tambahan, bukan kunci.
- **Pindah issuer.** Tabel pemetaan diisi dari ekspor IdP lama dalam bentuk `(issuer lama, subject lama) -> (issuer baru, subject baru)`. Pencocokan lewat email hanya boleh dipakai sebagai langkah migrasi yang diverifikasi, tidak sebagai kunci saat runtime.
- **Kata sandi.** Anggap hash kata sandi tidak tersedia sampai diverifikasi per IdP. Rencana cadangannya: login ulang atau reset kata sandi per pengguna.

## Kriteria penerimaan

1. Token dengan `alg: none`, `iss` salah, `aud` salah, `exp` sudah lewat, atau `sub` kosong ditolak dengan 401. Tes untuk setiap kasus ada.
2. Pindah dari satu issuer uji ke issuer uji lain hanya mengubah konfigurasi dan pemetaan, tanpa perubahan di `domain/` dan `adapter/`.
3. Tidak ada nama vendor IdP (Keycloak, Zitadel, Google, Entra) di `crates/plaesy/domain/`. Tes arsitektur di `plaesy/tests/architecture_test.rs` tetap lulus.
4. Tidak ada tabel tenancy yang memakai email sebagai kunci identitas.
5. Ekspor pengguna menghasilkan `(issuer, subject, organisasi, workspace, peran)` untuk semua pengguna. Diuji dengan fixture.
6. Modul reusable punya versi dan CHANGELOG sebelum dipakai proyek kedua.
7. Cookie sesi BFF memiliki `HttpOnly`, `Secure`, dan `SameSite=Strict`. Permintaan mutasi tanpa token CSRF, atau dengan `Origin` yang tidak diizinkan, ditolak. Tes ada.
8. Token perangkat hanya disimpan sebagai hash SHA-256. Tes memastikan nilai mentah tidak ada di DB.
9. Repo `plaesy/auth` tidak berisi secret atau konfigurasi sensitif. Pemindaian secret pada repo itu lulus. Belum diperiksa; pemindai belum dipilih.

## Konfirmasi

Belum diperiksa, karena belum ada kode OIDC di repo. Pemeriksaan yang bisa dijalankan saat implementasi:

- `grep -rniE "keycloak|zitadel|entra|google" crates/plaesy/domain` harus kosong.
- `cargo test -p plaesy-domain-identity --locked` dan tes arsitektur di `plaesy` harus lulus.
- Tes token untuk setiap kasus pada Kriteria penerimaan nomor 1 harus lulus.

Yang sudah diperiksa pada 2026-12-02: keputusan OIDC (2026-12-01) dan D2 (2026-11-27) dibaca langsung dari `.plaesy/decisions.md`. Path implementasi yang dirujuk ADR 0012 ada di `origin/main`: `crates/plaesy/domain/identity/src/tenancy/`, `crates/plaesy/adapter/tenancy-postgres/`, dan `crates/plaesy/interface/http/src/auth.rs`. Repo tujuan modul auth diperiksa dengan `gh repo view plaesy/auth --json visibility`: hasilnya PUBLIC (dibuat 2026-12-01). Isi root repo saat diperiksa: `README.md` saja (`gh api repos/plaesy/auth/contents`). Pemilik membiarkan repo publik.

## Open items

| # | Pertanyaan | Pemilik | Status |
|---|---|---|---|
| 1 | IdP server kita. **Keputusan pemilik: Keycloak, dulu.** Issuer URL, client ID, dan audience masih dibutuhkan dari pemilik untuk konfigurasi. | owner | diputuskan (Keycloak); data konfigurasi terbuka |
| 2 | Posisi `POST /v1/messages`. **Keputusan pemilik: ditutup dari publik; hanya bisa diakses dari localhost atau WireGuard.** Konsekuensi: `bind()` di `crates/plaesy/adapter/relay/src/relay/transport.rs` saat ini menerima alamat non-loopback bila `tls_terminated_upstream` bernilai true dan belum membatasi ke antarmuka WireGuard. Pembatasan itu belum diimplementasikan. | owner | diputuskan (localhost atau WireGuard) |
| 3 | **Keputusan pemilik 2026-12-02: opsi B.** Cookie `HttpOnly`, `Secure`, `SameSite=Strict` berisi id sesi opaque, plus CSRF untuk mutasi. Tindak lanjut: amandemen baris 69 `threat-model.md`, dan kesepakatan kontrak `Authorization` dengan cli-125 (`plan.md` baris 74). Latar belakang: BFF dengan sesi cookie bertentangan dengan `.plaesy/plan/plaesy-backend-server/threat-model.md` baris 69 ("Klien tidak menyimpan token di cookie. Bearer di header memakai JS memory, sehingga CSRF tidak berlaku. Bila cli-125 memilih cookie, berlaku SameSite dan token CSRF (perlu keputusan baru).") dan baris 27 (token hanya di header `Authorization`). Usulan: (A) default, tetap bearer di header dan BFF tidak dibangun untuk klien web; atau (B) BFF dengan cookie `HttpOnly`, `Secure`, `SameSite=Strict`, berisi id sesi opaque (bukan token), plus token CSRF dan pemeriksaan `Origin`. Pilihan B butuh keputusan pemilik yang mengubah baris 69, dan kontrak `Authorization: Bearer` ke cli-125 (`plan.md` baris 74) harus disepakati. Rekomendasi: B untuk klien web, dengan keputusan tertulis. | owner, lalu cli-125 (klien web) | diputuskan (B); tindak lanjut terbuka |
| 4 | **Keputusan pemilik 2026-12-02: D2 diterima.** Token per perangkat untuk klien non-browser, OIDC untuk login admin, penundaan OIDC dicabut. Tindak lanjut: perbarui `decisions.md` baris 264 dan implementasikan pairing (belum ada kode). Latar belakang: D2 di `.plaesy/decisions.md` baris 264 ("token per perangkat. Hash SHA-256 di DB. OIDC ditunda.") berkonflik dengan keputusan 2026-12-01 (baris 279). Usulan status: D2 **diterima sebagian**. Bagian "OIDC ditunda" digantikan keputusan 2026-12-01. Bagian token per perangkat tetap berlaku untuk pairing perangkat/CLI sampai pemilik memutuskan, dan belum ada kodenya (tidak ada rute `pairing/exchange` atau `devices/self/rotate` di `crates/`). Catatan: D2 ditandai "disetujui, keputusan user" di bagian yang didelegasikan (2026-11-27, bisa dicabut); ADR ini sebelumnya menulis "didelegasikan" tanpa penjelasan itu. Pemilik perlu mengonfirmasi dan memperbarui `decisions.md`. | owner | diputuskan (D2 diterima); tindak lanjut terbuka |
| 5 | Kapan abstraksi dibuat. Usulan: mulai dari dua proyek nyata, bukan spekulasi. Saat ini hanya ada satu konsumen (Plaesy sendiri). Modul tetap di `crates/plaesy/` sampai proyek kedua memakainya. Proyek kedua belum disebut. | owner | terbuka |
| 6 | Lokasi modul reusable. Untuk modul auth, lihat nomor 9. Lokasi modul non-auth belum diputuskan: crate di dalam `crates/plaesy/` atau repo terpisah. | owner | terbuka (modul non-auth) |
| 7 | Library OIDC/JWT Rust dan library relying party untuk BFF belum dipilih, dan versinya belum diperiksa. | engineering | terbuka |
| 8 | Rujukan `docs/platform/` tidak ada di `origin/main`. Isinya ada di riwayat: 644 berkas di `2b7be9d6^`. Commit `2b7be9d6` ("wip progress", 2026-12-01 17:16 +0700, ancestor `origin/main`) menghapus folder itu dari tree. 24 berkas dipindah (rename) ke `.plaesy/audits/`, sisanya dihapus. `decisions.md`, `quality.md`, dan `remaining-gaps.md` ada di `2b7be9d6^`. `server-tenancy-auth.md` tidak pernah ada di commit mana pun; rujukan ke sana tidak bisa dipenuhi. Usulan: pulihkan `docs/platform/` dari `2b7be9d6^` (atau pindahkan ke lokasi baru), dan tulis ulang rujukan di ADR 0012 dan `decisions.md`. | owner | terbuka: penyelidikan selesai, menunggu persetujuan pemulihan |
| 9 | **Keputusan pemilik 2026-12-02: repo modul auth (Keycloak, Zitadel, dan lainnya) di https://github.com/plaesy/auth.** Repo ini **publik** (dibiarkan publik oleh pemilik 2026-12-02). Saat diperiksa 2026-12-02 isinya hanya `README.md` awal. Aturan: tidak boleh ada konfigurasi sensitif atau secret di repo ini. | owner | diputuskan (repo publik) |
