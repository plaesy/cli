# Rencana: paritas fitur Agent Orchestrator (Orchestrator.inc) di plaesy

Sumber: `docs/platform/feature-inventory/agent-orchestrator.md` (191 baris, commit upstream 0d22e2cd). Status tiap baris diverifikasi ke `crates/` dan disimpan di `docs/platform/feature-inventory/agent-orchestrator.md` (kolom Status). Urutan prioritas: `docs/platform/feature-inventory/cross-product-priorities.md`. Basis commit: `origin/main` = 4716d5d.

Ringkasan verifikasi: ada 0, sebagian 25, belum 161, berbeda 1, info 4 (total 191).

## Keputusan

- Satu slice = satu area. Logika slice di modul sendiri. Slice hanya menyentuh berkas bersama lewat langkah kecil yang dicatat di aturan berkas bersama di bawah.
- Urutan gelombang mengikuti dependensi, bukan skor mentah. Baris prioritas 1 (review comments: AOR-132, 141, 144) dan prioritas 2 (AOR-124, 175, 176, 180) belum bisa dikerjakan: review comments butuh SCM/PR (gelombang 3), auth perangkat butuh listener remote yang belum punya model perangkat.
- Tidak ada jaringan baru tanpa opt-in konfigurasi dan entri di `docs/platform/decisions.md`. Slice jaringan ditandai `[butuh keputusan]` dan tidak dikerjakan sebelum pemilik setuju.
- Telemetri (AOR-015) dikirim ke server bertentangan dengan aturan local-only. Diputuskan pemilik, tidak dikerjakan.
- Harness agen (AOR-082–121, AOR-123) dikerjakan sebagai satu registry berbasis data: nama, binary, kapabilitas, dan cek kesiapan "ada di PATH + versi". Tidak ada kode per agen. Diuji dengan PATH palsu.
- Cloud, browser, mobile pairing: ditandai `[butuh keputusan]` (butuh layanan hosting atau dependensi eksternal yang belum ada di plaesy).

## Aturan berkas bersama

- `interface/cli/src/cli/mod.rs`: tiap slice menambah tepat satu variant di enum `Command`, satu arm di `telemetry_name`, satu arm di dispatch, dan satu `pub mod`. Konflik di sini diselesaikan oleh cli-113.
- `CHANGELOG.md` `[Unreleased]`: tiap slice menambah tepat satu bullet.
- `Cargo.toml` dan `Cargo.lock`: hanya slice yang butuh edge dependensi baru. Gelombang yang sama tidak boleh punya dua slice seperti ini.
- `docs/platform/decisions.md`: hanya slice jaringan.
- `docs/platform/feature-inventory/agent-orchestrator.md`: status diubah hanya oleh slice yang mengubah perilaku, dengan baris yang sama.

## Cek dan kriteria selesai (berlaku untuk tiap slice)

- Cek Cargo hanya lewat cli-113 (integrator). Perintah yang diminta: `cargo test -p <crate> --locked <filter>`, `cargo clippy -p <crate> --all-targets --locked -- -D warnings`, `cargo fmt --all -- --check`. Tidak ada `cargo test --workspace`.
- Tes di `<name>_test.rs` di samping modul.
- Penyimpanan SQLite baru: tes migrasi membuka DB lama.
- Markdown yang diubah lulus `plaesy validate markdown <paths> --no-baseline`.
- Satu bullet CHANGELOG.
- Baris status di inventaris diperbarui.
- Catatan memori di Plaesy Memory untuk pelajaran dan keputusan (lihat aturan memori dari orkestrator).

## Slice

### Gelombang 1: lokal, tanpa dependensi antar slice

