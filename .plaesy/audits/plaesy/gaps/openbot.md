# OpenBot: gap analysis

- **Revisi upstream:** `0f1737857e878a8f46c5a5bce2fdd1e80f5eefe5`.
- **Ledger:** tidak ada. Analisis hanya dari [inventori](../../openbot/features/README.md).
- **Baris:** 270. belum 260, sebagian 10. Tidak ada `ada`.
- **Disposisi:** provider, rutin, skill, server, automasi, webhook, antrean, alur kerja, agen, memori, dan keamanan dalam domain. Browser, mobile, computer use, remote desktop, tampilan, penagihan, dan lokalisasi luar.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| OBT-036 | Antrean FIFO per agen | `adapter/relay/src/relay.rs` | |
| OBT-037 | Pesan antrean bertahan setelah restart | `adapter/relay/src/relay.rs` (SQLite) | |
| OBT-039 | Pesan agen ke agen dari kotak masuk | `adapter/relay/src/relay.rs` (`send`, `inbox`) | |
| OBT-040 | Kunci idempotensi `--id` | `adapter/relay/src/relay.rs:93-94,220` (`IdempotencyConflict`) | Kunci dengan isi berbeda ditolak |
| OBT-044 | Pembatalan pesan atau run yang diantrekan | `domain/workflow/src/task_run/mod.rs` | |
| OBT-045 | Status run dari status antrean | (tidak dipetakan ke path di sini; lihat catatan inventori) | |
| OBT-095 | Endpoint kustom OpenAI-compatible dengan API key | `adapter/model-openai-tools/src/openai_test.rs` | |
| OBT-097 | Ollama dengan tool call dan batas putaran | `adapter/model-ollama/src/ollama_test.rs` | |
| OBT-104 | Simpan memori lewat tool `remember` | `adapter/memory/src/mcp/mcp_test.rs` | Nama tool berbeda (`memory_remember`) |
| OBT-105 | Cari memori lewat tool `search_memories` | `adapter/memory/src/mcp/mcp_test.rs` | Nama tool berbeda (`memory_search`) |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| Provider | 35 | dalam, parsial | Tiga adaptor; rantai provider (`providers.rs:50`) |
| Rutin | 16 | dalam, parsial | `automation.rs`, `support/loop` |
| Skill | 13 | dalam, parsial | `skills.rs` |
| Server | 13 | dalam, parsial | `interface/cli/src/cli/server.rs`, `remote.rs` |
| Automasi lokal | 13 | dalam, parsial | `automation.rs` |
| Webhook | 12 | dalam, parsial | Tes `chat_webhook_test.rs` di `support/common` (perlu dibaca) |
| Rilis | 12 | dalam, parsial | `update.rs`, `installer.rs` |
| Chat | 12 | dalam, parsial | `plaesy chat` |
| Browser | 12 | luar | |
| Messaging | 11 | dalam, parsial | `relay`, `notify.rs` |
| Alur kerja | 11 | dalam, parsial | `domain/workflow` |
| Agen | 10 | dalam | |
| Mobile | 9 | luar | |
| Lampiran | 9 | | |
| Antrean | 9 | dalam, parsial | `adapter/relay` |
| Instalasi | 8 | dalam, parsial | `installer.rs` |
| Computer Use | 8 | luar | |
| Akun | 7 | dalam | `domain/identity` (library); `tenancy` terhubung |
| Tampilan | 6 | luar | |
| Penagihan | 5 | luar | |
| Memori | 5 | dalam, parsial | `adapter/memory` |
| Status | 4 | dalam | |
| Remote desktop | 4 | luar | |
| Keamanan | 4 | dalam, parsial | `policy`, `secrets` |
| Channel | 4 | dalam, parsial | |
| Telemetri | 3 | dalam, parsial | `telemetry.rs` |
| Notifikasi | 2 | dalam, parsial | `notify.rs` |
| Akses dan tim | 2 | dalam | `authz` (library, tanpa pemanggil) |
| Lokalisasi | 1 | luar | |

## Diskrepansi

- **Ledger tidak ada:** tidak bisa memeriksa klaim arsitektur upstream. Perlu ledger sebelum gap bisa diperdalam.
- **OBT-104 dan OBT-105:** bukti sudah ada, tetapi nama tool berbeda. Status `sebagian` tetap, dengan catatan bahwa kontrak tool tidak sama.
