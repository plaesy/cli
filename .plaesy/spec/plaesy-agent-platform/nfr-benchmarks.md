# NFR dan threshold benchmark: plaesy-agent-platform

Status: draft, bukti pengembangan saja. Dokumen ini mendefinisikan NFR yang dapat diukur dan protokol pengukurannya. Hasil yang diamati hanya dicantumkan jika benar-benar diukur; sisanya berstatus `NOT MEASURED` atau `UNKNOWN`.

Task: `high_chore-define-measurable-workflow-nfrs-and-benchmark-thresholds`.
Spec induk: [README.md](README.md) (requirement R3, R10, R11, R13).

## 1. Sumber dan status delegasi

Task merujuk ke `docs/platform/decisions.md`, tetapi file itu tidak ada lagi di repo. Dihapus dalam commit `2b7be9d6` (`wip progress`) dan dipindahkan ke `.plaesy/decisions.md`. Sumber threshold yang dipakai di sini:

- Bagian "Delegated decisions (2026-11-19, revocable by the owner)", butir 5 (NFR thresholds) dan butir 2 (success outcome).
- Tabel "Owner decision status", baris control-plane availability, read latency, dan run-state recovery.
- Dokumen proposal yang dirujuk keputusan itu (`docs/platform/proposed-defaults-2026-11-19.md`) juga tidak ada di repo. Tidak dipakai sebagai sumber.

Semua threshold di bawah berstatus **Delegated, revocable**. Ini bukan persetujuan pemilik, dan pemilik dapat mengubahnya kapan saja. Keputusan `Owner revokes or changes NFR` membuka kembali pekerjaan terkait.

## 2. Threshold yang diukur

| ID | Metrik | Threshold (delegated, revocable) | Jendela dan penyebut | Status hasil |
| --- | --- | --- | --- | --- |
| NFR-A1 | Ketersediaan control plane | ≥ 99,9% | 28 hari, penyebut = 40.320 jendela probe 1 menit | NOT MEASURED |
| NFR-L1 | Latensi baca | p95 < 200 ms | Per run benchmark, penyebut = jumlah request baca sukses dan gagal dalam run | NOT MEASURED |
| NFR-L2 | SLI berbasis hitungan ambang (untuk error budget latensi) | ≥ 95% request baca < 200 ms | Penyebut = semua request baca dalam jendela 28 hari | NOT MEASURED |
| NFR-R1 | RPO run-state | ≤ 1 jam | Selisip waktu commit durable terakhir dan titik pemulihan | NOT MEASURED |
| NFR-R2 | RTO run-state | ≤ 4 jam | Dari kegagalan yang dideklarasikan sampai state pulih terverifikasi | NOT MEASURED |
| NFR-R3 | Restore drill | Sekali per bulan kalender, pada data disposable | Catatan tanggal, durasi, dan hasil pembandingan checksum | NOT MEASURED |
| NFR-D1 | Retensi run-log dan evidence | 30 hari | Kebijakan retensi, bukan metrik runtime | Delegated, belum diimplementasi |

Angka turunan:

- Jendela 28 hari = 28 × 1.440 = 40.320 menit.
- Anggaran downtime untuk 99,9% = 0,1% × 40.320 = 40,32 menit (sekitar 40 menit 19 detik). Dengan probe 1 per menit, paling banyak 40 probe gagal dari 40.320.
- SLI latensi berbasis hitungan: request baca "baik" bila latensinya < 200 ms. Anggaran error latensi = 5% request. p95 < 200 ms dan NFL-L2 harus lulus bersamaan; keduanya dilaporkan, tidak saling menggantikan.

## 3. Definisi dan protokol pengukuran

### NFR-A1 availability

- Probe: satu request health ke endpoint control plane setiap 60 detik selama 28 hari, dari host yang sama dengan operator. Endpoint health belum dipilih; `UNKNOWN` sampai spec interface control plane ditetapkan.
- Probe sukses = status 2xx dalam timeout 5 detik.
- Jendela dihitung per kalender UTC atau per 28 hari bergulir, dan jenisnya dicatat di laporan.
- Probe yang gagal karena jaringan operator juga dihitung sebagai downtime. Dari sisi klien ini tidak bisa dibedakan dari downtime server, sehingga dicatat sebagai batas pengukuran.

