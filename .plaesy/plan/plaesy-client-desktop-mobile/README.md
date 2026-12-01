# Rencana: klien desktop dan mobile Plaesy

Status: draf rencana, belum ada implementasi.

Verifikasi: tidak ada build atau tes workspace yang dijalankan. Klaim "ada" di bawah berasal dari membaca kode, bukan dari kompilasi atau menjalankan aplikasi. Klaim yang belum diverifikasi ditandai `[U]` (unverified) atau `[D]` (dugaan).

Basis: `ao/client-s11` (commit `97e4b8d9`, sama dengan `origin/backup/client-s11`). `origin/ao/client-s11` sudah tidak ada di remote. Lihat R1.

## Ringkasan

- Desktop: ada pengaturan, formulir pairing, dan penyimpanan token di keychain. Belum ada editor atau daftar data. Pairing masih berjalan di jalur yang sama dengan UI (lihat R3).
- Mobile: hanya kerangka kosong. Fitur `mobile` tidak mengaktifkan dependensi apa pun, dan modulnya hanya berisi komentar.
- Irisan pertama yang diusulkan: D1, pairing desktop yang layak pakai, tanpa backend baru.

## Target platform

| Platform | Target awal | Renderer | Catatan |
|---|---|---|---|
| Desktop | Windows (mesin pengembangan win32, keychain Windows) | Dioxus desktop, fitur `desktop` | Linux dan macOS belum diuji untuk keychain maupun lokasi berkas pengaturan. |
| Mobile | iOS, Android, atau keduanya (belum diputuskan) | Dioxus mobile, fitur `dioxus/mobile` | Toolchain Android dan iOS belum ada di mesin pengembangan (`platform/mobile/mod.rs:2`). Build iOS butuh macOS `[D]`. |
| Web | Referensi, sudah berjalan | Dioxus web, fitur `web` | Editor utama ada di `platform/web/mod.rs` (1309 baris). |

Dokumentasi Dioxus 0.7 (dicek lewat context7) menyebut fitur `dioxus/mobile` dan perintah `dx serve --ios` serta `dx serve --android`. Itu belum diuji di repo ini `[U]`.

## Yang sudah ada (terverifikasi dari kode, belum dikompilasi)

Berkas relatif terhadap `crates/plaesy/interface/client/`.

| Item | Status | Bukti |
|---|---|---|
| Fitur Cargo `desktop` | ada | `Cargo.toml:17` |
| Fitur Cargo `mobile` | kosong, tanpa dependensi | `Cargo.toml:19` |
| Titik masuk desktop `run()` | ada | `src/platform/desktop/mod.rs:14-16` |
| Formulir pengaturan dan pairing (alamat, project, nama perangkat, kode) | ada | `src/platform/desktop/mod.rs:54-121` |
| Berkas pengaturan JSON di `%APPDATA%\plaesy\client.json`, fallback `$HOME/.config` | ada | `src/platform/desktop/mod.rs:19-27`, `src/state/config.rs:34-63` |
| Validasi pengaturan | ada, ada tes | `src/state/config.rs:71-83`, `src/state/config_test.rs` |
| Pairing sinkron lewat ureq 2, timeout 15 detik | ada, tanpa tes | `src/platform/desktop/pairing.rs:18-27` |
| Token di keychain, service `plaesy-client` | ada, tanpa tes | `src/platform/desktop/token.rs:5-41` |
| Klasifikasi galat kontrak (401, 403, 412, dst.) | ada, ada tes | `src/adapter/http/contract.rs:197` (`classify`), `:224` (`ContractError`) |
| Tes untuk modul `platform/desktop/` | tidak ada | `platform/desktop/` hanya berisi `mod.rs`, `pairing.rs`, `token.rs` |
| Editor flow atau data di desktop | belum | `src/platform/desktop/mod.rs:4-5` menyatakan demikian |
| Komponen App dipindah ke `ui/` | belum | `src/platform/web/mod.rs` memegang App; `src/ui/mod.rs:3-5` hanya `components` dan `flow_view` |
| Transport WebSocket non-web | belum | `src/adapter/ws/` hanya berisi `port.rs` dan `protocol/` |
| Penyimpanan token mobile | belum, belum diputuskan | `src/platform/mobile/mod.rs:6` |
| Kontrak backend final | belum, masih usulan | `.plaesy/plan/plaesy-client-parity/plan.md:13`; `docs/platform/decisions.md`, bagian "Keputusan klien (2026-11-27)" |

