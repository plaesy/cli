# NFR dan threshold benchmark: plaesy-agent-platform

Status: draft. Hasil yang diamati di mesin pengembangan sudah tercatat (bagian 6). Hasil itu bukan kualifikasi target deployment. Semua SLO yang belum diukur ditandai `NOT MEASURED`, dan tidak ada klaim SLO terpenuhi.

Task: `high_chore-define-measurable-workflow-nfrs-and-benchmark-thresholds`.
Spec induk: [README.md](README.md) (requirement R3, R10, R11, R13).
Task lanjutan: `high_chore-measure-control-plane-availability-over-28-days`, `high_chore-qualify-nfr-on-target-deployment-profile`.

## 1. Sumber dan status delegasi

Task merujuk ke `docs/platform/decisions.md`, tetapi file itu tidak ada lagi di repo. Dihapus dalam commit `2b7be9d6` (`wip progress`) dan dipindahkan ke `.plaesy/decisions.md`. Sumber threshold yang dipakai di sini:

- Bagian "Delegated decisions (2026-11-19, revocable by the owner)", butir 5 (NFR thresholds) dan butir 2 (success outcome).
- Tabel "Owner decision status", baris control-plane availability, read latency, dan run-state recovery.
- Dokumen proposal yang dirujuk keputusan itu (`docs/platform/proposed-defaults-2026-11-19.md`) juga tidak ada di repo. Tidak dipakai sebagai sumber.

Semua threshold di bawah berstatus **Delegated, revocable**. Ini bukan persetujuan pemilik, dan pemilik dapat mengubahnya kapan saja. Keputusan `Owner revokes or changes NFR` membuka kembali pekerjaan terkait.

## 2. Threshold dan status

| ID | Metrik | Threshold (delegated, revocable) | Status |
| --- | --- | --- | --- |
| NFR-A1 | Ketersediaan control plane, 28 hari, penyebut 40.320 jendela probe 1 menit | ≥ 99,9% | NOT MEASURED. Task `high_chore-measure-control-plane-availability-over-28-days`. |
| NFR-L1 | Latensi baca p95 | < 200 ms | Diamati di mesin pengembangan: p95 0,98–2,35 ms (bagian 6.1). Belum diukur di target. |
| NFR-L2 | SLI ambang: request baca < 200 ms, jendela 28 hari | ≥ 95% | Sampel mesin pengembangan 100% < 200 ms. SLI 28 hari NOT MEASURED. |
| NFR-R1 | RPO run-state | ≤ 1 jam | Drill library: kehilangan = 500 record setelah backup (bagian 6.2). RPO operasional NOT MEASURED, karena jadwal backup belum ada. |
| NFR-R2 | RTO run-state | ≤ 4 jam | Komponen library 19 ms untuk 2.000 record (bagian 6.2). RTO operasional NOT MEASURED. |
| NFR-R3 | Restore drill | Sekali per bulan kalender, data disposable | Dijalankan sekali sebagai drill library (bagian 6.2). Jadwal bulanan belum ada. Task `high_chore-qualify-nfr-on-target-deployment-profile` untuk target. |
| NFR-D1 | Retensi run-log dan evidence | 30 hari | Kebijakan, bukan metrik runtime. Delegated, belum diimplementasi. |

Angka turunan:

- Jendela 28 hari = 28 × 1.440 = 40.320 menit.
- Anggaran downtime untuk 99,9% = 0,1% × 40.320 = 40,32 menit (sekitar 40 menit 19 detik). Dengan probe 1 per menit, paling banyak 40 probe gagal dari 40.320.
- SLI latensi berbasis hitungan: request baca "baik" bila latensinya < 200 ms. Anggaran error latensi = 5% request. NFR-L1 dan NFR-L2 dilaporkan terpisah.

## 3. Protokol pengukuran dan perintah yang dipakai

Semua perintah dijalankan dari root checkout ini. Database uji berada di folder sementara, bukan di repo.

### 3.1 Server uji

