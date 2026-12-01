# DeepSeek Harness: gap analysis

- **Revisi upstream:** `39163dd30f703a79079e2d2446545cff3c453738`.
- **Ledger:** [README](../../deepseek-harness/README.md), tanpa tabel leaf.
- **Baris:** 153. belum 148, sebagian 5. Tidak ada `ada`.
- **Disposisi:** dalam domain untuk sebagian besar kategori (agen dan tool, model dan kredensial, keamanan, otomasi, integrasi, profil dan plugin, CLI, sesi). Web UI dan Desktop/SDK luar.

## Sebagian terverifikasi

| ID | Fitur (ringkas) | Bukti Plaesy | Celah yang tersisa |
|---|---|---|---|
| DSH-045 | Ulang otomatis permintaan model yang gagal | `support/loop/src/delegate/retry.rs:39` (`RetryPolicy`), `support/loop/src/delegate_test.rs` | Kebijakan `always` tanpa batas perlu dicek |
| DSH-047 | Protokol `openai-completions` untuk model dengan tool call | `adapter/model-openai-tools/src/lib.rs` | Hanya adaptor OpenAI-compatible |
| DSH-048 | Protokol `anthropic-messages` untuk model dengan tool call | `adapter/model-anthropic-tools/src/lib.rs` | |
| DSH-073 | Perintah latar belakang: output dibaca lewat `job_output`, notifikasi saat selesai | `support/loop/src/loop_run/jobs.rs` (`start`, `read_result`) | Notifikasi ke sesi belum ada |
| DSH-133 | ACP stdio: `dsh --profile acp` | `interface/cli/src/cli/acp.rs`, `interface/acp/src/acp_test.rs` | Alias `dsh` hanya terdaftar sebagai harness (`support/common/src/harness.rs:106`), tanpa profil ACP bernama `dsh` |

## Belum per kategori

| Kategori | Jumlah | Disposisi | Kandidat Plaesy atau catatan |
|---|---:|---|---|
| Agen dan tool | 19 | dalam, parsial | `chat_tools.rs`, `delegate` |
| Model dan kredensial | 19 | dalam, parsial | Tiga adaptor; `providers.rs` (rantai) |
| Keamanan | 14 | dalam, parsial | `policy`, `secrets`, `triage.rs` |
| Jaringan dan privasi | 14 | dalam, parsial | `telemetry.rs` (opt-in lokal) |
| Otomasi | 13 | dalam, parsial | `automation.rs`, `support/loop` |
| Integrasi | 12 | dalam, parsial | MCP, ACP, gateway |
| Profil dan plugin | 11 | dalam, parsial | `plugin/sdk` (grant kapabilitas) |
| CLI | 10 | dalam | |
| Sesi | 9 | dalam, parsial | `chat_history.rs` |
| Web UI | 7 | luar | `dashboard.rs` (statis, tanpa server) |
| Desktop dan SDK | 5 | luar | |

## Diskrepansi

- **DSH-073 dan DSH-133:** bukti ada, tetapi celah (notifikasi, profil `dsh`) perlu dicatat di inventori supaya tidak dibaca sebagai paritas penuh.