### NFR-L1 / NFR-L2 latensi baca

- Gunakan workload sintetis (bagian 4) dengan data disposable. Jangan memakai data produksi.
- Ukur dari klien yang sama, dengan waktu wall-clock per request.
- Dua kondisi, dilaporkan terpisah:
  - warm: setelah pemanasan 100 request, tanpa restart proses;
  - cold: setelah restart proses server, request pertama dicatat.
- Minimal 3 run warm, masing-masing ≥ 1.000 sampel. Run cold minimal 3 kali.
- Persentil dihitung dengan mengurutkan sampel dan mengambil nilai pada indeks `ceil(0,95 × N)`.
- Laporkan p50, p95, p99, min, max, dan rentang p95 antar-run.

Template perintah (BELUM DIJALANKAN; endpoint dan token diisi saat eksekusi):

```bash
# Git Bash. $BASE_URL dan $READ_PATH diisi saat eksekusi, bukan ditulis di repo.
N=1000
for i in $(seq 1 $N); do
  curl -s -o /dev/null -w '%{http_code} %{time_total}\n' "$BASE_URL$READ_PATH"
done > samples-run1.txt
awk '$1 ~ /^2/ {print $2*1000}' samples-run1.txt | sort -n > latencies-ms.txt
idx=$(awk -v n=$(wc -l < latencies-ms.txt) 'BEGIN{printf "%d", int(0.95*n+0.999)}')
sed -n "${idx}p" latencies-ms.txt   # p95 dalam ms
```

Catatan: skrip di atas menghitung p95 hanya dari request 2xx. Request gagal dihitung terpisah sebagai bagian dari NFR-L2 dan ketersediaan.

### NFR-R1 / NFR-R2 RPO dan RTO

- RPO diukur sebagai selisih waktu antara commit durable terakhir yang diketahui klien dan titik pemulihan setelah restore. Harus ≤ 1 jam.
- RTO diukur dari timestamp deklarasi kegagalan sampai health dan pemeriksaan data (jumlah run dan checksum) lulus. Harus ≤ 4 jam.
- Prosedurnya dijalankan pada data disposable. Ini bukan bukti kesiapan target deployment. Kualifikasi target-profile dipisah dan belum dimulai.
- Prosedur restore dan rollback dilaksanakan oleh task `high_chore-verify-install-backup-restore-and-rollback-lifecycle` (backlog). NFR-R1 dan NFR-R2 bergantung pada task itu.

### NFR-R3 restore drill

- Sekali per bulan kalender: restore backup terakhir ke instance disposable, bandingkan checksum state run, catat durasi dan hasil.
- Drill pertama belum dijadwalkan. Tanggal drill pertama `UNKNOWN`.

## 4. Workload sintetis untuk 3–5 pengguna

Cohort delegated: 3–5 orang yang sudah menjalankan agent workflow pada proyek yang sama, dengan satu operator utama. Workload ini mensimulasikan cohort tersebut, bukan pengguna nyata.

| Parameter | Nilai |
| --- | --- |
| Pengguna virtual | 3 (dasar) dan 5 (beban puncak) |
| Konkurensi | 1 request baca aktif per pengguna virtual |
| Jenis request | 80% baca run-state, 20% baca daftar task/run |
| Ukuran data | disposable, sintetis, tanpa data produksi dan tanpa kredensial nyata |
| Efek samping eksternal | Tidak ada: tidak ada panggilan model, relay, atau integrasi pihak ketiga |
| Durasi per run | 30 menit warm |
| Jumlah run | ≥ 3 warm, ≥ 3 cold |
| Dataset uji | `UNKNOWN` sampai data sintetis dibuat |

