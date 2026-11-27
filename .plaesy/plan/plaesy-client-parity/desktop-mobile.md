# Rancangan S10 (desktop) dan S11 (mobile)

Status: rancangan, belum ada kode. Dasar: keputusan pemilik 2026-11-27 (renderer Dioxus untuk desktop dan mobile; backend di server; token per perangkat) dan ADR 0011 (struktur klien). S10 dan S11 dikerjakan setelah S1 sampai S5 hijau dan kontrak backend final.

## Yang dibagi dengan web

Dibagi tanpa perubahan: `shell/` (route, guard, breadcrumb, `path_for`), `state/`, `features/` (flow, data, store, dan semua modul murni), `shared/`, `ui/`, dan `adapter/http/contract.rs` (konfigurasi, path tenant, If-Match, galat, pairing, validasi).

Tidak dibagi: transport (web memakai `fetch` lewat web-sys; desktop dan mobile memakai HTTP native), penyimpanan token (web: memori halaman saja), URL (web: History API; desktop dan mobile: tidak ada alamat browser), dan `platform/web/` (glue browser).

## Struktur folder

ADR 0011 menetapkan `platform/desktop/` dan `platform/mobile/`, masing-masing berisi titik masuk dan integrasi OS.

```text
platform/
  web/        (sudah ada)
  desktop/
    mod.rs    run(): membangun App dari bagian yang dibagi, meluncurkan Dioxus desktop
    http.rs   transport HTTP native (ureq) yang mengimplementasi kontrak
    token.rs  penyimpanan token di keychain OS (keyring)
    config.rs base URL, project, nama perangkat (berkas JSON di folder data aplikasi)
  mobile/
    mod.rs    run() untuk Dioxus mobile
    http.rs   transport HTTP native
    token.rs  penyimpanan token di keystore platform (belum diputuskan)
    config.rs
```

`platform/web/mod.rs` berisi komponen (App, FlowEditor, DataEditor, Settings) yang sekarang tercampur dengan glue browser. Sebelum S10, komponen itu dipindah ke `ui/app.rs` atau modul serupa di bawah `#[cfg(any(feature = "web", feature = "desktop", feature = "mobile"))]`, sehingga web, desktop, dan mobile memakai App yang sama. Glue browser (`initial_page`, `push_url`, `seeded_store`) tetap di `platform/web/`.

## Fitur Cargo

- `desktop = ["ui", "dioxus/desktop", "dioxus/launch"]`. Mengaktifkan `dioxus-desktop` (dan `wry` serta `tao`).
- `mobile = ["ui", "dioxus/mobile", "dioxus/launch"]`. Mengaktifkan `dioxus-mobile`.
- Semua dependensi baru bersifat optional dan hanya aktif di fitur masing-masing.

## Dependensi dan ukuran

| Dependensi | Status di Cargo.lock | Lisensi | Catatan |
|---|---|---|---|
| dioxus-desktop, wry, tao | tidak ada | dugaan: MIT atau Apache-2.0 | Menambah stack webview. Ukuran dan jumlah crate belum diukur; cli-113 perlu menjalankan `cargo tree` untuk fitur `desktop`. |
| dioxus-mobile | tidak ada | dugaan: MIT atau Apache-2.0 | Dukungan Dioxus 0.7 untuk mobile belum diverifikasi. |
| ureq | ada (2.12.1) | MIT atau Apache-2.0 (dugaan) | Sinkron, cocok dengan trait `Transport` di `adapter/http`. Dipilih untuk desktop dan mobile. |
| reqwest | ada (0.12.28) | MIT atau Apache-2.0 (dugaan) | Alternatif async. Tidak dipilih karena transport sudah sinkron. |
| keyring | ada (3.6.3) | MIT atau Apache-2.0 (metadata registry lokal) | Penyimpanan token desktop di keychain OS. |

Lisensi di atas dicek dari metadata registry lokal untuk keyring. Untuk crate yang belum ada di lock, lisensinya belum diverifikasi dan harus dicek oleh cli-113 sebelum dependensi ditambahkan.

## Token per perangkat dan base URL

- Token diperoleh dari pairing (`POST /v1/pairing/exchange`), berlaku 90 hari, dan dirotasi lewat `POST /v1/devices/self/rotate` (grace window 5 menit).
- Desktop: token disimpan di keychain OS lewat keyring. Tidak ditulis ke berkas, URL, atau log.
- Mobile: token disimpan di keystore platform. Pilihan API-nya belum diputuskan.
- Base URL dan project adalah konfigurasi di `config.rs`, berkas JSON biasa di folder data aplikasi (bukan rahasia). Tidak di-hard-code.
- Nama perangkat dikirim saat pairing agar pemilik bisa mencabut perangkat tertentu. Format nama mengikuti kontrak cli-137 (belum final).

## Fitur khusus platform (di luar cakupan slice pertama)

- Desktop: notifikasi OS (dari `state/notifications`), tray, dan akses berkas lokal. Ketiganya dicatat di ADR 0011 tetapi tidak dibuat di slice S10 pertama.
- Mobile: kamera dan push notification, juga di luar slice pertama.

## Urutan kerja

1. S10a: fitur `desktop` dan `platform/desktop/mod.rs` yang meluncurkan App yang sama dengan web, tanpa transport dan tanpa token (hanya penyimpanan sesi). Verifikasi: `cargo check -p plaesy-interface-client --features desktop --locked`.
2. S10b: transport `ureq` dan `config.rs`. Verifikasi: tes transport dengan server palsu (tanpa jaringan).
3. S10c: `token.rs` dengan keyring dan alur pairing. Verifikasi: tes penyimpanan dengan implementasi palsu; keychain asli diuji manual.
4. S11: sama dengan S10, dimulai setelah S10 hijau. Keputusan platform mobile (API token, dukungan Dioxus 0.7) diambil sebelum S11a.

## Yang masih terbuka

- Dukungan Dioxus 0.7 untuk mobile dan toolchain iOS atau Android (host Windows ini tidak punya Xcode).
- Ukuran stack webview (wry, tao) di Windows; WebView2 harus tersedia.
- Keputusan pemilik soal jalur jaringan mobile (`remaining-gaps.md`).
