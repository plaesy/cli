# Plaesy capability inventory

The Plaesy surfaces found in the code, with `file:line` evidence or test names, and their mapping to the rows of the audited products. Revision: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`. Date: 2026-12-01.

## Summary

- 62 top-level CLI commands, 201 subcommand variants (`Subcommand` enum).
- 16 memory MCP tools and 4 document tools.
- 14 HTTP routes and 7 ACP methods.
- 49 crates with 2247 test functions (`#[test]` and `#[tokio::test]`).

## How to read this

- Evidence: the location of the enum or route in the code, and the test file checked to exist. Line numbers are taken from the source at the revision above.
- Matches (sections A to F): results of a keyword search over the inventories. These are candidates and have not been verified. The count does not mean there is evidence.
- Verified matches (section G): only rows whose behaviour evidence has been read. Only this section is used to conclude coverage.
- Outside the catalogue (section H): surfaces with no verified match.

## A. Top-level CLI commands

| Command | Module | Evidence | Tests | Matching audit rows (keywords, not verified) |
|---|---|---|---|---|
| `plaesy advisor` | `crates/plaesy/interface/cli/src/cli/advisor.rs` | `interface/cli/src/cli/mod.rs:97` | `advisor_test.rs` | 6 rows; e.g. DSH-078, HRM-348, PPC-022, PPC-064 |
| `plaesy approvals` | `crates/plaesy/interface/cli/src/cli/approvals.rs` | `interface/cli/src/cli/mod.rs:99` | `approvals_test.rs` | 76 rows; e.g. AOR-034, AOR-042, AOR-070, AOR-079 |
| `plaesy decisions` | `crates/plaesy/interface/cli/src/cli/decisions.rs` | `interface/cli/src/cli/mod.rs:101` | — | 25 rows; e.g. DCK-013, DCK-359, HDR-004, HDR-023 |
| `plaesy status` | `crates/plaesy/interface/cli/src/cli/mod.rs` | `interface/cli/src/cli/mod.rs:103` | — | 144 rows; e.g. AOR-002, AOR-003, AOR-014, AOR-033 |
| `plaesy dashboard` | `crates/plaesy/interface/cli/src/cli/dashboard.rs` | `interface/cli/src/cli/mod.rs:105` | `dashboard_test.rs` | 17 rows; e.g. HDR-048, HRM-253, HRM-436, HRM-445 |
| `plaesy init` | `crates/plaesy/interface/cli/src/cli/init.rs` | `interface/cli/src/cli/mod.rs:107` | `init_test.rs` | 11 rows; e.g. DCK-307, DSH-012, HRM-143, NMB-208 |
| `plaesy mcp` | `crates/plaesy/interface/cli/src/cli/mcp.rs` | `interface/cli/src/cli/mod.rs:109` | — | 105 rows; e.g. CRA-013, CRA-038, CRA-078, CRA-079 |
| `plaesy remote` | `crates/plaesy/interface/cli/src/cli/remote.rs` | `interface/cli/src/cli/mod.rs:111` | `remote_test.rs` | 29 rows; e.g. AOR-016, AOR-021, AOR-056, AOR-058 |
| `plaesy gateway` | `crates/plaesy/interface/cli/src/cli/gateway.rs` | `interface/cli/src/cli/mod.rs:113` | — | 58 rows; e.g. HLD-352, HRM-090, HRM-101, HRM-104 |
| `plaesy agent` | `crates/plaesy/interface/cli/src/cli/agent_serve.rs` | `interface/cli/src/cli/mod.rs:115` | `agent_serve_test.rs` | 4 rows; e.g. AOR-077, CRA-440, CRA-441, PPC-124 |
| `plaesy server` | `crates/plaesy/interface/cli/src/cli/server.rs` | `interface/cli/src/cli/mod.rs:117` | `server_test.rs` | 115 rows; e.g. AOR-077, AOR-138, CRA-038, CRA-074 |
| `plaesy notify` | `crates/plaesy/interface/cli/src/cli/notify.rs` | `interface/cli/src/cli/mod.rs:119` | `notify_test.rs` | 71 rows; e.g. AOR-157, AOR-158, AOR-159, AOR-182 |
| `plaesy install` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:121` | — | 109 rows; e.g. AOR-007, AOR-011, AOR-012, AOR-015 |
| `plaesy uninstall` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:123` | — | 8 rows; e.g. CRA-037, CRA-442, HLD-014, HRM-261 |
| `plaesy repair` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:125` | — | 12 rows; e.g. CRA-044, CRA-051, DCK-007, DCK-008 |
| `plaesy upgrade` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:127` | — | 10 rows; e.g. DSH-026, DSH-046, HLD-025, HRM-162 |
| `plaesy version` | `crates/plaesy/interface/cli/src/cli/version.rs` (not found) | `interface/cli/src/cli/mod.rs:129` | — | 8 rows; e.g. CRA-381, HLD-031, HRM-158, HRM-259 |
| `plaesy update` | `crates/plaesy/interface/cli/src/cli/install.rs` | `interface/cli/src/cli/mod.rs:131` | — | 67 rows; e.g. CRA-027, CRA-140, CRA-142, DSH-064 |
| `plaesy analyze` | `crates/plaesy/interface/cli/src/cli/analyze.rs` | `interface/cli/src/cli/mod.rs:133` | — | 96 rows; e.g. AOR-015, CRA-005, CRA-110, CRA-195 |
| `plaesy loop` | `crates/plaesy/interface/cli/src/cli/loop_cmd.rs` | `interface/cli/src/cli/mod.rs:135` | — | 28 rows; e.g. DCK-029, DCK-058, DCK-240, DCK-289 |
| `plaesy reach` | `crates/plaesy/interface/cli/src/cli/reach.rs` | `interface/cli/src/cli/mod.rs:137` | `reach_test.rs` | 2 rows; e.g. HRM-422, HRM-481 |
| `plaesy delegate` | `crates/plaesy/interface/cli/src/cli/delegate.rs` | `interface/cli/src/cli/mod.rs:139` | — | 26 rows; e.g. DSH-082, DSH-083, DSH-084, DSH-085 |
| `plaesy codegen` | `crates/plaesy/interface/cli/src/cli/codegen_cmd.rs` | `interface/cli/src/cli/mod.rs:141` | — | no match |
| `plaesy import` | `crates/plaesy/interface/cli/src/cli/import_cmd.rs` | `interface/cli/src/cli/mod.rs:143` | — | 63 rows; e.g. AOR-047, AOR-048, AOR-166, CRA-085 |
| `plaesy openapi` | `crates/plaesy/interface/cli/src/cli/openapi_cmd.rs` | `interface/cli/src/cli/mod.rs:145` | — | 3 rows; e.g. AOR-010, OPN-234, PPC-217 |
| `plaesy acp` | `crates/plaesy/interface/cli/src/cli/acp.rs` | `interface/cli/src/cli/mod.rs:147` | — | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `plaesy doctor` | `crates/plaesy/interface/cli/src/cli/doctor.rs` | `interface/cli/src/cli/mod.rs:149` | `doctor_test.rs` | 12 rows; e.g. AOR-003, CRA-038, CRA-441, HRM-222 |
| `plaesy triage` | `crates/plaesy/interface/cli/src/cli/triage.rs` | `interface/cli/src/cli/mod.rs:151` | `triage_test.rs` | 10 rows; e.g. AOR-014, AOR-154, CRA-055, CRA-152 |
| `plaesy trim` | `crates/plaesy/interface/cli/src/cli/trim.rs` | `interface/cli/src/cli/mod.rs:153` | — | 27 rows; e.g. DCK-057, DCK-206, DCK-254, DSH-050 |
| `plaesy skills` | `crates/plaesy/interface/cli/src/cli/skills.rs` | `interface/cli/src/cli/mod.rs:155` | `skills_test.rs` | 144 rows; e.g. CRA-036, CRA-037, CRA-439, CRA-440 |
| `plaesy chat` | `crates/plaesy/interface/cli/src/cli/chat.rs` | `interface/cli/src/cli/mod.rs:157` | `chat_test.rs` | 131 rows; e.g. AOR-026, AOR-028, AOR-036, AOR-065 |
| `plaesy chatschedule` | `crates/plaesy/interface/cli/src/cli/chat_schedule.rs` | `interface/cli/src/cli/mod.rs:159` | — | 42 rows; e.g. AOR-027, AOR-149, AOR-150, AOR-156 |
| `plaesy chathistory` | `crates/plaesy/interface/cli/src/cli/chat_history.rs` | `interface/cli/src/cli/mod.rs:161` | `chat_history_test.rs` | 56 rows; e.g. AOR-048, AOR-071, AOR-152, AOR-185 |
| `plaesy images` | `crates/plaesy/interface/cli/src/cli/images.rs` | `interface/cli/src/cli/mod.rs:163` | — | 168 rows; e.g. AOR-013, AOR-076, CRA-027, CRA-028 |
| `plaesy relay` | `crates/plaesy/interface/cli/src/cli/relay.rs` | `interface/cli/src/cli/mod.rs:165` | — | 127 rows; e.g. AOR-040, AOR-049, AOR-070, AOR-075 |
| `plaesy audit` | `crates/plaesy/interface/cli/src/cli/audit.rs` | `interface/cli/src/cli/mod.rs:167` | — | 12 rows; e.g. HLD-233, HRM-223, HRM-236, HRM-300 |
| `plaesy security` | `crates/plaesy/interface/cli/src/cli/security.rs` | `interface/cli/src/cli/mod.rs:169` | `security_test.rs` | 17 rows; e.g. HLD-242, HLD-246, HLD-360, HRM-223 |
| `plaesy files` | `crates/plaesy/interface/cli/src/cli/files.rs` | `interface/cli/src/cli/mod.rs:171` | — | 324 rows; e.g. AOR-019, AOR-021, AOR-049, AOR-055 |
| `plaesy projects` | `crates/plaesy/interface/cli/src/cli/projects.rs` | `interface/cli/src/cli/mod.rs:173` | `projects_test.rs` | 247 rows; e.g. AOR-016, AOR-017, AOR-018, AOR-019 |
| `plaesy workspace` | `crates/plaesy/interface/cli/src/cli/workspace.rs` | `interface/cli/src/cli/mod.rs:175` | — | 85 rows; e.g. AOR-019, AOR-057, AOR-059, AOR-170 |
| `plaesy sessions` | `crates/plaesy/interface/cli/src/cli/sessions.rs` | `interface/cli/src/cli/mod.rs:177` | — | 308 rows; e.g. AOR-023, AOR-026, AOR-029, AOR-030 |
| `plaesy memory` | `crates/plaesy/interface/cli/src/cli/memory.rs` | `interface/cli/src/cli/mod.rs:179` | `memory_test.rs` | 73 rows; e.g. CRA-085, DSH-125, FGC-232, HDR-038 |
| `plaesy onboard` | `crates/plaesy/interface/cli/src/cli/memory.rs` | `interface/cli/src/cli/mod.rs:181` | `memory_test.rs` | 3 rows; e.g. NMB-208, NMB-606, PPC-179 |
| `plaesy tasks` | `crates/plaesy/interface/cli/src/cli/tasks.rs` | `interface/cli/src/cli/mod.rs:183` | `tasks_test.rs` | 203 rows; e.g. AOR-020, AOR-145, AOR-147, AOR-148 |
| `plaesy automation` | `crates/plaesy/interface/cli/src/cli/automation.rs` | `interface/cli/src/cli/mod.rs:185` | `automation_test.rs` | 90 rows; e.g. AOR-027, AOR-034, AOR-149, AOR-150 |
| `plaesy export` | `crates/plaesy/interface/cli/src/cli/export.rs` | `interface/cli/src/cli/mod.rs:187` | — | 76 rows; e.g. CRA-084, CRA-086, CRA-125, CRA-243 |
| `plaesy validate` | `crates/plaesy/interface/cli/src/cli/validate.rs` | `interface/cli/src/cli/mod.rs:189` | `validate_test.rs` | 17 rows; e.g. AOR-031, AOR-123, CRA-435, DCK-308 |
| `plaesy telemetry` | `crates/plaesy/interface/cli/src/cli/telemetry.rs` | `interface/cli/src/cli/mod.rs:191` | — | 21 rows; e.g. AOR-015, DSH-144, DSH-151, FGC-226 |
| `plaesy voice` | `crates/plaesy/interface/cli/src/cli/voice.rs` | `interface/cli/src/cli/mod.rs:193` | — | 86 rows; e.g. DCK-240, DCK-261, DCK-317, DCK-358 |
| `plaesy harness` | `crates/plaesy/interface/cli/src/cli/harness.rs` | `interface/cli/src/cli/mod.rs:195` | `harness_test.rs` | 47 rows; e.g. AOR-028, AOR-047, AOR-082, AOR-083 |

