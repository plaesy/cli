---
spec: plaesy-agent-platform
topic: chore-define-measurable-workflow-nfrs-and-benchmark-thresholds
title: Define measurable workflow NFRs and benchmark thresholds
phase: implement
status: backlog
---

# Define measurable workflow NFRs and benchmark thresholds

## Goal

Tetapkan NFR dan benchmark yang dapat diukur untuk workflow/profile terpilih berdasarkan kebutuhan owner dan hardware terukur.

## Scope

- Ukur threshold delegated di `.plaesy/decisions.md` (bagian "Delegated decisions (2026-11-19, revocable by the owner)"; `docs/platform/decisions.md` sudah tidak ada): ketersediaan control plane 99,9% selama 28 hari, latensi baca p95 di bawah 200 ms, RPO paling lama 1 jam, RTO paling lama 4 jam, dan restore drill bulanan.
- Gunakan cohort delegated 3–5 orang dengan satu operator utama. Jangan membuka data produksi atau efek samping eksternal selama uji sintetis.
- Pisahkan sizing hardware dan kapasitas produksi dari bukti host pengembangan. Jangan menyatakan SLO terpenuhi sebelum diukur di profil target deployment.

## Non-goals

- Tidak menyimpulkan kapasitas produksi dari VM pengembangan.
- Tidak menyatakan paritas atau menandai pekerjaan selesai tanpa bukti eksekusi.
- Tidak mengubah threshold delegated. Threshold itu revocable dan tercatat di log keputusan.

## Deliverables

- Tabel NFR: metrik dan threshold delegated, workload, lingkungan, protokol pengukuran yang dapat diulang, hasil yang diamati, dan batasannya. Ada di `.plaesy/spec/plaesy-agent-platform/nfr-benchmarks.md`.
- Rencana workload sintetis untuk 3–5 pengguna, baseline kapasitas, dan UNKNOWN yang jelas di mana lingkungan target belum bisa diukur.

## Dependencies

- Cohort, keberhasilan, baseline, dan threshold NFR awal delegated dan revocable di `.plaesy/decisions.md`. Provider dan detail profil deployment tetap UNKNOWN.
- Pengukuran ketersediaan 28 hari: `high_chore-measure-control-plane-availability-over-28-days`.
- Kualifikasi di target deployment (termasuk RPO/RTO operasional dan restore drill bulanan): `high_chore-qualify-nfr-on-target-deployment-profile`.

## Acceptance criteria

Status per kriteria. Kriteria yang terbuka tidak dinyatakan selesai.

- [x] Jendela pengukuran dan penyebut ketersediaan dicatat: 28 hari, 40.320 jendela probe 1 menit (NFR doc §2, §3.4). Pengukuran 99,9% sendiri belum dilakukan dan dipindah ke `high_chore-measure-control-plane-availability-over-28-days`. 99,9% adalah target delegasi, bukan klaim hasil.
- [x] Latensi baca p95 diukur dengan workload yang dinyatakan, jumlah sampel, dan perintah yang dapat diulang, di mesin pengembangan: p95 1,44–2,35 ms warm dan 0,98–1,18 ms cold, 27.600 sampel (NFR doc §3.2, §4, §6.1). Ini bukan pengukuran di target. Target ditangani task kualifikasi.
- [ ] RPO ≤ 1 jam, RTO ≤ 4 jam, dan restore drill bulanan. Dibuktikan di level library pada data sementara: restore 2.000 record identik, 500 record setelah backup hilang sesuai jendela RPO, komponen RTO 19 ms (NFR doc §3.3, §6.2). Yang belum: RPO dan RTO operasional dengan jadwal backup yang sebenarnya, dan cadence bulanan. Dipindah ke `high_chore-qualify-nfr-on-target-deployment-profile`. Kriteria ini tetap terbuka di task ini.
- [x] Baseline mencatat host dan perangkat lunak, run warm dan cold, jumlah sampel, variasi, dan perintah. Hasil yang diamati dipisahkan dari threshold (NFR doc §5, §6).
- [x] Akselerator, performa, atau kapasitas yang belum diukur ditandai UNKNOWN. Tidak ada angka sintetis yang disajikan sebagai hasil target (NFR doc §5, §7).
- [x] Pilihan cohort, keberhasilan, dan NFR delegated ditandai revocable dan ditautkan ke `.plaesy/decisions.md` (NFR doc §1).
