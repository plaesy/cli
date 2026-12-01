---
spec: plaesy-agent-platform
topic: chore-qualify-nfr-on-target-deployment-profile
title: Qualify NFR thresholds on the target deployment profile
phase: implement
status: backlog
---

# Qualify NFR thresholds on the target deployment profile

## Goal

Jalankan ulang pengukuran NFR di lingkungan target deployment (profil bersama self-hosted, sesuai keputusan pemilik 2026-11-19) dan bandingkan hasilnya dengan threshold delegated. Hasil dari mesin pengembangan tidak boleh dipakai sebagai bukti kualifikasi target.

## Scope

- Profil target: perangkat keras, OS, penyimpanan, topologi jaringan, dan penyedia. Semuanya `UNKNOWN` sampai pemilik menetapkan target.
- Ulangi probe latensi read (`scripts/nfr/read_latency.py`) dengan minimal 3 run warm dan 3 run cold, dan catat p95 per run.
- Ulangi drill restore dengan jadwal backup yang sebenarnya, dan ukur RPO dan RTO dari jadwal itu. Drill library (`restore_drill_test`) hanya bukti awal.
- Probe ketersediaan 28 hari dijalankan oleh `high_chore-measure-control-plane-availability-over-28-days` di lingkungan yang sama.

## Non-goals

- Tidak memakai angka mesin pengembangan sebagai hasil target.
- Tidak menentukan kapasitas produksi. Itu keputusan terpisah setelah profil target ada.

## Deliverables

- Dokumen profil target dengan bukti: perangkat keras, OS, versi perangkat lunak, topologi, dan tanggal.
- Hasil terukur per threshold (latensi, RPO, RTO, restore drill), dengan pass atau fail yang eksplisit untuk tiap threshold.

## Dependencies

- Lingkungan target deployment. Belum ada di checkout ini. Menunggu keputusan pemilik (penyedia, profil, dan akses).
- Kapasitas host: `high_chore-establish-local-hardware-capacity-baseline`.
- Siklus install, backup, restore, dan rollback: `high_chore-verify-install-backup-restore-and-rollback-lifecycle`.
- Threshold: `high_chore-define-measurable-workflow-nfrs-and-benchmark-thresholds`.

## Acceptance criteria

- [ ] Profil target tercatat dengan bukti (perintah atau tangkapan layar yang bisa diperiksa). Setiap bagian yang belum diketahui tetap `UNKNOWN`.
- [ ] Latensi read p95 diukur minimal 3 run warm dan 3 run cold di target, dengan jumlah sampel, varians, dan perintah. Hasil dibandingkan dengan < 200 ms, dan pass atau fail ditulis eksplisit.
- [ ] Drill restore dijalankan di storage target dengan jadwal backup yang sebenarnya. RPO (≤ 1 jam) dan RTO (≤ 4 jam) diukur, bukan diasumsikan dari jadwal.
- [ ] Tidak ada angka dari mesin pengembangan yang muncul sebagai hasil target.
- [ ] Jika salah satu threshold tidak terpenuhi, dokumen menyatakan itu. Tidak ada klaim SLO terpenuhi tanpa pengukuran di target.