Status "terpasang" di tabel ini berarti ada di kode. Tidak ada yang dikompilasi atau dijalankan dalam tugas ini.

## Irisan pertama yang bisa dikirim

**D1. Pairing desktop yang layak pakai (tanpa backend baru).**

- Pindahkan pemanggilan `pairing::exchange` dari jalur UI (`desktop/mod.rs:95-96`) ke thread latar. Hasilnya dikembalikan ke signal Dioxus.
- Pastikan keychain punya backend untuk Windows (lihat R4).
- Putuskan versi ureq lebih dulu (lihat R5).
- Tambah tes untuk `account_for` (`token.rs:11`) dan untuk klasifikasi balasan pairing di `contract.rs`, yang merupakan fungsi murni.
- Kriteria selesai:
  - `cargo test -p plaesy-interface-client --locked` lulus.
  - `cargo clippy -p plaesy-interface-client --features desktop --all-targets --locked -- -D warnings` lulus.
  - Pairing manual ke server lokal menyimpan token dan menampilkan status. Ini butuh mesin dengan Cargo dan server yang berjalan.
- Ukuran kecil. Tidak butuh backend baru.

**D2. Desktop baca-saja (daftar flow dan data).** Bergantung pada kontrak backend final dan transport HTTP native dengan token. Sebelumnya, App di `platform/web` dipindah ke `ui/` sesuai ADR 0011. Langkah ini menyentuh berkas web, jadi harus berurutan dengan slice web yang sedang berjalan.

**M0. Verifikasi build mobile.** Tambah fitur `mobile` yang mengaktifkan `dioxus/mobile`, dengan satu layar pairing. Build di mesin yang punya Android SDK dan NDK, atau Xcode di macOS. Kriteria: `dx serve --android` (atau `--ios`) menampilkan layar pairing. Keputusan token mobile harus ada dulu (R7).

Urutan yang diusulkan: P0 (basis, lihat R1), lalu D1, M0, dan D2 setelah kontrak backend final.

## Risiko