```bash
cargo build -p plaesy --locked
# Binary debug dari cargo ini memakai profil dev yang dioptimasi ("optimized + debuginfo").
"$PLAESY_BIN" server --db /tmp/nfr-bench/seed.sqlite --bind 127.0.0.1:8790
```

Endpoint yang diukur: `GET /v1/documents/{kind}/{id}`. Dokumen uji dibuat dengan `PUT` untuk `doc-001` sampai `doc-100` pada kind `bench`. Server ini tidak punya auth (`AUTH_ENABLED = false` di `interface/cli/src/cli/server.rs`) dan hanya listen di loopback.

### 3.2 Probe latensi

Skrip: `scripts/nfr/read_latency.py` (stdlib Python, keep-alive, satu request aktif per pengguna virtual). Persentil memakai nearest-rank: sampel ke-`ceil(p × N)` dari hasil terurut. Skrip keluar dengan status 1 bila ada respons non-200.

```bash
python scripts/nfr/read_latency.py --users 1 --requests 1000 --warmup 100 --runs 3 --label warm
python scripts/nfr/read_latency.py --users 3 --requests 1000 --warmup 100 --runs 3 --label warm
python scripts/nfr/read_latency.py --users 5 --requests 1000 --warmup 100 --runs 3 --label warm
# Cold: restart server, lalu satu run tanpa warm-up. Diulang tiga kali.
python scripts/nfr/read_latency.py --users 1 --requests 200 --warmup 0 --runs 1 --label cold
```

Latensi diukur di sisi klien (`time.perf_counter`), termasuk overhead Python dan socket.

### 3.3 Restore drill library

```bash
cargo test -p plaesy-adapter-runstore --locked restore_drill -- --nocapture
```

Tes `restore_drill_keeps_every_backed_up_record` (`crates/plaesy/adapter/runstore/src/restore_drill_test.rs`) berjalan di folder sementara: 2.000 record ter-backup, 500 record setelah backup, torn tail di sumber, lalu restore dari backup. Assertion memastikan semua record ter-backup pulih identik dan record setelah backup tidak ada di hasil restore. Waktu dicetak ke stderr dan tidak dijadikan ambang.

### 3.4 Availability

Belum dijalankan. Protokol ada di task `high_chore-measure-control-plane-availability-over-28-days`.

## 4. Workload sintetis dan deviasinya

Cohort delegated: 3–5 orang dengan satu operator utama. Workload sintetis mensimulasikan cohort itu, bukan pengguna nyata.

| Parameter | Protokol awal | Yang dijalankan | Alasan |
| --- | --- | --- | --- |
| Pengguna virtual | 3 dan 5 | 1, 3, dan 5 | Tambahan 1 sebagai baseline. |
| Konkurensi | 1 request aktif per pengguna | Sama | — |
| Jenis request | 80% baca run-state, 20% daftar | 100% baca dokumen | Belum ada endpoint baca run-state di server HTTP ini. |
| Durasi per run | 30 menit | Sekitar 1–2 detik (1.000 request per pengguna) | Deviasi. Durasi 30 menit belum dijalankan. Sampel dan run dicatat, dan variasi antar-run dilaporkan. |
| Jumlah run | ≥ 3 warm, ≥ 3 cold | 3 warm per beban, 3 cold | Sesuai. |
| Data | Disposable, sintetis | 100 dokumen, sintetis, tanpa kredensial | Sesuai. |
| Efek samping eksternal | Tidak ada | Tidak ada | Sesuai. |

Batasan: beban 1–5 pengguna dengan konkurensi 1 sangat ringan. Hasilnya tidak bisa diekstrapolasi ke beban produksi. Run 1–2 detik tidak menangkap degradasi yang muncul setelah lama berjalan.

## 5. Baseline host pengembangan

Diamati pada 2026-12-01 pukul 21:15 (UTC+07:00). Ini host pengembangan, bukan target deployment.

