# Nimbalyst: gap analysis

- Upstream revision: `30482d5b719cd7609fb02645008c2f5088565ab9`.
- Ledger: [README](../../nimbalyst/README.md), bounded leaf table with 19 rows covering 22 accepted documented capability IDs; the 661-row inventory remains canonical.
- Rows: 661. belum 634, sebagian 27, ada 0. NMB-006 is `sebagian` in the inventory now (the evidence names a file, not a test function).
- Disposition: collaboration, tracker, agent, CLI, session, super loop, MCP, and AI providers are in domain. Editor, mobile, windows, navigation, themes, dictation, and license are out of domain.

## Verified sebagian

Evidence from the section "Bukti status plaesy (baris bukan `belum`)" in the [inventory](../../nimbalyst/features/README.md). All paths are relative to `crates/plaesy/`.

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| NMB-006 | Content as plain files | `adapter/memory/src/storage/storage_test.rs` (file, not function) | Downgraded from `ada`; needs a test name |
| NMB-007 | Parallel sessions can be searched and resumed | `interface/cli/src/cli/chat_history.rs`, `chat_history_test.rs` | Runs one at a time, not in parallel |
| NMB-110, NMB-111 | Anthropic and OpenAI providers | `adapter/model-anthropic-tools/src/anthropic_test.rs`, `adapter/model-openai-tools/src/openai_test.rs` | No chat UI |
| NMB-140 | Sessions resume after restart | `plaesy/tests/run_crash_recovery.rs` | These are task runs, not AI sessions |
| NMB-176 | Approvals survive restart | `domain/workflow/src/policy/approvals_test.rs` | An action-approval gate, not a tool-permission prompt |
| NMB-195 | Messages between agents | `adapter/relay/src/relay_test.rs` | Local, no UI |
| NMB-209, NMB-210 | Super loop with learnings | `support/loop/src/loop_run/driver_test.rs`, `completion_test.rs` | Uses a `learnings.md` file, not `progress.json`; no worktree per loop and no panel |
| NMB-249 | File watching | `adapter/memory/src/indexer/indexer_test.rs` | Affects the index, not an editor reload |
| NMB-269 | Audit log | `domain/identity/src/authz/authz_test.rs` | Library only (authz has no caller); append-only property not yet verified |
| NMB-309, NMB-310 | Local wiki and backlinks | `adapter/memory/src/storage/storage_test.rs`, `graph/graph_test.rs`, `mcp/mcp_test.rs` | No project syntax validation |
| NMB-331 | Replica sync | `adapter/sync/src/sync_test.rs` | No offline editing in the UI |
| NMB-366 | `depends_on` with cycle detection | `support/tasks/src/tasks/issue_test.rs` | |
| NMB-381 | Permissions per principal and per project | `domain/identity/src/authz/authz_test.rs` | Library only |
| NMB-397 | Plugin capability manifest | `plugin/sdk/src/sdk_test.rs` | |
| NMB-431, NMB-448 | Hybrid search | `adapter/memory/src/search/query.rs`, `search_test.rs` | No UI |
| NMB-523 | CLI creates tasks | `interface/cli/src/cli/tasks_create_test.rs` | The blocked and ready statuses exist in code, but their tests have not been matched |
| NMB-529 | Memory commands to write and search notes | `adapter/memory/src/cli/definitions.rs`, `cli/cli_test.rs` | No init, move, or wiki listing |
| NMB-533 | MCP server with memory tools | `adapter/memory/src/mcp/mcp_test.rs` | No tracker tools |
| NMB-536 | Link validation and memory health scan | `storage_test.rs`, `cli/cli_test.rs` | Does not check orphaned or stale pages |
| NMB-584 | Hybrid search over Markdown notes | `adapter/memory/src/search/search_test.rs` | No shortcut, and no coverage of Sessions or Trackers |
| NMB-603 | SQLite with schema migration on open | `adapter/sqlite/src/sqlite_test.rs` | No migration from PGLite |
| NMB-660 | Add tasks and reject symlinks | `support/tasks/src/tasks/tasks_test.rs` | Status movement and `tasks validate` exist in code, but their tests have not been matched |
| NMB-661 | Tasks as plain `task.md` files | `support/tasks/src/tasks/` | No UI |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| Collaboration | 66 | in domain, partial | Audit, wiki, and sync partly exist; teams and permissions do not |
| Editor | 61 | out of domain | |
| Cross-editor | 40 | out of domain | |
| Tracker system | 34 | in domain, partial | Local tasks |
| Agent mode | 32 | in domain, partial | `chat` |
| iOS mobile | 32 | out of domain | |
| CLI and remote execution | 32 | in domain, partial | No `nim` command found in `crates/`; `plaesy memory`, `tasks`, and `mcp` exist |
| Bundled extensions | 28 | in domain, partial | `adapter/memory`, `support/plugins` |
| AI providers | 18 | in domain, partial | Two adapters; Ollama is not in this list |
| Install, update, telemetry | 18 | in domain, partial | `installer.rs`, `telemetry.rs` |
| Windows and apps | 16 | out of domain | |
| Git integration | 16 | in domain, partial | `support/common/src/common/git.rs` |
| AI sessions | 14 | in domain, partial | `chat_history.rs` |
| Android mobile | 14 | out of domain | |
| File management | 14 | in domain, partial | |
| Extension system | 13 | in domain, partial | `plugin/sdk` |
| Settings | 12 | out of domain | |
| Voice mode | 12 | in domain, partial | `interface/cli/src/cli/voice.rs`, parsing only |
| Git worktree | 11 | in domain, partial | `chat_subagent.rs:22` |
| Workstream | 11 | in domain | |
| Web console | 11 | in domain, partial | `interface/cli/src/cli/dashboard.rs`, static |
| Pull request review | 11 | in domain, partial | `git.rs:263`, text only |
| Internal MCP server | 11 | in domain, partial | `interface/mcp` |
| Navigation | 9 | out of domain | |
| Custom tracker | 8 | in domain | |
| Terminal | 8 | in domain, partial | `adapter/pty` |
| Onboarding and help | 8 | out of domain | |
| Dictation | 8 | out of domain | |
| Analytics | 7 | in domain, partial | `telemetry.rs` |
| Feedback and bug reports | 6 | in domain, partial | `interface/cli/src/cli/triage.rs` |
| Tabs | 6 | out of domain | |
| Automation | 6 | in domain, partial | `automation.rs` |
| Themes | 5 | out of domain | |
| README summary | 5 | | |
| Organization messages and feedback | 5 | in domain | |
| Multi-agent and team | 5 | in domain, partial | `adapter/relay` |
| Shared links | 4 | in domain | |
| Super loop | 4 | in domain, partial | `support/loop` |
| Session kanban board | 4 | in domain, partial | `tasks board` |
| License and community | 4 | out of domain | |

## Discrepancies

- NMB-006: `ada` was written with evidence of a test file, not a function name. Downgraded.
- NMB-523, NMB-660: the evidence notes say that the blocked status or status movement exists in code, but its test has not been matched. Either could drop to `belum` if no test exists.
- Index: `.plaesy/audits.md` records 26 `sebagian` and 1 `ada`. After verification: 27 `sebagian`, 0 `ada`.