| Slice | AOR | Prioritas | Area (crate / berkas) | Ringkas kriteria selesai | Dependensi |
|---|---|---|---|---|---|
| S1 triage lokal | 014 | 3 (redaksi) | `interface/cli` `triage.rs`, `triage_test.rs`; `Cargo.toml` + `Cargo.lock` (tambah `plaesy-domain-identity`) | `plaesy triage [--out <file>]` menulis bundel diagnostik (versi, OS, git, status repo, nama provider tanpa kunci). Semua keluaran lewat `redact_text`. Tidak ada posting. Tes: token gaya `xoxb-…` di input tidak muncul di keluaran. | Tidak ada |
| S2 registry harness | 082–121, 123 | 11 / 15 | `support/common` `harness.rs` (data + cek PATH); `interface/cli` `harness.rs` untuk `plaesy harness ls/check` | Registry 40 entri. `check` melaporkan terpasang/tidak dengan versi dari PATH. Tes PATH palsu. Tidak menjalankan agen. | Tidak ada |
| S3 status sesi turunan | 033, 035 | 11 | `interface/cli` `sessions.rs` (perluas `list`); `support/common` `sessions.rs` | Keluaran `sessions list` menambah branch git dan umur dari fakta lokal. Status tetap self-reported sampai slice gelombang 2. | Tidak ada |
| S4 notifikasi durable | 157, 158, 160 | 16 | `support/common` `notify.rs` (store `.plaesy/notifications.jsonl`); `interface/cli` `notify.rs` (`ls`, `read`, `clear`) | Empat jenis (input dibutuhkan, siap merge, merged, ditutup) bisa ditulis dan dibaca. Tandai dibaca tidak menghapus. | Tidak ada |
| S5 jadwal prompt agen | 149, 150, 151, 152, 153, 155, 156 | 9 | `interface/cli` `automation.rs`, `automation_test.rs`; pakai `plaesy-adapter-memory` `schedule::cron` | Automation tersimpan di `.plaesy/automations/`. Jadwal: cron lima field atau interval. Prompt maks 4.096 byte. Run ganda dicegah. Dijalankan lewat `plaesy` yang sudah ada (bukan daemon). | Tidak ada |
| S6 riwayat chat berhalaman | 071 | 11 | `interface/cli` `chat_history.rs` | `chat history --page N --size M` membaca riwayat per halaman. | Tidak ada |
| S7 fork sesi chat | 043, 045, 046 | 23 | `interface/cli` `chat_fork.rs`, `chat_fork_test.rs` | Fork dari giliran N dari berkas JSONL. Giliran tanpa data dicatat sebagai tidak bisa di-fork. Berkas asal tidak berubah. | S6 (memakai pembacaan halaman) |
| S8 doctor git dan tmux | 003 | 15 | `interface/cli` `doctor.rs` | Cek git dan tmux (tmux hanya di Unix). Tes dengan PATH palsu. | Tidak ada |
| S9 cek kesehatan dan konfigurasi proyek | 017 (get, set-config, rm), 030 | 18 | `interface/cli` `projects.rs` | Subperintah `get`, `set-config`, `rm`. Urutan resolusi proyek (`--project`, env, cwd). | Tidak ada |

### Gelombang 2: butuh hasil gelombang 1

| Slice | AOR | Prioritas | Area | Kriteria selesai | Dependensi |
|---|---|---|---|---|---|
| S10 worktree per sesi | 056, 057, 063 | 6 | `support/common` `git.rs` + `worktree.rs`; `interface/cli` `sessions.rs` | Worktree di `.plaesy/worktrees/<sesi>` dengan branch `ao/<sesi>/root` dari HEAD. Tes dengan repo git sementara. | S3 (ID sesi) |
| S11 pembersihan worktree | 060, 061, 062 | 6 | `support/common` `worktree.rs`; `interface/cli` `sessions.rs` | Cleanup melewati worktree kotor dan mencatat alasan. `--dry-run`. | S10 |
| S12 relay ke sesi | 040, 160 | 19 | `adapter/relay`; `interface/cli` `relay.rs` | Pesan ke sesi (ID sesi sebagai identitas). Tes antrean klaim. | S3 |
| S13 sesi kill, restore, rename, delete | 037, 038, 039 | 11 | `interface/cli` `sessions.rs` | Subperintah dan perubahan status lokal. | S3 |
| S14 artefak | 171, 032 | 22 | `support/common` `artifacts.rs`; `interface/cli` `artifact.rs` | `artifact add` menyalin berkas ke `.plaesy/artifacts/` dan mencatat. Tidak ada tab UI. | Tidak ada |
| S15 cek Git lokal untuk review | 136 (perluas), 137 | 6 | `support/tasks` `claim.rs` | Klaim tugas dengan batas: tidak ada klaim PR. | Tidak ada |

### Gelombang 3: butuh keputusan pemilik sebelum dikerjakan

- `[butuh keputusan]` SCM dan PR (AOR-135, 138–144): polling GitHub/GitLab lewat `gh`/API. Butuh opt-in konfigurasi dan entri `decisions.md`. Mencakup loop review (AOR-125–134) yang bergantung padanya.
- `[butuh keputusan]` Tracker intake (AOR-145–148): jaringan, opt-in.
- `[butuh keputusan]` Akun dan auth perangkat (AOR-124, 175, 176, 180, 181): butuh model perangkat yang belum ada di plaesy. Listener remote saat ini hanya bearer tunggal.
- `[butuh keputusan]` Mobile, cloud, browser (AOR-162–170, 172–174, 177–179, 182–187): butuh layanan hosting atau dependensi eksternal.
- `[butuh keputusan]` Telemetri ke server (AOR-015): bertentangan dengan aturan local-only.
- Terminal dan PTY (AOR-065–069): belum dijadwalkan. Butuh dependensi PTY dan keputusan platform.
- Orkestrasi worker dan orchestrator (AOR-028–031, 034, 041–042, 049–055): bergantung pada S3, S10, S12. Dijadwalkan setelah gelombang 2.
- Chat: status approval, usage, rollback (AOR-070, 072–076, 077–081, 122): ditunda, butuh provider yang ada.

## Status

- S0 (plan dan koreksi inventaris): selesai di cabang `ao/tambahkan-feature-orcher/orchestrator-plan`.
- S1 (triage lokal): dikerjakan di cabang `ao/tambahkan-feature-orcher/triage`. Menunggu cek cli-113.
- Lainnya: belum dimulai.
