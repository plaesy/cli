# Herald OS: gap analysis

- **Revisi upstream:** `d8733e9393c7186e5e8c843ea4abc97d9173ee45`.
- **Ledger:** [README](../../herald-os/README.md), tanpa tabel leaf.
- **Baris:** 402. belum 394, sebagian 8. Tidak ada `ada`.
- **Disposisi:** sebagian besar luar domain. Herald OS adalah asisten desktop konsumen (Office, Pet, Kanvas, Kalkulator, Suara, Layar, Tema, Jendela, Mac, Studio, Dikte). Kategori dalam domain: izin, otomasi, keamanan, kunci, CLI, memori, Hermes, instalasi, pembaruan, notifikasi, penggunaan, dan terminal.

## Sebagian terverifikasi

Bukti dari bagian "Catatan status plaesy" di [inventori](../../herald-os/features/README.md).

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| HLD-042 | Kartu persetujuan Allow once, Allow this session, Always allow | `domain/workflow/src/policy/` (`policy_test.rs`, `approvals_test.rs`) | Tidak ada UI kartu. `plaesy approvals` terhubung, tanpa kartu |
| HLD-054 | Penyedia model dan API key di pengaturan | `adapter/model-anthropic-tools`, `model-openai-tools`, `model-ollama` (satu tes per adaptor) | Tanpa UI pengaturan |
| HLD-197 | Memori ditambah dengan "remember that ..." | `adapter/memory/` (tes `remember`) | Catatan Markdown di vault, bukan `MEMORY.md` dan `USER.md` |
| HLD-199 | Pencarian memori | `adapter/memory/` (tes `search`) | Tanpa filter Preferences, Projects, People, Knowledge |
| HLD-201 | Hapus memori dengan konfirmasi | `adapter/memory/` (tes `forget`) | |
| HLD-202 | Memori sebagai berkas teks biasa | `adapter/memory/` | Lokasi dan format berbeda |
| HLD-205 | Automasi berjadwal dari frasa | `adapter/memory/src/schedule/` (job memori dari konfigurasi) | Plaesy tidak menjalankan instruksi agen terjadwal |
| HLD-233 | Log audit setiap tindakan | `domain/identity/src/authz/` (`AuditEvent`, `AuditLog`, ekspor JSON-lines, `authz_test.rs`, `export_test.rs`) | Hanya library (tanpa pemanggil). Mencatat keputusan izin, bukan tingkat izin Herald |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Catatan |
|---|---:|---|---|
| Office | 47 | luar | |
| Pet | 24 | luar | |
| Kanvas | 24 | luar | |
| Kalkulator | 20 | luar | |
| Alat sistem | 19 | luar | |
| Suara | 18 | luar, parsial | `interface/cli/src/cli/voice.rs` (parse saja, tanpa audio) |
| Desktop | 18 | luar | |
| Pembaruan | 16 | dalam, parsial | `update.rs`, `installer.rs` |
| Layar | 16 | luar | |
| Izin | 16 | dalam, parsial | `approvals` (CLI), tanpa kartu |
| Instalasi | 16 | dalam, parsial | `installer.rs` |
| Otomasi | 15 | dalam, parsial | `automation.rs` |
| Keamanan | 14 | dalam, parsial | `policy`, `secrets` |
| Tema | 11 | luar | |
| Jendela | 11 | luar | |
| Aplikasi | 11 | luar | |
| CLI | 10 | dalam | |
| Mac | 9 | luar | |
| Hermes | 9 | dalam, parsial | Lihat [hermes-agent](hermes-agent.md) |
| Misi | 7 | | Tidak ada kode misi di `crates/` (catatan inventori: HLD-190, 191) |
| Kunci | 7 | dalam, parsial | `domain/identity/src/secrets` |
| Dikte | 6 | luar | |
| Terminal | 5 | dalam, parsial | `adapter/pty` |
| Studio | 5 | luar | |
| Pengingat | 5 | luar | |
| Penggunaan | 5 | dalam, parsial | `runtime/usage.rs` |
| Notifikasi | 5 | dalam, parsial | `notify.rs` |
| Memori | 4 | dalam, parsial | `adapter/memory` |
| Crash | 4 | luar | |
| Clipboard, Widget, Overview, Koneksi, Sistem, Privasi, Aksesibilitas, Linux | 12 | luar | |

## Diskrepansi

- **Catatan "belum terhubung":** bukti `policy` dan `authz` di catatan menyebut keduanya belum terhubung ke binary. `approvals` terhubung lewat CLI. Kalimat di catatan perlu diperbarui.
