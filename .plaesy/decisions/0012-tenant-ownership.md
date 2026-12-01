# ADR 0012: Model tenant, kepemilikan, dan otorisasi minimum

- Status: **diterima** (keputusan pemilik produk, 2026-12-01; lihat `docs/platform/decisions.md`)
- Tanggal: 2026-12-01
- Pengambil keputusan: pemilik produk
- Berlaku untuk: skema bersama/remote, API, kolaborasi, dan auth di `crates/plaesy/`
- Menggantikan: -
- Digantikan oleh: -
- Terkait: ADR 0003, 0011; `docs/platform/decisions.md` (Architecture 9, Security 1); `docs/platform/quality.md` (isolasi lintas tenant)

## Ringkasan

Hierarki tiga tingkat: **organisasi > workspace > proyek**. Organisasi adalah batas tenant. Workspace mengelompokkan proyek dan anggota. Proyek adalah unit data dan unit grant agen. Semua akses default-deny dan fail closed.

## Keputusan

1. **Hierarki:** `organization` berisi `workspace`, dan `workspace` berisi `project`. Tiap entitas punya tepat satu `owner_id` (prinsipal manusia).
2. **Prinsipal dan peran tingkat sistem (diterima pemilik, 2026-12-01):**
   - `super_admin`: mengakses semua tenant. Hanya super admin yang membuat tenant, menetapkan admin tenant, menambah super admin lain, dan mengatur fitur tiap tenant. Bootstrap: super admin pertama ditetapkan sekali pada inisialisasi.
   - `tenant admin`: mengelola tenant-nya sendiri saja (workspace, peran, dan anggota). Tidak bisa menyentuh tenant lain.
   - `multi-tenant`: satu pengguna boleh menjadi anggota lebih dari satu tenant. Penugasan dilakukan super admin atau admin tenant tersebut. Peran workspace hanya boleh diberikan jika pengguna sudah anggota tenant workspace itu.
   - Status fitur per tenant (diusulkan, diterapkan di kode): super admin menetapkan salah satu dari tiga status untuk tiap tenant.
     - `active`: tersedia penuh.
     - `maintenance`: hanya baca (`View`). Tulis ditolak untuk semua, termasuk super admin, dengan alasan `FeatureInMaintenance`.
     - `disabled` (default jika tidak diatur): ditolak untuk semua, termasuk super admin, sebelum pemeriksaan peran.
   - `human` (pengguna terautentikasi), `agent` (terikat ke satu tenant, diberi grant per proyek, bisa dicabut), dan `system` (proses internal, tidak bisa login sebagai manusia).
3. **Peran dapat diatur admin, per fitur (diterima pemilik, 2026-12-01):** peran adalah kumpulan level akses per fitur dengan level `None` < `View` < `Edit` < `Full`. Setiap peran punya level `default` dan override per fitur, sehingga bisa dibuat peran "hanya lihat laporan" atau "penuh pada tugas, tanpa akses tagihan".
   - Built-in per workspace: `owner` (Full), `member` (Edit), `viewer` (View). Admin bisa mengubah atau menambah peran.
   - Admin = pemilik workspace atau `org_admin`. Hanya admin yang bisa mendefinisikan peran dan menugaskannya ke anggota. Pemilik workspace tetap admin walau peran yang diberikan kepadanya lebih rendah.
   - Peran proyek ditugaskan oleh pemilik proyek atau admin workspace, dan hanya untuk anggota workspace.
   - Level efektif per fitur = minimum(peran proyek, peran workspace). Peran proyek tidak bisa melampaui warisan workspace.
   - Organisasi: `org_admin`, `org_member`.
4. **Grant agen:** diberikan secara eksplisit per proyek atau per workspace, dengan aksi terbatas (baca, tulis, jalankan). Agen tidak mewarisi grant dari organisasi.
5. **Default-deny:** akses yang tidak tercantum ditolak. Kegagalan pemeriksaan otorisasi (error internal, data hilang) juga menolak.
6. **Transfer kepemilikan:** hanya oleh pemilik saat ini. Untuk proyek, transfer ke anggota workspace. Untuk workspace, transfer ke `org_admin`. Transfer dicatat di audit dan butuh konfirmasi penerima.
7. **Bootstrap:** instance baru membuat satu organisasi dengan satu `org_admin` manusia pada inisialisasi. Pemulihan dilakukan lewat langkah lokal yang tercatat, bukan lewat jaringan.
8. **Pemisahan data:** setiap tabel bersama membawa `organization_id` dan `project_id`. Query tanpa filter tenant dianggap bug.
9. **Cabut akses:** pencabutan peran atau grant berlaku pada permintaan berikutnya, tanpa menunggu sesi berakhir.

