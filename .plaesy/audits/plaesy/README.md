# Audit Plaesy

Audit ini membandingkan kemampuan Plaesy dengan 14 produk yang sudah diaudit (`.plaesy/audits/<produk>/`). Hasilnya adalah bukti discovery, bukan klaim paritas, cakupan yang disetujui, atau daftar tugas.

## Isi folder

- [`gaps/README.md`](gaps/README.md): metode, hitungan per produk, koreksi selama verifikasi, cakupan per baris dan per kategori, tema lintas produk, dan keputusan untuk pemilik.
- [`gaps/plaesy-inventaris.md`](gaps/plaesy-inventaris.md): permukaan Plaesy (CLI, subcommand, MCP, HTTP, ACP, crate) dengan bukti `file:line`, dan padanannya ke baris audit.
- Temuan di Plaesy: [`gaps/bugs.md`](gaps/bugs.md) (BUG), [`gaps/missing-features.md`](gaps/missing-features.md) (FTR), dan [`gaps/ux.md`](gaps/ux.md) (UX). Aturan ID dan severitas ada di [README gaps](gaps/README.md#temuan-di-plaesy).
- [`gaps/cek-belum-per-baris.tsv`](gaps/cek-belum-per-baris.tsv): hasil pemeriksaan per baris untuk 699 baris `belum`.
- `gaps/<produk>.md`: satu file per produk (14 file). Isinya: hitungan, tabel `sebagian` yang sudah diverifikasi (ID, fitur, bukti Plaesy, celah), tabel `belum` per kategori dengan disposisi dan kandidat `file:line`, serta diskrepansi.
- Tidak ada `features/`. Plaesy bukan produk yang diaudit, jadi tidak punya inventori fitur sendiri. Gap per produk ada di `gaps/`.

## Cara membaca `gaps/`

1. Mulai dari [`gaps/README.md`](gaps/README.md) untuk hitungan dan keputusan yang masih terbuka.
2. Buka `gaps/<produk>.md` untuk detail satu produk.
3. Status memakai kosakata skill audits: `belum`, `sebagian`, `ada`. Disposisi (dalam domain atau luar domain) adalah lapisan analisis, bukan status audit.
4. Bukti berupa path di `crates/` dan nama tes. Kutipan `file:line` ditulis bila ada.

## Status

- Revisi Plaesy yang diperiksa: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`.
- Tanggal analisis: 2026-12-01.
- Hitungan (4.935 baris unik dari 14 produk): `belum` 4.731, `sebagian` 201, `ada` 3 (AOR-153, OPN-012, HRM-172).
- Tidak ada build atau tes yang dijalankan. Verifikasi berbasis pembacaan kode dan nama tes.

## Batas

- Baris `belum` diklasifikasi per kategori, bukan per baris. Kategori luar domain tidak diperiksa per baris.
- `docs/platform/` tidak ada di worktree ini, sehingga tidak dipakai sebagai bukti.
- Pemetaan ke RP dan backlog belum dibuat; tabel RP-001..046 tidak ada di checkout ini.
- Dua produk (Agent Orchestrator dan OpenBot) tidak punya ledger.

## Tautan

- Indeks semua audit: [`../../audits.md`](../../audits.md).
- Keputusan untuk pemilik: lihat bagian "Keputusan untuk pemilik" di [`gaps/README.md`](gaps/README.md).
