# Inventaris kemampuan Plaesy

Daftar permukaan Plaesy yang ada di kode, dengan bukti `file:line` atau nama tes, dan padanannya ke baris produk audit. Revisi: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`. Tanggal: 2026-12-01.

## Ringkasan

- 62 perintah CLI tingkat atas, 201 varian subcommand (enum `Subcommand`).
- 16 tool MCP memori dan 4 tool dokumen.
- 14 rute HTTP dan 7 metode ACP.
- 49 crate dengan 2247 fungsi tes (`#[test]` dan `#[tokio::test]`).

## Cara membaca

- **Bukti:** lokasi enum atau rute di kode, dan file tes yang dicek ada. Nomor baris diambil dari sumber pada revisi di atas.
- **Padanan (bagian A sampai F):** hasil pencarian kata kunci di inventori. Ini kandidat dan belum diverifikasi. Hitungannya tidak berarti ada bukti.
- **Padanan terverifikasi (bagian G):** hanya baris yang bukti perilakunya sudah dibaca. Hanya bagian ini yang dipakai untuk menyimpulkan cakupan.
- **Di luar katalog (bagian H):** permukaan tanpa padanan terverifikasi.

## A. Perintah CLI tingkat atas

| Perintah | Modul | Bukti | Tes | Padanan baris audit (kata kunci, belum diverifikasi) |
|---|---|---|---|---|
| `plaesy advisor` | `crates/plaesy/interface/cli/src/cli/advisor.rs` | `interface/cli/src/cli/mod.rs:97` | `advisor_test.rs` | 6 baris; contoh: DSH-078, HRM-348, PPC-022, PPC-064 |
| `plaesy approvals` | `crates/plaesy/interface/cli/src/cli/approvals.rs` | `interface/cli/src/cli/mod.rs:99` | `approvals_test.rs` | 76 baris; contoh: AOR-034, AOR-042, AOR-070, AOR-079 |
| `plaesy decisions` | `crates/plaesy/interface/cli/src/cli/decisions.rs` | `interface/cli/src/cli/mod.rs:101` | — | 25 baris; contoh: DCK-013, DCK-359, HDR-004, HDR-023 |
| `plaesy status` | `crates/plaesy/interface/cli/src/cli/mod.rs` | `interface/cli/src/cli/mod.rs:103` | — | 144 baris; contoh: AOR-002, AOR-003, AOR-014, AOR-033 |
| `plaesy dashboard` | `crates/plaesy/interface/cli/src/cli/dashboard.rs` | `interface/cli/src/cli/mod.rs:105` | `dashboard_test.rs` | 17 baris; contoh: HDR-048, HRM-253, HRM-436, HRM-445 |
| `plaesy init` | `crates/plaesy/interface/cli/src/cli/init.rs` | `interface/cli/src/cli/mod.rs:107` | `init_test.rs` | 11 baris; contoh: DCK-307, DSH-012, HRM-143, NMB-208 |
| `plaesy mcp` | `crates/plaesy/interface/cli/src/cli/mcp.rs` | `interface/cli/src/cli/mod.rs:109` | — | 105 baris; contoh: CRA-013, CRA-038, CRA-078, CRA-079 |
| `plaesy remote` | `crates/plaesy/interface/cli/src/cli/remote.rs` | `interface/cli/src/cli/mod.rs:111` | `remote_test.rs` | 29 baris; contoh: AOR-016, AOR-021, AOR-056, AOR-058 |
| `plaesy gateway` | `crates/plaesy/interface/cli/src/cli/gateway.rs` | `interface/cli/src/cli/mod.rs:113` | — | 58 baris; contoh: HLD-352, HRM-090, HRM-101, HRM-104 |
| `plaesy agent` | `crates/plaesy/interface/cli/src/cli/agent_serve.rs` | `interface/cli/src/cli/mod.rs:115` | `agent_serve_test.rs` | 4 baris; contoh: AOR-077, CRA-440, CRA-441, PPC-124 |
| `plaesy server` | `crates/plaesy/interface/cli/src/cli/server.rs` | `interface/cli/src/cli/mod.rs:117` | `server_test.rs` | 115 baris; contoh: AOR-077, AOR-138, CRA-038, CRA-074 |
| `plaesy notify` | `crates/plaesy/interface/cli/src/cli/notify.rs` | `interface/cli/src/cli/mod.rs:119` | `notify_test.rs` | 71 baris; contoh: AOR-157, AOR-158, AOR-159, AOR-182 |
| `plaesy install` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:121` | — | 109 baris; contoh: AOR-007, AOR-011, AOR-012, AOR-015 |
| `plaesy uninstall` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:123` | — | 8 baris; contoh: CRA-037, CRA-442, HLD-014, HRM-261 |
| `plaesy repair` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:125` | — | 12 baris; contoh: CRA-044, CRA-051, DCK-007, DCK-008 |
| `plaesy upgrade` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:127` | — | 10 baris; contoh: DSH-026, DSH-046, HLD-025, HRM-162 |
| `plaesy version` | `crates/plaesy/interface/cli/src/cli/version.rs` (tidak ditemukan) | `interface/cli/src/cli/mod.rs:129` | — | 8 baris; contoh: CRA-381, HLD-031, HRM-158, HRM-259 |
| `plaesy update` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:131` | — | 67 baris; contoh: CRA-027, CRA-140, CRA-142, DSH-064 |
| `plaesy analyze` | `crates/plaesy/interface/cli/src/cli/analyze.rs` | `interface/cli/src/cli/mod.rs:133` | — | 96 baris; contoh: AOR-015, CRA-005, CRA-110, CRA-195 |
| `plaesy loop` | `crates/plaesy/interface/cli/src/cli/loop_cmd.rs` | `interface/cli/src/cli/mod.rs:135` | — | 28 baris; contoh: DCK-029, DCK-058, DCK-240, DCK-289 |
| `plaesy reach` | `crates/plaesy/interface/cli/src/cli/reach.rs` | `interface/cli/src/cli/mod.rs:137` | `reach_test.rs` | 2 baris; contoh: HRM-422, HRM-481 |
| `plaesy delegate` | `crates/plaesy/interface/cli/src/cli/delegate.rs` | `interface/cli/src/cli/mod.rs:139` | — | 26 baris; contoh: DSH-082, DSH-083, DSH-084, DSH-085 |
| `plaesy codegen` | `crates/plaesy/interface/cli/src/cli/codegen_cmd.rs` | `interface/cli/src/cli/mod.rs:141` | — | tidak ada padanan |
| `plaesy import` | `crates/plaesy/interface/cli/src/cli/import_cmd.rs` | `interface/cli/src/cli/mod.rs:143` | — | 63 baris; contoh: AOR-047, AOR-048, AOR-166, CRA-085 |
| `plaesy openapi` | `crates/plaesy/interface/cli/src/cli/openapi_cmd.rs` | `interface/cli/src/cli/mod.rs:145` | — | 3 baris; contoh: AOR-010, OPN-234, PPC-217 |
| `plaesy acp` | `crates/plaesy/interface/cli/src/cli/acp.rs` | `interface/cli/src/cli/mod.rs:147` | — | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `plaesy doctor` | `crates/plaesy/interface/cli/src/cli/doctor.rs` | `interface/cli/src/cli/mod.rs:149` | `doctor_test.rs` | 12 baris; contoh: AOR-003, CRA-038, CRA-441, HRM-222 |
| `plaesy triage` | `crates/plaesy/interface/cli/src/cli/triage.rs` | `interface/cli/src/cli/mod.rs:151` | `triage_test.rs` | 10 baris; contoh: AOR-014, AOR-154, CRA-055, CRA-152 |
| `plaesy trim` | `crates/plaesy/interface/cli/src/cli/trim.rs` | `interface/cli/src/cli/mod.rs:153` | — | 27 baris; contoh: DCK-057, DCK-206, DCK-254, DSH-050 |
| `plaesy skills` | `crates/plaesy/interface/cli/src/cli/skills.rs` | `interface/cli/src/cli/mod.rs:155` | `skills_test.rs` | 144 baris; contoh: CRA-036, CRA-037, CRA-439, CRA-440 |
| `plaesy chat` | `crates/plaesy/interface/cli/src/cli/chat.rs` | `interface/cli/src/cli/mod.rs:157` | `chat_test.rs` | 131 baris; contoh: AOR-026, AOR-028, AOR-036, AOR-065 |
| `plaesy chatschedule` | `crates/plaesy/interface/cli/src/cli/chat_schedule.rs` | `interface/cli/src/cli/mod.rs:159` | — | 42 baris; contoh: AOR-027, AOR-149, AOR-150, AOR-156 |
| `plaesy chathistory` | `crates/plaesy/interface/cli/src/cli/chat_history.rs` | `interface/cli/src/cli/mod.rs:161` | `chat_history_test.rs` | 56 baris; contoh: AOR-048, AOR-071, AOR-152, AOR-185 |
| `plaesy images` | `crates/plaesy/interface/cli/src/cli/images.rs` | `interface/cli/src/cli/mod.rs:163` | — | 168 baris; contoh: AOR-013, AOR-076, CRA-027, CRA-028 |
| `plaesy relay` | `crates/plaesy/interface/cli/src/cli/relay.rs` | `interface/cli/src/cli/mod.rs:165` | — | 127 baris; contoh: AOR-040, AOR-049, AOR-070, AOR-075 |
| `plaesy audit` | `crates/plaesy/interface/cli/src/cli/audit.rs` | `interface/cli/src/cli/mod.rs:167` | — | 12 baris; contoh: HLD-233, HRM-223, HRM-236, HRM-300 |
| `plaesy security` | `crates/plaesy/interface/cli/src/cli/security.rs` | `interface/cli/src/cli/mod.rs:169` | `security_test.rs` | 17 baris; contoh: HLD-242, HLD-246, HLD-360, HRM-223 |
| `plaesy files` | `crates/plaesy/interface/cli/src/cli/files.rs` | `interface/cli/src/cli/mod.rs:171` | — | 324 baris; contoh: AOR-019, AOR-021, AOR-049, AOR-055 |
| `plaesy projects` | `crates/plaesy/interface/cli/src/cli/projects.rs` | `interface/cli/src/cli/mod.rs:173` | `projects_test.rs` | 247 baris; contoh: AOR-016, AOR-017, AOR-018, AOR-019 |
| `plaesy workspace` | `crates/plaesy/interface/cli/src/cli/workspace.rs` | `interface/cli/src/cli/mod.rs:175` | — | 85 baris; contoh: AOR-019, AOR-057, AOR-059, AOR-170 |
| `plaesy sessions` | `crates/plaesy/interface/cli/src/cli/sessions.rs` | `interface/cli/src/cli/mod.rs:177` | — | 308 baris; contoh: AOR-023, AOR-026, AOR-029, AOR-030 |
| `plaesy memory` | `crates/plaesy/interface/cli/src/cli/memory.rs` | `interface/cli/src/cli/mod.rs:179` | `memory_test.rs` | 73 baris; contoh: CRA-085, DSH-125, FGC-232, HDR-038 |
| `plaesy onboard` | `crates/plaesy/interface/cli/src/cli/memory.rs` | `interface/cli/src/cli/mod.rs:181` | `memory_test.rs` | 3 baris; contoh: NMB-208, NMB-606, PPC-179 |
| `plaesy tasks` | `crates/plaesy/interface/cli/src/cli/tasks.rs` | `interface/cli/src/cli/mod.rs:183` | `tasks_test.rs` | 203 baris; contoh: AOR-020, AOR-145, AOR-147, AOR-148 |
| `plaesy automation` | `crates/plaesy/interface/cli/src/cli/automation.rs` | `interface/cli/src/cli/mod.rs:185` | `automation_test.rs` | 90 baris; contoh: AOR-027, AOR-034, AOR-149, AOR-150 |
| `plaesy export` | `crates/plaesy/interface/cli/src/cli/export.rs` | `interface/cli/src/cli/mod.rs:187` | — | 76 baris; contoh: CRA-084, CRA-086, CRA-125, CRA-243 |
| `plaesy validate` | `crates/plaesy/interface/cli/src/cli/validate.rs` | `interface/cli/src/cli/mod.rs:189` | `validate_test.rs` | 17 baris; contoh: AOR-031, AOR-123, CRA-435, DCK-308 |
| `plaesy telemetry` | `crates/plaesy/interface/cli/src/cli/telemetry.rs` | `interface/cli/src/cli/mod.rs:191` | — | 21 baris; contoh: AOR-015, DSH-144, DSH-151, FGC-226 |
| `plaesy voice` | `crates/plaesy/interface/cli/src/cli/voice.rs` | `interface/cli/src/cli/mod.rs:193` | — | 86 baris; contoh: DCK-240, DCK-261, DCK-317, DCK-358 |
| `plaesy harness` | `crates/plaesy/interface/cli/src/cli/harness.rs` | `interface/cli/src/cli/mod.rs:195` | `harness_test.rs` | 47 baris; contoh: AOR-028, AOR-047, AOR-082, AOR-083 |

## B. Subcommand (enum `Subcommand` per modul)

| Modul | Enum | Varian | Padanan baris audit |
|---|---|---|---|
| `crates/plaesy/adapter/memory/src/cli/definitions.rs` | `Command` | Index, Fingerprint, Search, Links, CodeFind, CodeAudit, Hygiene, Curate, Missing, List, History, Stats, Watch, Config, Serve, Token, Onboard, Schedule, Projects, Decisions, Contexts, Remember, Update, Archive, Forget | — |
| `crates/plaesy/adapter/memory/src/cli/definitions.rs` | `ProjectsSubcommand` | Decisions, Contexts | — |
| `crates/plaesy/adapter/memory/src/cli/definitions.rs` | `ConfigSubcommand` | Mcp | — |
| `crates/plaesy/adapter/memory/src/cli/definitions.rs` | `TokenSubcommand` | Add, Rotate, Revoke, List | — |
| `advisor.rs` | `AdvisorCommand` | Compare, Triage | — |
| `agent_serve.rs` | `AgentAction` | Serve | — |
| `approvals.rs` | `Command` | Approve, Revoke, Check | — |
| `audit.rs` | `Action` | List | — |
| `automation.rs` | `Action` | Create, Ls, Pause, Resume, Rm, Runs, RunDue | — |
| `chat_schedule.rs` | `CommandKind` | Install, RunOnce, Uninstall, List | — |
| `decisions.rs` | `Command` | Config, Model, Choose | — |
| `decisions.rs` | `ConfigCommand` | Show, Set, Reset | — |
| `decisions.rs` | `ModelCommand` | List, Info, Pull, Remove | — |
| `delegate.rs` | `DelegateCommand` | Report | — |
| `files.rs` | `Command` | Claim, Who, List, Watch, Release | — |
| `gateway.rs` | `Action` | Serve | — |
| `harness.rs` | `HarnessCommand` | Ls, Check | — |
| `images.rs` | `ImagesCommand` | Create | — |
| `loop_cmd.rs` | `LoopCommand` | StopHook | — |
| `mcp.rs` | `Command` | Project, Memory | — |
| `mcp.rs` | `MemoryCommand` | Serve, Start, Stop, Status, Uninstall | — |
| `mod.rs` | `Command` | Advisor, Approvals, Decisions, Status, Dashboard, Init, Mcp, Remote, Gateway, Agent, Server, Notify, Install, Uninstall, Repair, Upgrade, Version, Update, Analyze, Loop, Reach, Delegate, Codegen, Import, Openapi, Acp, Doctor, Triage, Trim, Skills, Chat, ChatSchedule, ChatHistory, Images, Relay, Audit, Security, Files, Projects, Workspace, Sessions, Memory, Onboard, Tasks, Automation, Export, Validate, Telemetry, Voice, Harness | — |
| `notify.rs` | `Command` | Add, Ls, Read, Clear | — |
| `projects.rs` | `Command` | Register, List, Get, SetConfig, Rm | — |
| `reach.rs` | `ReachCommand` | Configure, List | — |
| `relay.rs` | `Action` | Send, Inbox, Wait, Claim, Ack | — |
| `remote.rs` | `RemoteCommand` | Serve | — |
| `security.rs` | `SecurityCommand` | Scan | — |
| `sessions.rs` | `Command` | List, Status, Heartbeat, Stop | — |
| `skills.rs` | `SkillsCommand` | List, Sync | — |
| `tasks.rs` | `TasksCommand` | Create, CreateSubtask, Children, Issues, UpdateIssue, Comment, Comments, Label, Time, List, Board, ListStatus, Next, Start, Complete, Block, Unblock, Move, Show, Check, Run, Validate | — |
| `tasks_label.rs` | `LabelCommand` | Add, Remove | — |
| `tasks_time.rs` | `TimeCommand` | Log, Show | — |
| `telemetry.rs` | `Command` | Summary | — |
| `trim.rs` | `TrimCommand` | Run, Compress, LlmQueue, ApplyLlm, Report | — |
| `validate.rs` | `ValidateCommand` | Constitution, Memory, Markdown, Links, Assumptions, Docx, Pptx, Xlsx, Design, Evals, Contracts | — |
| `voice.rs` | `Command` | Parse | — |
| `workspace.rs` | `Command` | Create, Delete, Add, Remove, List | — |

## C. Tool MCP

| Tool | Bukti | Tes | Padanan baris audit (kata kunci) |
|---|---|---|---|
| `memory_search` | `adapter/memory/src/mcp/mod.rs:49` | `mcp_test.rs` | 116 baris; contoh: CRA-061, CRA-162, CRA-163, CRA-178 |
| `memory_remember` | `adapter/memory/src/mcp/mod.rs:140` | `mcp_test.rs` | 5 baris; contoh: HLD-068, HLD-069, HLD-197, OBT-103 |
| `memory_remember_session` | `adapter/memory/src/mcp/mod.rs:162` | `mcp_test.rs` | 308 baris; contoh: AOR-023, AOR-026, AOR-029, AOR-030 |
| `memory_update` | `adapter/memory/src/mcp/mod.rs:205` | `mcp_test.rs` | 47 baris; contoh: AOR-013, AOR-072, CRA-101, CRA-140 |
| `memory_archive` | `adapter/memory/src/mcp/mod.rs:220` | `mcp_test.rs` | 35 baris; contoh: AOR-062, AOR-068, AOR-185, CRA-131 |
| `memory_backlinks` | `adapter/memory/src/mcp/mod.rs:103` | `mcp_test.rs` | 2 baris; contoh: NMB-310, OPN-144 |
| `memory_curate` | `adapter/memory/src/mcp/mod.rs:131` | `mcp_test.rs` | 2 baris; contoh: HLD-385, HLD-389 |
| `memory_fingerprint` | `adapter/memory/src/mcp/mod.rs:195` | `mcp_test.rs` | 2 baris; contoh: HLD-241, HLD-246 |
| `memory_hygiene` | `adapter/memory/src/mcp/mod.rs:116` | `mcp_test.rs` | tidak ada padanan |
| `memory_missing` | `adapter/memory/src/mcp/mod.rs:122` | `mcp_test.rs` | 2 baris; contoh: DCK-063, DSH-049 |
| `memory_resolve_gap` | `adapter/memory/src/mcp/mod.rs:185` | `mcp_test.rs` | 15 baris; contoh: AOR-035, AOR-144, CRA-180, CRA-223 |
| `memory_stats` | `adapter/memory/src/mcp/mod.rs:234` | `mcp_test.rs` | 6 baris; contoh: HDR-006, HDR-028, HDR-037, HLD-305 |
| `document_get` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 baris; contoh: AOR-189, CRA-018, CRA-160, CRA-191 |
| `document_put` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 baris; contoh: AOR-189, CRA-018, CRA-160, CRA-191 |
| `document_list` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 baris; contoh: AOR-189, CRA-018, CRA-160, CRA-191 |
| `document_delete` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 baris; contoh: AOR-189, CRA-018, CRA-160, CRA-191 |

## D. Rute HTTP

| Rute | Bukti | Tes | Padanan baris audit (kata kunci) |
|---|---|---|---|
| `/v1/health` | `crates/plaesy/interface/http/src/http_test.rs:38` | `interface/http/src/http_test.rs` | 4 baris; contoh: AOR-002, HDR-027, HRM-362, OPN-310 |
| `/v1/ready` | `crates/plaesy/interface/http/src/http_test.rs:173` | `interface/http/src/http_test.rs` | 32 baris; contoh: AOR-002, AOR-042, AOR-123, AOR-157 |
| `/v1/openapi` | `crates/plaesy/interface/http/src/http_test.rs:121` | `interface/http/src/http_test.rs` | 3 baris; contoh: AOR-010, OPN-234, PPC-217 |
| `/v1/validate` | `crates/plaesy/interface/http/src/http_test.rs:102` | `interface/http/src/http_test.rs` | 17 baris; contoh: AOR-031, AOR-123, CRA-435, DCK-308 |
| `/v1/codegen/flow` | `crates/plaesy/interface/http/src/http_test.rs:139` | `interface/http/src/http_test.rs` | 18 baris; contoh: CRA-200, CRA-287, DSH-060, DSH-088 |
| `/v1/documents` | `crates/plaesy/interface/http/src/http_test.rs:50` | `interface/http/src/http_test.rs` | 157 baris; contoh: AOR-189, CRA-018, CRA-160, CRA-191 |
| `/v1/tenancy/orgs` | `crates/plaesy/interface/http/src/tenancy.rs:13` | `interface/http/src/http_test.rs` | 25 baris; contoh: NMB-142, NMB-270, NMB-272, NMB-276 |
| `/v1/tenancy/projects` | `crates/plaesy/interface/http/src/tenancy.rs:19` | `interface/http/src/http_test.rs` | 247 baris; contoh: AOR-016, AOR-017, AOR-018, AOR-019 |
| `/v1/tenancy/workspaces` | `crates/plaesy/interface/http/src/tenancy.rs:16` | `interface/http/src/http_test.rs` | 75 baris; contoh: AOR-019, AOR-057, AOR-059, AOR-170 |
| `/v1/tenancy/bootstrap` | `crates/plaesy/interface/http/src/tenancy.rs:11` | `interface/http/src/http_test.rs` | 2 baris; contoh: OBT-262, PPC-163 |
| `/v1/tenancy/authorize` | `crates/plaesy/interface/http/src/tenancy.rs:21` | `interface/http/src/http_test.rs` | 7 baris; contoh: HRM-009, HRM-390, HRM-457, NMB-572 |
| `/v1/tenancy/super-admins` | `crates/plaesy/interface/http/src/tenancy.rs:12` | `interface/http/src/http_test.rs` | tidak ada padanan |

## E. Metode ACP

| Metode | Bukti | Tes | Padanan baris audit |
|---|---|---|---|
| `initialize` | `interface/acp/src/lib.rs:225` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/new` | `interface/acp/src/lib.rs:233` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/load` | `interface/acp/src/lib.rs:234` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/prompt` | `interface/acp/src/lib.rs:235` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/cancel` | `interface/acp/src/lib.rs:None` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/update` | `interface/acp/src/lib.rs:597` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/request_permission` | `interface/acp/src/lib.rs:467` | `interface/acp/src/acp_test.rs` | 26 baris; contoh: AOR-072, AOR-077, AOR-080, CRA-063 |

## F. Crate dan jumlah fungsi tes

| Crate | Fungsi tes |
|---|---|
| `crates/plaesy/interface/cli` | 498 |
| `crates/plaesy/adapter/memory` | 338 |
| `crates/plaesy/support/common` | 233 |
| `crates/plaesy/interface/client` | 161 |
| `crates/plaesy/support/loop` | 119 |
| `crates/plaesy/support/tasks` | 113 |
| `crates/plaesy/support/analysis` | 90 |
| `crates/plaesy/adapter/relay` | 65 |
| `crates/plaesy/domain/identity` | 64 |
| `crates/plaesy/plaesy` | 50 |
| `crates/plaesy/domain/flow` | 47 |
| `crates/plaesy/adapter/design-ir` | 40 |
| `crates/plaesy/support/plugins` | 36 |
| `crates/plaesy/domain/workflow` | 32 |
| `crates/plaesy/interface/http` | 31 |
| `crates/plaesy/adapter/runtime` | 28 |
| `crates/plaesy/adapter/pty` | 27 |
| `crates/plaesy/domain/app` | 24 |
| `crates/plaesy/interface/acp` | 19 |
| `crates/plaesy/support/mdlint` | 18 |
| `crates/plaesy/adapter/runstore` | 14 |
| `crates/plaesy/adapter/codegen-go` | 14 |
| `crates/plaesy/adapter/codegen-js` | 13 |
| `crates/plaesy/support/designlint` | 12 |
| `crates/plaesy/adapter/codegen-sql` | 11 |
| `crates/plaesy/support/collab` | 10 |
| `crates/plaesy/interface/ws` | 10 |
| `crates/plaesy/adapter/import-tasks` | 10 |
| `crates/plaesy/service` | 9 |
| `crates/plaesy/adapter/sqlite` | 9 |
| `crates/plaesy/adapter/codegen-rust` | 9 |
| `crates/plaesy/domain/api` | 8 |
| `crates/plaesy/adapter/import-sql` | 8 |
| `crates/plaesy/adapter/import-code-go` | 8 |
| `crates/plaesy/interface/mcp` | 7 |
| `crates/plaesy/adapter/sync` | 7 |
| `crates/plaesy/adapter/model-openai-tools` | 7 |
| `crates/plaesy/adapter/model-ollama` | 7 |
| `crates/plaesy/adapter/import-code-rust` | 7 |
| `crates/plaesy/adapter/import-code-python` | 7 |
| `crates/plaesy/adapter/import-code-javascript` | 7 |
| `crates/plaesy/plugin/sdk` | 6 |
| `crates/plaesy/adapter/model-anthropic-tools` | 5 |
| `crates/plaesy/adapter/http-client` | 4 |
| `crates/plaesy/domain/design` | 2 |
| `crates/plaesy/domain/data` | 2 |
| `crates/plaesy/adapter/tenancy-postgres` | 1 |
| `crates/plaesy/kernel` | 0 |
| `crates/plaesy/dto` | 0 |

## G. Pemetaan terverifikasi (permukaan Plaesy ke baris audit)

Daftar ini hanya memuat padanan yang buktinya sudah dibaca: catatan bukti di inventori (`sebagian`), pemeriksaan per baris (`ada`/`sebagian` baru), atau pemeriksaan pemanggil. Kolom kedua (kata kunci) di bagian A sampai F belum diverifikasi dan tidak dihitung di sini.

| Permukaan Plaesy | Baris audit (status) | Bukti Plaesy |
|---|---|---|
| `plaesy approvals` | ORC-447, CRA-008, HLD-042, HRM-453, NMB-176, ORC-373 (sebagian) | `interface/cli/src/cli/approvals.rs:9,28-31`; `domain/workflow/src/policy/approvals_test.rs` |
| `plaesy tasks` (klaim) | ORC-446, AOR-136, PPC-029 (sebagian) | `support/tasks/src/tasks/claim.rs`; `claim_test.rs` |
| `plaesy tasks` (board, status folder) | HRM-218, HRM-428, HRM-429 (sebagian) | `interface/cli/src/cli/tasks.rs:59`; `support/tasks/src/tasks/mod.rs` |
| `plaesy tasks` (issue: parent, label, depends) | PPC-041, PPC-044, PPC-047, OPN-006, OPN-017, OPN-021, NMB-366 (sebagian) | `support/tasks/src/tasks/issue.rs`; `issue_test.rs`; `tasks_issue_test.rs` |
| `plaesy tasks validate` / `plaesy tasks` (CLI) | NMB-523, NMB-660, NMB-661, PPC-184 (sebagian) | `interface/cli/src/cli/tasks_create_test.rs`; `tasks_test.rs` |
| `plaesy relay` (inbox, send, ack) | ORC-360, ORC-361, ORC-443, ORC-444, OBT-036, OBT-037, OBT-039, OBT-040, NMB-195, AOR-161 (sebagian) | `adapter/relay/src/relay.rs:93-94,220,195-430`; `relay_test.rs` |
| `plaesy automation` | AOR-149, AOR-150, AOR-152 (sebagian); AOR-153 (ada) | `interface/cli/src/cli/automation.rs:28,168`; `automation_test.rs:46-47` |
| Jadwal memori (`plaesy memory schedule`) | AOR-156, HLD-205, ORC-448 (sebagian) | `adapter/memory/src/schedule/mod.rs`; `schedule_test.rs` |
| `plaesy sessions` | AOR-035, NMB-007 (sebagian) | `support/common/src/sessions.rs`; `sessions_test.rs` |
| `plaesy harness` | AOR-082..AOR-121 (sebagian, hanya pendaftaran) | `support/common/src/harness.rs`; `harness_test.rs` |
| `plaesy doctor` | AOR-003 (sebagian) | `interface/cli/src/cli/doctor.rs`; `doctor_test.rs` |
| `plaesy install` / `uninstall` / `update` | HRM-260, HRM-261, HRM-477, HRM-478, HRM-601, PPC-180 (sebagian) | `support/common/src/installer.rs`; `installer_test.rs`; `plaesy/tests/install_e2e.rs` |
| `plaesy memory` (MCP tools) | HRM-041, HDR-038, OBT-104, OBT-105, OPN-210, NMB-533 (sebagian) | `adapter/memory/src/mcp/mod.rs`; `mcp_test.rs` |
| `plaesy memory search` (hibrida) | HDR-041, OPN-071, NMB-431, NMB-448, NMB-584 (sebagian) | `adapter/memory/src/search/ranking.rs:50-51`; `search_test.rs` |
| `plaesy memory` (catatan, wiki, backlink) | NMB-309, NMB-310, OPN-143, OPN-144, OPN-148 (sebagian) | `adapter/memory/src/notes/`; `mcp_test.rs:222` |
| `plaesy memory hygiene` | HRM-267, NMB-536 (sebagian) | `adapter/memory/src/hygiene/secrets.rs`; `hygiene_test.rs` |
| Adaptor model (`plaesy delegate`) | DSH-047, DSH-048, OBT-095, OBT-097, HRM-325, HRM-326, HRM-327, HRM-473, CRA-070, CRA-071, NMB-110, NMB-111, HLD-054 (sebagian) | `adapter/model-openai-tools`, `model-anthropic-tools`, `model-ollama` (satu tes per adaptor) |
| Rantai provider dan retry | HRM-196, HRM-320, DSH-045 (sebagian) | `support/loop/src/delegate/providers.rs:50`; `retry.rs:39` |
| `plaesy acp` | DSH-133, HRM-241, HRM-399 (sebagian) | `interface/acp/src/lib.rs`; `acp_test.rs` |
| `plaesy mcp` (server dokumen) | HRM-243, HRM-395, CRA-089 (sebagian) | `interface/mcp/src/lib.rs`; `mcp_test.rs` |
| Plugin (grant kapabilitas) | HRM-378, NMB-397 (sebagian) | `plugin/sdk/src/lib.rs:4,97`; `sdk_test.rs` |
| Redaksi rahasia dan ekspor audit | PPC-082, PPC-161, PPC-162 (sebagian) | `domain/identity/src/secrets/mod.rs`; `secrets_test.rs:4`; `authz/export.rs` |
| Authz (library, tanpa pemanggil di CLI/HTTP) | OPN-161, OPN-163, OPN-164, OPN-165, OPN-166, NMB-381, NMB-269, HLD-233 (sebagian) | `domain/identity/src/authz/authz_test.rs:13,27` |
| Usage dan anggaran harian per provider | PPC-126, ORC-449 (sebagian) | `support/loop/src/delegate/usage.rs:210,228`; `adapter/runtime/src/runtime/usage.rs` |
| `plaesy remote` (health) | HDR-027 (sebagian); OPN-310 (sebagian) | `interface/cli/src/cli/remote.rs:217`; `interface/http/src/http_test.rs` |
| `plaesy trim` (log) | HDR-007, HDR-043 (sebagian) | `support/common/src/trimmer/layer1.rs`; `stats.rs` |
| `plaesy reach` (web) | HRM-422 (sebagian) | `support/analysis/src/reach/adapters/social.rs`; `social_test.rs` |
| `plaesy images` | HRM-417 (sebagian) | `support/common/src/imagegen.rs`; `imagegen_test.rs` |
| `plaesy loop` | HRM-364, DSH-073, NMB-209, NMB-210 (sebagian) | `support/loop/src/loop_run/`; `driver_test.rs`; `stophook_test.rs` |
| `plaesy delegate` (satu prompt) | HRM-192 (sebagian) | `interface/cli/src/cli/delegate.rs` |
| Chat: `/quit`, `/exit` | HRM-172 (ada) | `interface/cli/src/cli/chat_test.rs:420-421,484` |
| Chat: `/compact` | DSH-061 (sebagian) | `chat_test.rs:803-810,871-877` |
| Chat: `/resume` dan riwayat sesi | HRM-100, HRM-463, NMB-007 (sebagian) | `interface/cli/src/cli/chat_history.rs`; `chat_history_test.rs` |
| Validasi dokumen (docx, pptx) | WRD-377, DCK-005 (sebagian) | `support/analysis/src/validate/docx.rs`; `pptx.rs` |
| Codegen (CSS, Swift, Compose, Flutter tidak ada) | FGC-178 (sebagian) | `adapter/codegen-*` |
| SQLite: migrasi saat dibuka | OPN-315, NMB-603 (sebagian); CRA-100, CRA-101 (sebagian, perlu ditinjau) | `adapter/sqlite/src/sqlite_test.rs` |
| Sinkron replika | NMB-331 (sebagian) | `adapter/sync/src/sync_test.rs` |
| Notifikasi (client) | ORC-451 (sebagian, tanpa tes menurut catatan agent-orchestrator) | `interface/client/src/state/notifications.rs` |

## H. Kemampuan Plaesy tanpa padanan terverifikasi (di luar katalog audit)

Berikut permukaan Plaesy yang tidak punya baris audit dengan bukti yang sudah diverifikasi. Ini tidak berarti tidak ada produk audit yang memilikinya: bagian A menunjukkan kandidat kata kunci yang belum dibaca.

- **Perintah CLI:** `advisor`, `decisions`, `dashboard`, `init`, `gateway`, `agent` (serve), `server`, `security`, `files` (klaim dan watch), `workspace`, `export`, `telemetry`, `voice` (parse saja), `skills` (sinkronisasi lokal), `import`, `openapi`, `analyze`, `version`, `status`, `onboard`, `chat-schedule`, `audit` (daftar), `triage` (bundel diagnostik), `projects` (kecuali AOR-017 yang sebagian), `notify` (hanya ORC-451 yang disengketakan), `codegen` (kecuali FGC-178).
- **Tool MCP:** `memory_archive`, `memory_backlinks`, `memory_curate`, `memory_fingerprint`, `memory_hygiene`, `memory_missing`, `memory_resolve_gap`, dan `memory_stats` belum dipetakan satu per satu ke baris. `memory_search`, `memory_remember`, dan `memory_update` sudah tercakup di bagian G.
- **Rute HTTP:** `/v1/codegen/flow/{lang}`, `/v1/documents/{kind}`, `/v1/validate`, `/v1/openapi`, `/v1/ready`, dan rute `/v1/tenancy/*` (kecuali pengaruh pada `/v1/health`).
- **Crate tanpa padanan:** `support/designlint`, `support/mdlint`, `support/collab`, `adapter/design-ir`, `adapter/http-client`, `adapter/pty` (terminal), `adapter/codegen-go`, `adapter/codegen-js`, `adapter/codegen-rust`, `adapter/codegen-sql`, `adapter/import-code-*`, `adapter/import-sql`, `adapter/import-tasks`, `domain/flow`, `domain/api`, `domain/data`, `domain/design`, `dto`, `kernel`, `service`, `interface/ws`, dan `interface/client` (kecuali preferensi).
- **Metode ACP:** `initialize`, `session/new`, `session/load`, `session/prompt`, `session/cancel`, `session/update`, `session/request_permission` tidak punya baris audit yang diverifikasi secara terpisah. `acp` sudah tercakup di bagian G.
