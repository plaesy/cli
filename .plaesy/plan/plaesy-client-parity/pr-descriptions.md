# Deskripsi PR final per PR draft

Setiap PR memakai bentuk: Apa, Mengapa, Validasi, Risiko. Validasi per PR berisi hasil cek murah yang dijalankan sesi ini (rustfmt dan lint Markdown) dan hasil cli-113 yang sudah diterima. Cek gabungan untuk tumpukan sampai `c2f2f4c` hijau di cli-113 (`clippy --lib --features web` dan `clippy --all-targets`, keduanya dengan `-D warnings`).

Tumpukan dan base:
`main` ← #7 (s1) ← #8 (s8) ← #9 (s5) ← #10 (s0-docs) ← #11 (s2c) ← #12 (s4a) ← #13 (s2c-kontrak) ← #14 (s7) ← #15 (s2b) ← #16 (s3) ← #18 (s5b) ← #17 (s4b)

---

## #7 ao/client-s1 → main

**Apa.** Editor flow web tersambung ke data nyata: fitur `web` bisa dikompilasi, fitur Cargo dipisah (`ui`, `web`), `ModuleView.operation` dari dokumen, `patch_document` yang menjaga field lain, `MemoryStore` sebagai `ApiClient`, palette, inspector (ganti nama, hapus, Connect), tanda modul bermasalah, undo, redo, Validate, Save draft.
**Mengapa.** ADR 0011 menetapkan klien web Dioxus. Editor sebelumnya hanya mockup berbasis fixture.
**Validasi.** rustfmt lulus per berkas. Markdown lulus saat commit. cli-113 (per SHA): clippy `--all-targets` dan test 124/0 pada `9421cb2`; `check --features web` lulus pada `9421cb2`. Sebelumnya `check --features web` gagal di `3ffa70e` (E0503), diperbaiki di #10.
**Risiko.** Penyimpanan hanya di memori sesi. Tidak ada tes visual yang dijalankan di PR ini.

## #8 ao/client-s8 → #7

**Apa.** Daftar perubahan yang belum disimpan di inspector (`features/flow/changes.rs`, diff JSON dari dokumen yang dimuat).
**Mengapa.** Pengguna perlu melihat apa yang akan tersimpan sebelum Save.
**Validasi.** rustfmt lulus. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Hanya perubahan lokal; belum ada riwayat versi dari server.

## #9 ao/client-s5 → #8

**Apa.** Dokumen `data-ir/1` dibaca menjadi tabel dan relasi; halaman data baca-saja.
**Mengapa.** Halaman data masih kosong; ADR 0011 mencakup fitur data.
**Validasi.** rustfmt lulus. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Baca saja; penyuntingan di #16 dan #18.

## #10 ao/client-s0-docs → #9

**Apa.** Perbaikan E0503 di undo dan redo; catatan keputusan klien (renderer Dioxus untuk desktop dan mobile, backend di server, token per perangkat); rencana paritas klien.
**Mengapa.** cli-113 melaporkan `check --features web` gagal di `3ffa70e`. Keputusan pemilik 2026-11-27 harus tercatat.
**Validasi.** rustfmt lulus. Markdown lulus. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Perubahan kode kecil; hanya undo dan redo yang berubah.

## #11 ao/client-s2c → #10

