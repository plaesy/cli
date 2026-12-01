---
spec: plaesy-agent-platform
topic: chore-measure-control-plane-availability-over-28-days
title: Measure control-plane availability over 28 days
phase: implement
status: backlog
---

# Measure control-plane availability over 28 days

## Goal

Ukur ketersediaan control plane terhadap threshold delegated 99,9% selama 28 hari, dengan probe yang berjalan terus-menerus dan log yang bisa diaudit. Sumber threshold: `.plaesy/decisions.md` (bagian "Delegated decisions (2026-11-19, revocable by the owner)"), dicatat di `.plaesy/spec/plaesy-agent-platform/nfr-benchmarks.md` (NFR-A1).

## Scope

- Probe: satu request health setiap 60 detik ke endpoint yang sudah ditetapkan, dengan timeout 5 detik. Endpoint pada server `plaesy server` adalah `GET /v1/health` (`crates/plaesy/interface/http/src/lib.rs`), tetapi endpoint control plane yang sebenarnya belum ditetapkan.
- Log setiap probe: timestamp UTC dan zona Asia/Jakarta, status, dan latensi. Log disimpan di luar repo; hanya ringkasan yang masuk ke dokumen.
- Hitung ketersediaan dengan penyebut 40.320 jendela (28 × 1.440). Jendela yang tidak tercakup probe dihitung sebagai `unknown`, bukan sukses.

## Non-goals

- Tidak menyatakan SLO terpenuhi di target deployment. Pengukuran ini hanya untuk lingkungan probe yang dipakai.
- Tidak mengukur kualifikasi di target deployment. Itu task `high_chore-qualify-nfr-on-target-deployment-profile`.

## Deliverables

- Skrip probe yang dapat diulang di `scripts/nfr/availability_probe.py`.
- Laporan ringkas `.plaesy/spec/plaesy-agent-platform/nfr-availability-28d.md`: jendela waktu, endpoint, jumlah probe, probe gagal, jendela `unknown`, dan ketersediaan yang dihitung.

## Dependencies

- Spec NFR dan threshold: `high_chore-define-measurable-workflow-nfrs-and-benchmark-thresholds`.
- Lingkungan yang hidup selama 28 hari. Belum ada di checkout ini; mesin pengembangan tidak dianggap memenuhi. Menunggu keputusan pemilik tentang tempat probe berjalan.

## Acceptance criteria

- [ ] Jendela waktu (awal dan akhir, UTC dan Asia/Jakarta) dan penyebut 40.320 tercatat di laporan.
- [ ] Probe berjalan setiap 60 detik selama 28 hari berturut-turut. Setiap sampel punya timestamp dan status.
- [ ] Jendela yang tidak tercakup probe (proses mati, mesin tidur, jaringan putus) dihitung `unknown` dan ditampilkan terpisah dari kegagalan.
- [ ] Ketersediaan = jendela sukses / 40.320, dengan sukses = status 2xx dalam timeout 5 detik. Nilai ≥ 99,9% (paling banyak 40 probe gagal) dicatat sebagai hasil, tidak sebagai klaim sebelum jendela selesai.
- [ ] Laporan menyebut bahwa probe berjalan dari satu titik pengamatan. Tidak ada klaim ketersediaan dari sisi pengguna.
- [ ] Jika jendela gagal atau tidak lengkap, laporan menyatakan hasilnya tidak memenuhi, tanpa menghapus sampel.