## B. Subcommands (`Subcommand` enum per module)

| Module | Enum | Variants | Matching audit rows |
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

## C. MCP tools

| Tool | Evidence | Tests | Matching audit rows (keywords) |
|---|---|---|---|
| `memory_search` | `adapter/memory/src/mcp/mod.rs:49` | `mcp_test.rs` | 116 rows; e.g. CRA-061, CRA-162, CRA-163, CRA-178 |
| `memory_remember` | `adapter/memory/src/mcp/mod.rs:140` | `mcp_test.rs` | 5 rows; e.g. HLD-068, HLD-069, HLD-197, OBT-103 |
| `memory_remember_session` | `adapter/memory/src/mcp/mod.rs:162` | `mcp_test.rs` | 308 rows; e.g. AOR-023, AOR-026, AOR-029, AOR-030 |
| `memory_update` | `adapter/memory/src/mcp/mod.rs:205` | `mcp_test.rs` | 47 rows; e.g. AOR-013, AOR-072, CRA-101, CRA-140 |
| `memory_archive` | `adapter/memory/src/mcp/mod.rs:220` | `mcp_test.rs` | 35 rows; e.g. AOR-062, AOR-068, AOR-185, CRA-131 |
| `memory_backlinks` | `adapter/memory/src/mcp/mod.rs:103` | `mcp_test.rs` | 2 rows; e.g. NMB-310, OPN-144 |
| `memory_curate` | `adapter/memory/src/mcp/mod.rs:131` | `mcp_test.rs` | 2 rows; e.g. HLD-385, HLD-389 |
| `memory_fingerprint` | `adapter/memory/src/mcp/mod.rs:195` | `mcp_test.rs` | 2 rows; e.g. HLD-241, HLD-246 |
| `memory_hygiene` | `adapter/memory/src/mcp/mod.rs:116` | `mcp_test.rs` | no match |
| `memory_missing` | `adapter/memory/src/mcp/mod.rs:122` | `mcp_test.rs` | 2 rows; e.g. DCK-063, DSH-049 |
| `memory_resolve_gap` | `adapter/memory/src/mcp/mod.rs:185` | `mcp_test.rs` | 15 rows; e.g. AOR-035, AOR-144, CRA-180, CRA-223 |
| `memory_stats` | `adapter/memory/src/mcp/mod.rs:234` | `mcp_test.rs` | 6 rows; e.g. HDR-006, HDR-028, HDR-037, HLD-305 |
| `document_get` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 rows; e.g. AOR-189, CRA-018, CRA-160, CRA-191 |
| `document_put` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 rows; e.g. AOR-189, CRA-018, CRA-160, CRA-191 |
| `document_list` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 rows; e.g. AOR-189, CRA-018, CRA-160, CRA-191 |
| `document_delete` | `interface/mcp/src/lib.rs:5` | `interface/mcp/src/mcp_test.rs` | 157 rows; e.g. AOR-189, CRA-018, CRA-160, CRA-191 |