Batasan: beban 3–5 pengguna dengan konkurensi 1 adalah beban sangat ringan. Hasilnya tidak bisa diekstrapolasi ke beban produksi.

## 5. Baseline kapasitas host pengembangan

Diamati pada 2026-12-01 pukul 21:15 (UTC+07:00). Ini host pengembangan, bukan target deployment. Data dikumpulkan dengan perintah berikut:

| Item | Nilai yang diamati | Sumber perintah |
| --- | --- | --- |
| OS | Windows 10.0.26300.9974 (Windows 11 Home) | `cmd /c ver` |
| CPU | AMD Ryzen 7 5700U with Radeon Graphics, 16 logical processor | `Get-CimInstance Win32_Processor` |
| RAM terpasang | 23,33 GB | `Get-CimInstance Win32_ComputerSystem` |
| Disk C kosong | 23,4 GB | `Get-PSDrive C` |
| rustc | 1.99.1 (58cf8f9c3, 2026-10-13) | `rustc -V` |
| cargo | 1.99.1 (5f94df478, 2026-08-27) | `cargo -V` |
| plaesy terpasang | 0.0.1 (`%LOCALAPPDATA%\Plaesy\bin\plaesy.exe`) | `plaesy.exe --version`; bisa tertinggal dari source |

Yang belum diukur:

- warm/cold run, sampel, dan variasi: `NOT MEASURED`;
- beban CPU, memori, dan I/O selama workload: `NOT MEASURED`;
- kapasitas maksimum sebelum latensi melewati 200 ms: `UNKNOWN`;
- target deployment, provider, dan profil hardware: `UNKNOWN`. Belum ada keputusan profil target di `.plaesy/decisions.md`; pengukuran ditangani task `high_chore-establish-local-hardware-capacity-baseline` (backlog).

## 6. Batasan

- Tidak ada angka latensi, ketersediaan, RPO, atau RTO yang diamati dalam dokumen ini. Semua `NOT MEASURED`.
- Threshold adalah target delegasi, bukan hasil. Tidak ada klaim bahwa SLO terpenuhi.
- Host pengembangan tidak dipakai untuk menyimpulkan kapasitas produksi.
- Spec induk merujuk `.plaesy/spec/first-replacement-vertical-slice/spec.md`. File itu tidak ada; yang ada `README.md` dan `threat-model.md`. Spec "approved first-slice" belum tersedia untuk ditautkan.
- Endpoint control plane, endpoint baca, dan data uji belum ditetapkan.
- Kualifikasi target deployment belum dimulai.

## 7. Checklist kriteria penerimaan task

| Kriteria | Status |
| --- | --- |
| Jendela dan penyebut ketersediaan dicatat | Terpenuhi di bagian 2 dan 3 (definisi). Bukan hasil. |
| Latensi p95 dengan workload, jumlah sampel, dan perintah yang dapat diulang | Protokol dan template ada; belum dijalankan. Belum terpenuhi. |
| RPO ≤ 1 jam, RTO ≤ 4 jam, dan prosedur restore drill pada data disposable | Protokol ada; belum dijalankan. Belum terpenuhi. |
| Baseline mencatat host, perangkat lunak, warm/cold, sampel, variasi, dan perintah | Host dan perangkat lunak terpenuhi. Warm/cold dan sampel belum. Belum terpenuhi seluruhnya. |
| Akselerator, performa, atau kapasitas yang tidak diukur ditandai UNKNOWN | Terpenuhi (bagian 5 dan 6). |
| Pilihan delegasi ditandai revocable dan ditautkan ke log keputusan | Terpenuhi (bagian 1 dan 2). Link ke `.plaesy/decisions.md`. |

## Tautan

- Keputusan delegasi: `.plaesy/decisions.md` (bagian "Delegated decisions (2026-11-19, revocable by the owner)").
- Spec induk: [README.md](README.md).
- Task terkait (backlog): `high_chore-verify-install-backup-restore-and-rollback-lifecycle`, `high_chore-establish-local-hardware-capacity-baseline`.