## Opsi yang dinilai

| Opsi | Kelebihan | Kekurangan | Penilaian |
|---|---|---|---|
| A. Satu organisasi, proyek sebagai unit | Sederhana; sesuai arah awal di `decisions.md` | Tidak mendukung banyak organisasi dalam satu instance | Ditinggalkan atas pilihan pemilik |
| **B. Organisasi > workspace > proyek** (diterima) | Mendukung organisasi besar dan banyak tim; batas tenant jelas | Lebih banyak aturan warisan dan transfer; migrasi lebih berat | Dipilih pemilik |
| C. Tanpa hierarki, akses per item | Paling sederhana | Tidak bisa membatasi agen per proyek; rawan kebocoran | Ditolak |

## Matriks otorisasi minimum (rancangan uji)

Setiap baris harus punya test yang gagal bila aturannya dilanggar.

| Kasus | Harapan |
|---|---|
| Anggota organisasi A membaca workspace milik organisasi B | Ditolak |
| Anggota workspace W1 membaca proyek di W2 | Ditolak |
| `ws_viewer` menulis ke proyek di workspace-nya | Ditolak |
| `owner` proyek yang peran workspace-nya diturunkan ke `ws_viewer` | Peran proyek tidak boleh lebih longgar dari warisan; diuji |
| Agen dengan grant di proyek A menulis ke proyek B | Ditolak |
| Agen yang grant-nya dicabut mencoba aksi yang sebelumnya diizinkan | Ditolak pada permintaan berikutnya |
| Transfer proyek tanpa konfirmasi penerima | Ditolak |
| Transfer workspace oleh bukan pemilik | Ditolak |
| Pemeriksaan otorisasi gagal karena error internal | Ditolak (fail closed) |
| Token agen dipakai di luar proyeknya | Ditolak dan tercatat di audit |

## Konsekuensi

- Skema bersama dan API remote sekarang bisa dirancang di atas tiga tingkat ini.
- Penyimpanan PostgreSQL (keputusan pemilik, 2026-12-01) ada di `crates/plaesy/adapter/tenancy-postgres`. Tabel relasional membawa `organization_id`, dan tabel proyek juga membawa `project_id`. Pengecualian: `audit_log` tidak membawa tenant, karena keputusan atas proyek yang tidak dikenal tidak punya tenant untuk dicatat. Simpan menulis ulang seluruh state dalam satu transaksi. Audit hanya bertambah. Ini diuji terhadap PostgreSQL 17.11 lokal (`plaesy_test`).
- Setiap tabel bersama wajib membawa `organization_id` dan `project_id`. Ini memengaruhi migrasi skema yang ada.
- Matriks di atas menjadi bagian wajib `docs/platform/quality.md`.

## Yang belum diputuskan

- Identitas eksternal (OIDC, SSO, SCIM): di luar ADR ini; lihat `decisions.md` Security 1.
- Kebijakan retensi audit: lihat `decisions.md` Security 3.
- Batas jumlah anggota dan proyek per workspace: belum ditetapkan.

## Cara verifikasi

Implementasikan matriks di atas sebagai test, lalu jalankan `cargo test --workspace --locked`. Semua kasus harus lulus sebelum model ini dianggap berlaku di kode.

## Implementasi (2026-12-01)

- Model: `crates/plaesy/domain/identity/src/tenancy/` (aturan), `snapshot.rs` (bentuk datar untuk penyimpanan).
- Penyimpanan: `crates/plaesy/adapter/tenancy-postgres/` (tabel relasional, transaksi, audit hanya menambah).
- HTTP: `crates/plaesy/interface/http/src/tenancy.rs` (rute) dan `auth.rs` (verifikasi OIDC, JWKS, pembaruan otomatis).
- Server: `crates/plaesy/interface/cli/src/cli/server.rs` (listener HTTP/HTTPS, konfigurasi dari lingkungan).
- Panduan operator: `docs/platform/server-tenancy-auth.md`.
- Autentikasi: OAuth 2.0 / OIDC dengan access token JWT (keputusan pemilik). Header `X-Plaesy-User` sudah dihapus.
- TLS: rustls di server (keputusan pemilik). Untuk server bersama, boleh juga diakhiri di Caddy di depan.