**Apa.** Kontrak HTTP ke backend per project: konfigurasi (base URL, project, token), path tenant, If-Match dari ETag, dan pemetaan status ke galat bertipe. Murni, tanpa jaringan.
**Mengapa.** Backend cli-137 memakai rute `/v1/projects/{project}/documents`; klien perlu bentuk yang sama sebelum transport.
**Validasi.** rustfmt lulus. Tes di `contract_test.rs`. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Nama rute masih provisional sampai kontrak final (#13).

## #12 ao/client-s4a → #11

**Apa.** Jejak navigasi (breadcrumb) di topbar web dan `shell::breadcrumb`.
**Mengapa.** Pengguna perlu tahu di halaman mana mereka berada.
**Validasi.** rustfmt lulus. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Sidebar belum dibuat; navigasi memakai tab di topbar.

## #13 ao/client-s2c-kontrak → #12

**Apa.** Kontrak final cli-137: pairing (`POST /v1/pairing/exchange`), rotasi (`POST /v1/devices/self/rotate`), 401 `token_expired` dipisah dari 401 biasa, dan 412 `revision_conflict` yang membawa ETag dan dokumen terbaru.
**Mengapa.** Jawaban cli-137 (commit `d203ec9`, didelegasikan) sudah dipakai klien.
**Validasi.** rustfmt lulus. Tes di `contract_test.rs`. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Didelegasikan dan bisa dicabut pemilik. Jika kontrak berubah, cabang ini perlu diperbarui.

## #14 ao/client-s7 → #13

**Apa.** Panel Pengaturan (tema, kepadatan, locale) lewat `state::preferences`; toast notifikasi di editor lewat `state::notifications`.
**Mengapa.** Preferensi dan notifikasi sudah ada sebagai state murni tetapi belum tampil.
**Validasi.** rustfmt lulus. Dicakup oleh cek cli-113 pada tumpukan.
**Risiko.** Layar pairing belum ada di cabang ini (dibuat di #15). Toast belum ada di halaman data. `created_at` diisi 0 karena klien belum punya jam.

## #15 ao/client-s2b → #14

**Apa.** Transport HTTP browser (`adapter/http/web.rs`, fitur `web`): pairing, muat dan simpan dokumen dengan If-Match, dan panel Server di editor web. Dependensi `web-sys`, `wasm-bindgen`, dan `wasm-bindgen-futures` (optional di fitur `web`). Cargo.lock dibuat oleh cli-113 di `f3eb276`.
**Mengapa.** Klien perlu terhubung ke backend di server (keputusan 2026-11-27). `web-sys` dipilih langsung, bukan `gloo-net`, karena `gloo-net` hanya membungkus crate yang sama.
**Validasi.** rustfmt lulus. cli-113: `cargo check --features web --locked` lulus di `f3eb276`. Lock diperiksa hanya menambah tiga tepi `plaesy-interface-client`.
**Risiko.** Token pairing hanya di memori halaman. Belum ada tes end-to-end dengan server.

## #16 ao/client-s3 → #15

**Apa.** Validasi dokumen lewat `POST /v1/validate` (S3). Tombol Validate memakai server bila terpasang; bila server tidak terjangkau, memakai validasi lokal dengan peringatan. Commit ini juga memperbaiki E0382 yang dilaporkan cli-113 di `817f426`: tombol Validate dan Save sama-sama memindahkan `remote` ke closure, sekarang Validate memakai salinan sendiri.
**Mengapa.** Validasi di server memakai aturan IR yang sama dengan backend. Rute `/v1/validate` tanpa project sudah dikonfirmasi cli-137.
**Validasi.** rustfmt lulus. cli-113: `cargo check --features web --locked` lulus di `e378221` (E0382 hilang); `clippy --lib --features web` dan `clippy --all-targets` lulus; test 157/0.
**Risiko.** Setelah autentikasi aktif, rute ini butuh Bearer token. Klien hanya memanggil server bila token terpasang.
**Catatan.** Cabang ini pernah di-force-push dengan lease (`cd2bfb5` ke `e378221`) karena cherry-pick yang tidak sengaja memasukkan commit S5b dan S4b. Izin diberikan orkestrator; hanya cabang ini.

## #18 ao/client-s5b → #16

**Apa.** Halaman data bisa menambah tabel dan kolom lewat `features/data/reducer`, lalu menyimpan dokumen dengan If-Match bila server terpasang. `patch_tables` mempertahankan objek kolom asli (tipe `enum` dan `decimal` tidak rusak).
**Mengapa.** Edit data melengkapi halaman baca-saja dari #9.
**Validasi.** rustfmt lulus. cli-113: cek gabungan pada `cd2bfb5` (mencakup cabang ini) lulus fmt, clippy, test 160/0, dan check web.
**Risiko.** Relasi belum bisa diedit. Kolom baru selalu bertipe `text`. Belum ada tes end-to-end.

## #17 ao/client-s4b → #18

**Apa.** Sinkron alamat browser dengan halaman: `shell::path_for` membalik `route` dan diuji bulat-balik; navigasi menulis alamat lewat `pushState`; halaman awal dibaca dari alamat. Termasuk dokumen (CHANGELOG, plan).
**Mengapa.** Alamat browser perlu mengikuti halaman yang sedang dibuka.
**Validasi.** rustfmt lulus. cli-113: clippy lib web dan clippy `--all-targets` lulus di `c2f2f4c`; cek gabungan lulus.
**Risiko.** Tombol Back browser belum ditangani. Cabang ini dibangun ulang sekali untuk memindahkan perbaikan `mut` yang tidak perlu ke commit S4b (`2bc6aef` menjadi `314c025`); cabang ini di-force dengan lease dari `31f7978` ke `c2f2f4c`, izin diberikan orkestrator.