## D. HTTP routes

| Route | Evidence | Tests | Matching audit rows (keywords) |
|---|---|---|---|
| `/v1/health` | `crates/plaesy/interface/http/src/http_test.rs:38` | `interface/http/src/http_test.rs` | 4 rows; e.g. AOR-002, HDR-027, HRM-362, OPN-310 |
| `/v1/ready` | `crates/plaesy/interface/http/src/http_test.rs:173` | `interface/http/src/http_test.rs` | 32 rows; e.g. AOR-002, AOR-042, AOR-123, AOR-157 |
| `/v1/openapi` | `crates/plaesy/interface/http/src/http_test.rs:121` | `interface/http/src/http_test.rs` | 3 rows; e.g. AOR-010, OPN-234, PPC-217 |
| `/v1/validate` | `crates/plaesy/interface/http/src/http_test.rs:102` | `interface/http/src/http_test.rs` | 17 rows; e.g. AOR-031, AOR-123, CRA-435, DCK-308 |
| `/v1/codegen/flow` | `crates/plaesy/interface/http/src/http_test.rs:139` | `interface/http/src/http_test.rs` | 18 rows; e.g. CRA-200, CRA-287, DSH-060, DSH-088 |
| `/v1/documents` | `crates/plaesy/interface/http/src/http_test.rs:50` | `interface/http/src/http_test.rs` | 157 rows; e.g. AOR-189, CRA-018, CRA-160, CRA-191 |
| `/v1/tenancy/orgs` | `crates/plaesy/interface/http/src/tenancy.rs:13` | `interface/http/src/http_test.rs` | 25 rows; e.g. NMB-142, NMB-270, NMB-272, NMB-276 |
| `/v1/tenancy/projects` | `crates/plaesy/interface/http/src/tenancy.rs:19` | `interface/http/src/http_test.rs` | 247 rows; e.g. AOR-016, AOR-017, AOR-018, AOR-019 |
| `/v1/tenancy/workspaces` | `crates/plaesy/interface/http/src/tenancy.rs:16` | `interface/http/src/http_test.rs` | 75 rows; e.g. AOR-019, AOR-057, AOR-059, AOR-170 |
| `/v1/tenancy/bootstrap` | `crates/plaesy/interface/http/src/tenancy.rs:11` | `interface/http/src/http_test.rs` | 2 rows; e.g. OBT-262, PPC-163 |
| `/v1/tenancy/authorize` | `crates/plaesy/interface/http/src/tenancy.rs:21` | `interface/http/src/http_test.rs` | 7 rows; e.g. HRM-009, HRM-390, HRM-457, NMB-572 |
| `/v1/tenancy/super-admins` | `crates/plaesy/interface/http/src/tenancy.rs:12` | `interface/http/src/http_test.rs` | no match |