| Item | Nilai yang diamati | Sumber perintah |
| --- | --- | --- |
| OS | Windows 10.0.26300.9974 (Windows 11 Home) | `cmd /c ver` |
| CPU | AMD Ryzen 7 5700U with Radeon Graphics, 16 logical processor | `Get-CimInstance Win32_Processor` |
| RAM terpasang | 23,33 GB | `Get-CimInstance Win32_ComputerSystem` |
| Disk C kosong | 23,4 GB (pada pengukuran awal) | `Get-PSDrive C` |
| rustc | 1.99.1 (58cf8f9c3, 2026-10-13) | `rustc -V` |
| cargo | 1.99.1 (5f94df478, 2026-08-27) | `cargo -V` |
| Python | 3.14.10 | `python --version` |
| Binary yang diuji | Build debug dari checkout ini (`cargo build -p plaesy --locked`) | Bukan `plaesy.exe` terpasang, yang bisa tertinggal dari source. |

Yang belum diukur:

- beban CPU, memori, dan I/O selama workload: `NOT MEASURED`;
- kapasitas maksimum sebelum latensi melewati 200 ms: `UNKNOWN`;
- target deployment, provider, dan profil hardware: `UNKNOWN`. Ditangani task `high_chore-establish-local-hardware-capacity-baseline` dan `high_chore-qualify-nfr-on-target-deployment-profile`.

## 6. Hasil yang diamati (mesin pengembangan)

Hasil di bawah diukur pada host di bagian 5, server uji di bagian 3.1, dan perintah di bagian 3. Semuanya di loopback, dengan data sintetis. Ini bukan hasil target.

### 6.1 Latensi baca dokumen

Warm: 100 request pemanasan per pengguna, lalu 1.000 request per pengguna per run, 3 run.

| Pengguna | p50 (rentang) | p95 per run | p95 (min–max) | p99 (rentang) | Throughput (rentang) | non-200 |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | 1,22–1,38 ms | 2,08; 1,76; 1,65 ms | 1,65–2,08 ms | 1,88–2,54 ms | 624–749 rps | 0 |
| 3 | 0,87–0,96 ms | 1,61; 1,52; 1,44 ms | 1,44–1,61 ms | 1,74–2,10 ms | 2.601–2.848 rps | 0 |
| 5 | 1,27–1,30 ms | 2,18; 2,26; 2,35 ms | 2,18–2,35 ms | 2,71–2,97 ms | 3.196–3.336 rps | 0 |

Cold: proses server baru di setiap run, 200 request pertama tanpa pemanasan, 1 pengguna, 3 run. Cache file OS masih hangat.

| Run | p50 | p95 | p99 | max | non-200 |
| --- | --- | --- | --- | --- | --- |
| 1 | 0,69 ms | 1,17 ms | 1,84 ms | 29,59 ms | 0 |
| 2 | 0,72 ms | 1,18 ms | 1,30 ms | 9,92 ms | 0 |
| 3 | 0,56 ms | 0,98 ms | 1,09 ms | 26,49 ms | 0 |

Variasi: p95 warm antar-run 1,44–2,35 ms di semua beban. Pada cold, max 9,9–29,6 ms berasal dari request pertama proses baru, sedangkan p95 tetap di bawah 1,2 ms. Total 27.600 sampel terekam (warm 3.000 + 9.000 + 15.000 untuk 1, 3, dan 5 pengguna, cold 600), semuanya status 200.

### 6.2 Restore drill library dan RPO/RTO komponen

Satu kali run `restore_drill_keeps_every_backed_up_record` pada `RunLog` (adapter runstore), folder sementara:

| Item | Nilai |
| --- | --- |
| Record ter-backup | 2.000 (168.000 byte di backup) |
| Record setelah backup | 500 (tidak ada di hasil restore, sesuai desain) |
| Torn tail di sumber | Dilaporkan, bukan record |
| Append 2.000 record (dengan sync per append) | 10.531 ms (≈5,3 ms per record) |
| Salin backup | 3,84 ms |
| Append 500 record setelah backup | 2.534 ms |
| Salin backup ke lokasi restore | 1,54 ms |
| Recover hasil restore | 17,43 ms |
| Hasil assertion | Lulus: 2.000 record identik, tidak ada record setelah backup, torn tail terdeteksi |