- **R1. Stack belum mendarat di main.** PR #19 (base `ao/client-s4b`) dan PR #22 (base `ao/client-s10`) sudah MERGED, tetapi ke branch induknya, bukan ke main. `origin/backup/client-s11` bukan ancestor dari `origin/main` (diperiksa dengan `git merge-base --is-ancestor`). Hasilnya, 41 commit di s11 belum ada di main, dan folder `platform/desktop` serta `platform/mobile` tidak ada di main.
- **R2. Kontrak backend belum final.** D2, sinkron dokumen, dan mobile bergantung padanya. `docs/platform/decisions.md` menyebut kontrak masih usulan sampai disetujui owner.
- **R3. Pairing berpotensi memblokir UI.** `spawn` di `desktop/mod.rs:95` menjalankan `pairing::exchange`, yang sinkron (`pairing.rs:25-27`). Jalur ini bisa menahan UI sampai 15 detik `[D]`, belum diuji.
- **R4. Keychain mungkin tanpa backend platform.** Crate klien mendeklarasikan `keyring = { version = "3", optional = true }` tanpa fitur platform (`Cargo.toml:34`). Root workspace mengaktifkan `apple-native`, `windows-native`, dan `linux-native` (`Cargo.toml:76` di root). Unifikasi fitur hanya terjadi bila build juga memuat paket yang memakai keyring dari workspace (`adapter/relay`). Build `-p plaesy-interface-client --features desktop` sendirian mungkin tidak mendapat backend `[U]`. Cek dengan `cargo tree -e features -i keyring`.
- **R5. Dua versi ureq.** Klien memakai ureq 2 (`Cargo.toml:36`), sedangkan workspace memakai ureq 3 (`Cargo.toml` root:102). `Cargo.lock` memuat ureq 2.12.1 dan 3.5.0 (baris 10004 dan 10024). Ini menambah ukuran build dan jalur dependensi ganda.
- **R6. HTTP tanpa TLS diizinkan.** `validate_settings` menerima `http://` (`state/config.rs:73-74`), dan default base URL adalah `http://127.0.0.1:8790` (`config.rs:22`). Jika pengguna mengisi server jarak jauh dengan `http://`, token pairing dikirim tanpa TLS. Aturan yang diusulkan: `http://` hanya untuk loopback. Ini keputusan owner.
- **R7. Token mobile belum punya tempat.** Fitur keyring di root workspace hanya mencakup Apple, Windows, dan Linux. Tidak ada backend Android `[U]`. Untuk iOS, `apple-native` mungkin cocok `[U]`.
- **R8. Build mobile belum pernah diuji.** Toolchain belum ada di mesin pengembangan. Dengan fitur `mobile` yang kosong, `cargo check --features mobile` hanya menguji kerangka.
- **R9. Rujukan yang putus.** `platform/mobile/mod.rs:4` dan body PR #19 merujuk `.plaesy/plan/plaesy-client-parity/desktop-mobile.md`. Berkas itu tidak ada di s11, yang hanya punya `plan.md`. Rencana ini menggantikan rujukan tersebut.
- **R10. Body PR #19 sudah tidak sesuai.** Body menyebut `dioxus-desktop`, `wry`, dan `tao` belum ada di lock. Di s11 ketiganya sudah ada di `Cargo.lock`, karena commit `ee96595c` memperbaruinya. Lisensinya belum diperiksa.
- **R11. Tempat pencatatan keputusan jaringan.** `AGENTS.md` mewajibkan jaringan saat runtime dicatat di `.plaesy/decisions.md`. Berkas itu tidak ada di checkout ini. Keputusan klien yang ada ada di `docs/platform/decisions.md`.
- **R12. Lokasi pengaturan di non-Windows.** Fallback `$HOME/.config/plaesy/client.json` (`desktop/mod.rs:23-25`) bukan lokasi konvensional macOS. Dampaknya kecil.
- **R13. Token web dan desktop berbeda.** Web hanya menyimpan token di memori halaman (`docs/platform/decisions.md`, bagian "Jalur jaringan klien web"). Desktop memakai keychain. Ini disengaja, tetapi perlu diingat saat kode dibagi antarplatform.

## Pertanyaan terbuka untuk pemilik

1. **Mobile:** iOS, Android, atau keduanya dulu? Toolchain apa yang tersedia? Xcode hanya ada di macOS.
2. **Basis (R1):** apakah stack s0 sampai s11 di-merge ke main, atau dibuat ulang dari main? Ini memblokir semua slice.
3. **D1:** setuju dengan pairing non-blocking dan tes sebelum D2?
4. **TLS (R6):** boleh `http://` untuk server non-loopback? Usulan: tolak, kecuali loopback.
5. **ureq (R5):** pakai v2 atau v3? Usulan: v3, karena sudah dipakai workspace, dengan migrasi kode pairing.
6. **Token mobile (R7):** keystore native per platform, atau tunda mobile sampai ada keputusan?
7. **Pencatatan (R11):** di mana keputusan jaringan runtime dicatat, karena `.plaesy/decisions.md` tidak ada?
8. **D2:** menunggu kontrak backend final, atau boleh memakai kontrak usulan yang diberi tanda provisional seperti S2c?