## E. ACP methods

| Method | Evidence | Tests | Matching audit rows |
|---|---|---|---|
| `initialize` | `interface/acp/src/lib.rs:225` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/new` | `interface/acp/src/lib.rs:233` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/load` | `interface/acp/src/lib.rs:234` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/prompt` | `interface/acp/src/lib.rs:235` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/cancel` | `interface/acp/src/lib.rs:None` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/update` | `interface/acp/src/lib.rs:597` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |
| `session/request_permission` | `interface/acp/src/lib.rs:467` | `interface/acp/src/acp_test.rs` | 26 rows; e.g. AOR-072, AOR-077, AOR-080, CRA-063 |

## F. Crates and test-function counts

| Crate | Test functions |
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

## G. Verified mapping (Plaesy surfaces to audit rows)

This list contains only matches whose evidence has been read: evidence notes in the inventories (`sebagian`), per-row checks (new `ada` and `sebagian`), or caller checks. The keyword column in sections A to F has not been verified and is not counted here.

| Plaesy surface | Audit rows (status) | Plaesy evidence |
|---|---|---|
| `plaesy approvals` | ORC-447, CRA-008, HLD-042, HRM-453, NMB-176, ORC-373 (sebagian) | `interface/cli/src/cli/approvals.rs:9,28-31`; `domain/workflow/src/policy/approvals_test.rs` |
| `plaesy tasks` (claim) | ORC-446, AOR-136, PPC-029 (sebagian) | `support/tasks/src/tasks/claim.rs`; `claim_test.rs` |
| `plaesy tasks` (board, status folders) | HRM-218, HRM-428, HRM-429 (sebagian) | `interface/cli/src/cli/tasks.rs:59`; `support/tasks/src/tasks/mod.rs` |
| `plaesy tasks` (issues: parent, label, depends) | PPC-041, PPC-044, PPC-047, OPN-006, OPN-017, OPN-021, NMB-366 (sebagian) | `support/tasks/src/tasks/issue.rs`; `issue_test.rs`; `tasks_issue_test.rs` |
| `plaesy tasks validate` / `plaesy tasks` (CLI) | NMB-523, NMB-660, NMB-661, PPC-184 (sebagian) | `interface/cli/src/cli/tasks_create_test.rs`; `tasks_test.rs` |
| `plaesy relay` (inbox, send, ack) | ORC-360, ORC-361, ORC-443, ORC-444, OBT-036, OBT-037, OBT-039, OBT-040, NMB-195, AOR-161 (sebagian) | `adapter/relay/src/relay.rs:93-94,220,195-430`; `relay_test.rs` |
| `plaesy automation` | AOR-149, AOR-150, AOR-152 (sebagian); AOR-153 (ada) | `interface/cli/src/cli/automation.rs:28,168`; `automation_test.rs:46-47` |
| Memory schedule (`plaesy memory schedule`) | AOR-156, HLD-205, ORC-448 (sebagian) | `adapter/memory/src/schedule/mod.rs`; `schedule_test.rs` |
| `plaesy sessions` | AOR-035, NMB-007 (sebagian) | `support/common/src/sessions.rs`; `sessions_test.rs` |
| `plaesy harness` | AOR-082..AOR-121 (sebagian, registration only) | `support/common/src/harness.rs`; `harness_test.rs` |
| `plaesy doctor` | AOR-003 (sebagian) | `interface/cli/src/cli/doctor.rs`; `doctor_test.rs` |
| `plaesy install` / `uninstall` / `update` | HRM-260, HRM-261, HRM-477, HRM-478, HRM-601, PPC-180 (sebagian) | `support/common/src/installer.rs`; `installer_test.rs`; `plaesy/tests/install_e2e.rs` |
| `plaesy memory` (MCP tools) | HRM-041, HDR-038, OBT-104, OBT-105, OPN-210, NMB-533 (sebagian) | `adapter/memory/src/mcp/mod.rs`; `mcp_test.rs` |
| `plaesy memory search` (hybrid) | HDR-041, OPN-071, NMB-431, NMB-448, NMB-584 (sebagian) | `adapter/memory/src/search/ranking.rs:50-51`; `search_test.rs` |
| `plaesy memory` (notes, wiki, backlinks) | NMB-309, NMB-310, OPN-143, OPN-144, OPN-148 (sebagian) | `adapter/memory/src/notes/`; `mcp_test.rs:222` |
| `plaesy memory hygiene` | HRM-267, NMB-536 (sebagian) | `adapter/memory/src/hygiene/secrets.rs`; `hygiene_test.rs` |
| Model adapters (`plaesy delegate`) | DSH-047, DSH-048, OBT-095, OBT-097, HRM-325, HRM-326, HRM-327, HRM-473, CRA-070, CRA-071, NMB-110, NMB-111, HLD-054 (sebagian) | `adapter/model-openai-tools`, `model-anthropic-tools`, `model-ollama` (one test per adapter) |
| Provider chain and retry | HRM-196, HRM-320, DSH-045 (sebagian) | `support/loop/src/delegate/providers.rs:50`; `retry.rs:39` |
| `plaesy acp` | DSH-133, HRM-241, HRM-399 (sebagian) | `interface/acp/src/lib.rs`; `acp_test.rs` |
| `plaesy mcp` (document server) | HRM-243, HRM-395, CRA-089 (sebagian) | `interface/mcp/src/lib.rs`; `mcp_test.rs` |
| Plugins (capability grants) | HRM-378, NMB-397 (sebagian) | `plugin/sdk/src/lib.rs:4,97`; `sdk_test.rs` |
| Secret redaction and audit export | PPC-082, PPC-161, PPC-162 (sebagian) | `domain/identity/src/secrets/mod.rs`; `secrets_test.rs:4`; `authz/export.rs` |
| Authz (library, no caller in CLI/HTTP) | OPN-161, OPN-163, OPN-164, OPN-165, OPN-166, NMB-381, NMB-269, HLD-233 (sebagian) | `domain/identity/src/authz/authz_test.rs:13,27` |
| Usage and daily budget per provider | PPC-126, ORC-449 (sebagian) | `support/loop/src/delegate/usage.rs:210,228`; `adapter/runtime/src/runtime/usage.rs` |
| `plaesy remote` (health) | HDR-027 (sebagian); OPN-310 (sebagian) | `interface/cli/src/cli/remote.rs:217`; `interface/http/src/http_test.rs` |
| `plaesy trim` (log) | HDR-007, HDR-043 (sebagian) | `support/common/src/trimmer/layer1.rs`; `stats.rs` |
| `plaesy reach` (web) | HRM-422 (sebagian) | `support/analysis/src/reach/adapters/social.rs`; `social_test.rs` |
| `plaesy images` | HRM-417 (sebagian) | `support/common/src/imagegen.rs`; `imagegen_test.rs` |
| `plaesy loop` | HRM-364, DSH-073, NMB-209, NMB-210 (sebagian) | `support/loop/src/loop_run/`; `driver_test.rs`; `stophook_test.rs` |
| `plaesy delegate` (one prompt) | HRM-192 (sebagian) | `interface/cli/src/cli/delegate.rs` |
| Chat: `/quit`, `/exit` | HRM-172 (ada) | `interface/cli/src/cli/chat_test.rs:420-421,484` |
| Chat: `/compact` | DSH-061 (sebagian) | `chat_test.rs:803-810,871-877` |
| Chat: `/resume` and session history | HRM-100, HRM-463, NMB-007 (sebagian) | `interface/cli/src/cli/chat_history.rs`; `chat_history_test.rs` |
| Document validation (docx, pptx) | WRD-377, DCK-005 (sebagian) | `support/analysis/src/validate/docx.rs`; `pptx.rs` |
| Codegen (CSS, Swift, Compose, Flutter not present) | FGC-178 (sebagian) | `adapter/codegen-*` |
| SQLite: migration on open | OPN-315, NMB-603 (sebagian); CRA-100, CRA-101 (sebagian, needs review) | `adapter/sqlite/src/sqlite_test.rs` |
| Replica sync | NMB-331 (sebagian) | `adapter/sync/src/sync_test.rs` |
| Notifications (client) | ORC-451 (sebagian, no test according to the agent-orchestrator notes) | `interface/client/src/state/notifications.rs` |
| `plaesy memory remember` | HLD-197 (sebagian) | `crates/plaesy/adapter/memory/src/mcp/mcp_test.rs:348` (`remember_creates_indexed_note_and_never_overwrites`); `crates/plaesy/adapter/memory/src/cli/definitions.rs:326` (`Remember`). Notes are saved by an explicit command, not by speech or a form. |
| `plaesy memory forget` | HLD-201 (sebagian) | `crates/plaesy/adapter/memory/src/cli/cli_test.rs:163` (`forget_requires_confirmation_and_a_structured_reason`); `crates/plaesy/adapter/memory/src/lifecycle_test.rs:44` (`forget_writes_a_synced_tombstone_and_structured_audit_without_note_content`). No "forget that ..." phrase in chat. |
| `plaesy triage` | AOR-014 (sebagian) | `crates/plaesy/interface/cli/src/cli/triage.rs:1-2` (module doc: nothing is sent; every line goes through the redactor); `crates/plaesy/interface/cli/src/cli/triage_test.rs:42` (`a_token_in_a_note_is_redacted_before_output`). No agent drafts the report and there is no `[y/N]` confirmation. |
| `plaesy notify` (kinds) | AOR-157 (sebagian) | `crates/plaesy/support/common/src/notify.rs:22-30` (`Kind`: input needed, merge ready, merged, closed); `crates/plaesy/support/common/src/notify_test.rs:6` (`add_then_list_keeps_all_four_kinds`) and `:80` (`store_survives_reopen_and_reads_missing_file_as_empty`). Records are added by hand; PR events do not create them. |
| `plaesy notify` (read, clear) | AOR-158 (sebagian) | `crates/plaesy/support/common/src/notify_test.rs:24` (`mark_read_keeps_the_record`) and `:36` (`remove_one_and_all`). Marking as read is an explicit command, not something that happens when a panel opens. |
| `plaesy export` (tasks as CSV) | OPN-064 (sebagian) | `crates/plaesy/support/common/src/export.rs:107` (`tasks_csv`); `crates/plaesy/support/common/src/export_test.rs:66` (`task_csv_header_follows_column_order`). Columns are fixed; there is no column selection and no description option. |

## H. Plaesy capabilities with no verified match (outside the audit catalogue)

These are Plaesy surfaces that have no audit row with verified evidence. This does not mean no audited product has them: section A shows keyword candidates that have not yet been read.

- CLI commands: `advisor`, `decisions`, `dashboard`, `init`, `gateway`, `agent` (serve), `server`, `security`, `files` (claim and watch), `workspace`, `export`, `telemetry`, `voice` (parse only), `skills` (local sync), `import`, `openapi`, `analyze`, `version`, `status`, `onboard`, `chat-schedule`, `audit` (list), `triage` (diagnostic bundle), `projects` (except AOR-017, which is partial), `notify` (only ORC-451, which is disputed), `codegen` (except FGC-178).
- MCP tools: `memory_archive`, `memory_backlinks`, `memory_curate`, `memory_fingerprint`, `memory_hygiene`, `memory_missing`, `memory_resolve_gap`, and `memory_stats` have not been mapped one by one to rows. `memory_search`, `memory_remember`, and `memory_update` are covered in section G.
- HTTP routes: `/v1/codegen/flow/{lang}`, `/v1/documents/{kind}`, `/v1/validate`, `/v1/openapi`, `/v1/ready`, and the `/v1/tenancy/*` routes (except the effect on `/v1/health`).
- Crates with no match: `support/designlint`, `support/mdlint`, `support/collab`, `adapter/design-ir`, `adapter/http-client`, `adapter/pty` (terminal), `adapter/codegen-go`, `adapter/codegen-js`, `adapter/codegen-rust`, `adapter/codegen-sql`, `adapter/import-code-*`, `adapter/import-sql`, `adapter/import-tasks`, `domain/flow`, `domain/api`, `domain/data`, `domain/design`, `dto`, `kernel`, `service`, `interface/ws`, and `interface/client` (except preferences).
- ACP methods: `initialize`, `session/new`, `session/load`, `session/prompt`, `session/cancel`, `session/update`, `session/request_permission` have no separately verified audit row. `acp` is covered in section G.