Interpretasi:

- RPO: jendela kehilangan data sama dengan jarak antara backup dan titik gagal. Di drill ini 500 record, sekitar 2,5 detik tulis di host ini. RPO operasional ditentukan oleh jadwal backup yang belum ada, jadi `NOT MEASURED`.
- RTO: komponen library (salin + recover) 19 ms untuk 2.000 record. Ini tidak mencakup langkah operator, DNS, atau infrastruktur, jadi bukan RTO operasional.
- Biaya tulis: sync per append kira-kira 5 ms di host ini. Ini membatasi throughput tulis run-state, tetapi bukan threshold NFR yang didefinisikan.

## 7. Batasan

- Hasil bagian 6 hanya berlaku untuk mesin pengembangan, data sintetis, dan loopback. Tidak ada klaim SLO terpenuhi di target.
- Threshold adalah target delegasi, bukan hasil.
- Ketersediaan 28 hari belum diukur. Tidak ada klaim untuk NFR-A1.
- Probe latensi mengukur baca dokumen, bukan baca run-state. Endpoint run-state over HTTP belum ada di server ini.
- Durasi run pendek (1–2 detik), jauh di bawah 30 menit dari protokol awal.
- Restore drill library belum menguji storage, jadwal backup, atau runbook operator. Itu lingkup `high_chore-verify-install-backup-restore-and-rollback-lifecycle`.
- Spec induk merujuk `.plaesy/spec/first-replacement-vertical-slice/spec.md`. File itu tidak ada; yang ada `README.md` dan `threat-model.md`.
- Dokumen proposal lama tidak tersedia di repo.

## 8. Checklist kriteria penerimaan task

| Kriteria | Status |
| --- | --- |
| Jendela dan penyebut ketersediaan dicatat | Terpenuhi (bagian 2 dan 3.4). Pengukuran 99,9% dipindah ke `high_chore-measure-control-plane-availability-over-28-days`. |
| Latensi p95 dengan workload, jumlah sampel, dan perintah yang dapat diulang | Terpenuhi untuk mesin pengembangan (bagian 3.2, 4, 6.1). Target dipindah ke `high_chore-qualify-nfr-on-target-deployment-profile`. |
| RPO ≤ 1 jam, RTO ≤ 4 jam, dan prosedur restore drill pada data disposable | Terbuka. Drill library lulus (bagian 3.3, 6.2). RPO dan RTO operasional serta cadence bulanan belum diukur dan dipindah ke `high_chore-qualify-nfr-on-target-deployment-profile`. |
| Baseline mencatat host, perangkat lunak, warm/cold, sampel, variasi, dan perintah | Terpenuhi untuk mesin pengembangan (bagian 5 dan 6.1). |
| Akselerator, performa, atau kapasitas yang tidak diukur ditandai UNKNOWN | Terpenuhi (bagian 5 dan 7). |
| Pilihan delegasi ditandai revocable dan ditautkan ke log keputusan | Terpenuhi (bagian 1 dan 2). |

Status task: kriteria RPO/RTO operasional masih terbuka, jadi task ini tetap di `review` dan belum `done`. `done` hanya lewat `tasks complete` oleh reviewer.

## Tautan

- Keputusan delegasi: `.plaesy/decisions.md` (bagian "Delegated decisions (2026-11-19, revocable by the owner)").
- Spec induk: [README.md](README.md).
- Probe: `scripts/nfr/read_latency.py`. Drill: `crates/plaesy/adapter/runstore/src/restore_drill_test.rs`.
- Task lanjutan (backlog): `high_chore-measure-control-plane-availability-over-28-days` (ketersediaan 99,9% selama 28 hari), `high_chore-qualify-nfr-on-target-deployment-profile` (RPO/RTO operasional, restore drill bulanan, dan latensi di target).
- Task terkait (backlog): `high_chore-verify-install-backup-restore-and-rollback-lifecycle`, `high_chore-establish-local-hardware-capacity-baseline`.
