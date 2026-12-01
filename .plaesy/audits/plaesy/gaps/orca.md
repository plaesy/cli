# Orca: gap analysis

- **Revisi upstream:** `65c84d41101e2e6255f64155985de873fc81c902`.
- **Ledger:** [README](../../orca/README.md), tanpa tabel leaf.
- **Baris:** 451. belum 437, sebagian 14. Tidak ada `ada`.
- **Disposisi:** orkestrasi agen, worktree, git, agen, konfigurasi, CLI, remote, tugas, otomasi, notifikasi, dan penggunaan dalam domain. Editor, browser, mobile, UI, computer use, dan emulator luar.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| ORC-356 | `task-create` dan `task-update`, termasuk blocked | `support/tasks/src/tasks/mod.rs` | |
| ORC-360 | `check` mengambil mail FIFO, `--peek` tidak mengonsumsi | `adapter/relay/src/relay.rs` | |
| ORC-361 | `send` ke dispatch, run, atau grup | `adapter/relay/src/relay.rs` | Alamat grup tidak ditemukan di `relay.rs` |
| ORC-368 | `worker-stop` membekukan dispatch | `domain/workflow/src/task_run/mod.rs` | Kontrol worker belum dicek |
| ORC-373 | `gate-create` dan `gate-resolve` | `domain/workflow/src/policy/mod.rs` | |
| ORC-443 | Pesan durable sampai di-ack | `adapter/relay/src/relay.rs` | |
| ORC-444 | Setiap pesan dikirim sekali | `adapter/relay/src/relay.rs` | |
| ORC-445 | Transisi status dispatch yang tervalidasi | `domain/workflow/src/task_run/mod.rs` | |
| ORC-446 | Klaim tugas eksklusif | `support/tasks/src/tasks/claim.rs`, `claim_test.rs` | |
| ORC-447 | Persetujuan per ID tindakan | `domain/workflow/src/policy/approvals.rs`, `approvals_test.rs` | Terhubung lewat `plaesy approvals` |
| ORC-448 | Automation berulang | `adapter/memory/src/schedule/mod.rs` | Jadwal memori, bukan automation agen |
| ORC-449 | Pemakaian token per provider | `support/loop/src/delegate/usage.rs` (anggaran harian di `:210,228`), `usage_test.rs` | Agregasi per periode lain belum dicek |
| ORC-450 | `--json` ke stdout | `interface/cli/src/cli/reach.rs` | Cakupan `--json` per perintah belum dicek |
| ORC-451 | Notifikasi dalam daftar berkapasitas tetap | `interface/client/src/state/notifications.rs` | **Tanpa tes** (catatan agent-orchestrator); bukti `notify_test.rs` mungkin lebih tepat |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| git | 51 | dalam, parsial | `support/common/src/common/git.rs` |
| agen | 43 | dalam | |
| orkestrasi worktree | 28 | dalam, parsial | `chat_subagent.rs:22` |
| editor | 28 | luar | |
| konfigurasi | 27 | dalam | |
| terminal | 24 | dalam, parsial | `adapter/pty` |
| remote | 24 | dalam, parsial | `interface/cli/src/cli/remote.rs` |
| orkestrasi agen | 24 | dalam, parsial | `adapter/relay`, `task_run`, `policy` |
| browser | 24 | luar | |
| CLI | 21 | dalam | |
| UI | 17 | luar | |
| tugas eksternal | 15 | dalam | Tidak ada integrasi tracker eksternal |
| mobile | 15 | luar | |
| plugin | 11 | dalam, parsial | `support/plugins`, `plugin/sdk` |
| publikasi | 9 | | |
| otomasi | 9 | dalam, parsial | `automation.rs` |
| notifikasi | 9 | dalam, parsial | `notify.rs` |
| akun | 9 | dalam | `domain/identity` (library) |
| penggunaan | 8 | dalam, parsial | `runtime/usage.rs`, `support/loop/src/delegate/usage.rs` |
| navigasi | 8 | luar | |
| instalasi | 8 | dalam, parsial | `installer.rs` |
| computer use | 8 | luar | |
| telemetri | 6 | dalam, parsial | `telemetry.rs` |
| sesi | 6 | dalam, parsial | `sessions.rs` |
| emulator | 3 | luar | |
| pencarian | 2 | dalam, parsial | `adapter/memory/src/search` |

## Diskrepansi

- **ORC-451:** bukti tanpa tes. Keputusan pemilik: pertahankan `sebagian` dengan bukti `notify_test.rs`, atau turunkan ke `belum`.
- **Kategori "publikasi" dan "akun":** belum dirinci per baris. Tidak dianalisis lebih dalam.
