# Hermes Agent: gap analysis

- **Revisi upstream:** `40d1e95f37e409f9f618f32c170661c66b86a4f4`.
- **Ledger:** [README](../../hermes-agent/README.md), tanpa tabel leaf.
- **Baris:** 608. belum 578, sebagian 30. Tidak ada `ada`.
- **Disposisi:** sebagian besar kategori dalam domain (slash-command, tool, skill, CLI, otomasi, keamanan, konfigurasi, integrasi, memori, agen, plugin, model, gateway, sesi). UI dan platform pesan luar atau parsial.

## Sebagian terverifikasi

Semua bukti di bawah ini dari bagian "Bukti status plaesy (baris `sebagian`)" di [inventori](../../hermes-agent/features/README.md).

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| HRM-041 | Tool `memory` menyimpan memori | `adapter/memory/src/mcp/mod.rs`, `mcp_test.rs` | Hanya catatan baru; tidak ada MEMORY.md atau USER.md di prompt |
| HRM-100 | `/resume` untuk sesi bernama | `interface/cli/src/cli/chat.rs`, `chat_history.rs`, `chat_history_test.rs` | Tidak ada nama dari pengguna; tidak ada pemilih interaktif (HRM-101 belum) |
| HRM-192 | `hermes -z` satu prompt non-interaktif | `interface/cli/src/cli/delegate.rs` | Tidak ada tool dan sesi |
| HRM-196, HRM-320 | Provider cadangan | `support/loop/src/delegate/providers.rs:50` (`fallback_models`), `providers_test.rs` | Rantai dipilih lewat konfigurasi; tidak ada perintah `hermes fallback` |
| HRM-218, HRM-428, HRM-429 | Papan tugas | `support/tasks/src/tasks/mod.rs`, `claim_test.rs`, `contracts_test.rs`, `check_test.rs`; `interface/cli/src/cli/tasks.rs` | Berbasis folder; tidak ada dispatcher, worker, atau dependensi yang menahan task |
| HRM-241, HRM-399 | ACP stdio | `interface/acp/src/lib.rs`, `acp_test.rs`; `interface/cli/src/cli/acp.rs` | `mcpServers` hanya divalidasi tipenya (HRM-400 belum) |
| HRM-243, HRM-395 | Server MCP | `interface/mcp/src/lib.rs`, `mcp_test.rs` | Empat tool dokumen, bukan tool percakapan |
| HRM-260, HRM-261, HRM-477, HRM-478, HRM-601 | Install, update, uninstall | `support/common/src/installer.rs`, `installer_test.rs`, `installer/path_cleanup.rs`, `plaesy/tests/install_e2e.rs` | Tidak ada update dari rilis |
| HRM-267 | Pindai memori terhadap kredensial | `adapter/memory/src/hygiene/secrets.rs`, `hygiene_test.rs` | Hanya pola kredensial; tidak ada pola injeksi dan eksfiltrasi |
| HRM-325, HRM-326, HRM-327, HRM-473 | Adaptor OpenAI-compatible, Anthropic, Ollama | `adapter/model-openai-tools/src/lib.rs`, `openai_test.rs`; `adapter/model-anthropic-tools/src/anthropic_test.rs`; `adapter/model-ollama/src/ollama_test.rs` | llama.cpp dan LM Studio tanpa adaptor |
| HRM-364 | Loop berhenti pada kondisi atau batas | `support/loop/src/loop_run/completion_test.rs`, `driver_test.rs`, `stophook_test.rs`; `interface/cli/src/cli/loop_cmd.rs` | Tidak ada mode interval dan juri LLM (HRM-096 belum) |
| HRM-378 | Plugin opt-in lewat grant | `plugin/sdk/src/lib.rs:4,97`, `sdk_test.rs` | Analog daftar izin, bukan sistem plugin lengkap |
| HRM-417 | Pembuatan gambar | `support/common/src/imagegen.rs`, `imagegen_test.rs`; `interface/cli/src/cli/images.rs` | Satu backend (gpt-image-1) |
| HRM-422 | Pencarian web | `support/analysis/src/reach/adapters/social.rs`, `social_test.rs`; `interface/cli/src/cli/reach.rs` | Satu backend (Exa); bukan tool agen |
| HRM-453 | Persetujuan perintah berbahaya | `domain/workflow/src/policy/approvals.rs`, `approvals_test.rs` | Mode manual, smart, dan off belum ada (HRM-452 belum) |
| HRM-463 | Sesi tersimpan | `interface/cli/src/cli/chat_history.rs` | JSON Lines di `.plaesy/chats/`, bukan SQLite FTS5 |
| HRM-588, HRM-589 | Loop agen dengan tool call | `support/loop/src/delegate/providers.rs`, jalur tool-calling | Jalur sama dengan adaptor OpenAI-compatible |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| slash-command | 113 | dalam, parsial | `interface/cli/src/cli/chat.rs` (`/resume`, `/find`, `/subagent`); perintah lain belum dicek satu per satu |
| tool | 96 | dalam, parsial | `interface/cli/src/cli/chat_tools.rs` (termasuk `web_search` di `:475`, dan pembuatan gambar yang ditolak bila mati) |
| skill | 67 | dalam, parsial | `interface/cli/src/cli/skills.rs`: salin skill antar provider |
| CLI | 67 | dalam | Perintah `kanban` dan `fallback` tidak ada (lihat HRM-218 dan HRM-196 di atas); perintah lain belum dicek satu per satu |
| platform | 34 | dalam, parsial | `interface/cli/src/cli/gateway.rs` (listener lokal satu agen); bukan platform pesan |
| otomasi | 26 | dalam, parsial | `interface/cli/src/cli/automation.rs`, `support/loop` |
| keamanan | 23 | dalam, parsial | `domain/workflow/src/policy` (dipanggil dari CLI `approvals`), `domain/identity/src/secrets`, `triage.rs` |
| konfigurasi | 22 | dalam | |
| integrasi | 22 | dalam, parsial | MCP, ACP, gateway |
| memori | 21 | dalam, parsial | `adapter/memory`; memori Hermes ada di MEMORY.md, Plaesy di vault Markdown |
| agen | 20 | dalam | |
| plugin | 18 | dalam, parsial | `support/plugins`, `plugin/sdk` (grant kapabilitas) |
| model | 18 | dalam, parsial | Tiga adaptor; `support/loop/src/delegate/providers.rs` |
| gateway | 17 | dalam, parsial | `interface/cli/src/cli/gateway.rs` |
| UI | 9 | luar | |
| sesi | 5 | dalam, parsial | `chat_history.rs` |
| pengembang | 1 | dalam | |

## Diskrepansi

- **HRM-196, HRM-320, HRM-378:** sempat dipertimbangkan turun ke `belum` karena pencarian kata "fallback" dan "allowlist" tidak menemukan apa-apa. Itu keliru: kodenya memakai kata "rantai" dan "grant". Tetap `sebagian`.
- **Catatan "belum terhubung":** AGENTS.md menyebut `policy` belum terhubung. `approvals.rs` terhubung lewat CLI, jadi HRM-453 sudah berbeda dari catatan itu.
