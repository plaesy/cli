# Plaesy gap analysis against the audited products

- Sources: the inventories `.plaesy/audits/<product>/features/README.md` and the ledgers `.plaesy/audits/<product>/README.md` for 14 products. Total 4,935 unique feature rows.
- Plaesy revision: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007` (HEAD when the analysis was made).
- Date: 2026-12-01.
- Status values used: `belum`, `sebagian`, `ada`, following the audits skill. The status tokens stay in Indonesian because they are the keys used in the inventories. Category dispositions (in or out of the Plaesy domain) are a layer of this analysis, not an audit status.
- Not: a parity claim, an approved scope, or an implementation task list. No RP or backlog mapping was made because the RP-001..046 table is not in this checkout.

## Scope

This gap analysis covers two things: a comparison of Plaesy's capabilities with 14 audited products, and findings about Plaesy itself (bugs, missing features, and UX gaps) recorded in three files, see [Findings in Plaesy](#findings-in-plaesy). This file is not a parity claim and not an implementation task list.

## Evidence boundary

- No workspace build or test was run. The main verification is based on reading code and test names (`source-reviewed` or `test-read`).
- One exception: the test `concurrent_workers_claim_a_task_only_once` was run 40 times with the scoped command `plaesy-tasks` (`test-executed`). The result is recorded as an observation in [`bugs.md`](bugs.md), not as a violation.
- `docs/platform/` is not in this checkout. `.plaesy/context.md` mentions `docs/platform/server-tenancy-auth.md`, which is also missing from this worktree. `.plaesy/spec/` and `.plaesy/plan/` are target designs and are not used as evidence of implementation.
- Ledgers: only `headroom` has a leaf table. Other products have only a summary and a crosswalk. `agent-orchestrator` and `openbot` have no ledger at all, so their analysis comes only from the inventory.

## Method

1. Recompute the status. The column parser handles escaped pipes. The raw counts in the index `.plaesy/audits.md` were corrected (see "Index notes").
2. Evidence paths. The 59 `crates/` paths cited in the inventories and notes were checked. All of them exist.
3. Test names. The function names cited in the notes (476 candidates in backticks) were searched as `fn <name>` in `crates/`. The Plaesy names cited were found. The names not found are tool names and upstream features (adb, frida, kanban, etc.), not Plaesy evidence.
4. `sebagian` and `ada` rows. Each evidence note was read. The modules named were matched with the behaviour claimed. Evidence that has no path on the row itself is under the heading "Bukti status plaesy" (hermes, nimbalyst, openproject, herald-os) or "Catatan" (openproject).
5. `belum` rows. Classified by category, not by row. For in-domain categories, a keyword search was run in `crates/` and candidates are given as `file:line`. Of the 4,733 `belum` rows, not all were checked one by one. The per-category classification is a starting point, not a verification of each row.

## Category dispositions

- In the Plaesy domain: agents, orchestration, sessions, tasks, memory, models and providers, permissions, automation, MCP and ACP, CLI, plugins, notifications, secrets.
- Out of domain: design and document editors, mobile, browser, desktop UI, computer use, reverse engineering, consumer products, and similar categories. These are not Plaesy gaps, so they are not analysed further.

## Counts per product

The "verified" column is the count after checking (see "Corrections"). For the 14 products, no `sebagian` row was downgraded to `belum`.

| Product | Unique rows | belum | sebagian | ada | Gap file |
|---|---:|---:|---:|---:|---|
| Agent Orchestrator | 191 | 139 | 51 | 1 | [agent-orchestrator.md](agent-orchestrator.md) |
| Craft Anything | 442 | 433 | 9 | 0 | [craft-anything.md](craft-anything.md) |
| DeckCraft | 366 | 365 | 1 | 0 | [deckcraft.md](deckcraft.md) |
| DeepSeek Harness | 153 | 147 | 6 | 0 | [deepseek-harness.md](deepseek-harness.md) |
| FigCraft | 239 | 233 | 6 | 0 | [figcraft.md](figcraft.md) |
| Headroom | 48 | 43 | 5 | 0 | [headroom.md](headroom.md) |
| Herald OS | 402 | 394 | 8 | 0 | [herald-os.md](herald-os.md) |
| Hermes Agent | 608 | 577 | 30 | 1 | [hermes-agent.md](hermes-agent.md) |
| Nimbalyst | 661 | 634 | 27 | 0 | [nimbalyst.md](nimbalyst.md) |
| OpenBot | 270 | 260 | 10 | 0 | [openbot.md](openbot.md) |
| OpenProject | 366 | 347 | 18 | 1 | [openproject.md](openproject.md) |
| Orca | 451 | 437 | 14 | 0 | [orca.md](orca.md) |
| Paperclip | 250 | 235 | 15 | 0 | [paperclip.md](paperclip.md) |
| WordCraft | 488 | 487 | 1 | 0 | [wordcraft.md](wordcraft.md) |
| **Total** | **4,935** | **4,731** | **201** | **3** | |

Three rows are `ada`: AOR-153 (`automation.rs:28,168`, test `automation_test.rs:46-47`), OPN-012 (test `update_preserves_unspecified_fields`), and HRM-172 (`chat_test.rs:420-421,484`).

## Corrections during verification

- NMB-006: `ada` → `sebagian`. The evidence only names the file `storage_test.rs`, with no function name. Downgraded until a test name is given.
- Harness AOR-082..121 (41 rows): kept `sebagian`, but only for the part "registered, checked on PATH, version". The claim "TUI yes, Chat yes, reviewer yes" is not supported by the code (the evidence note itself says "no spawn, TUI, chat, or reviewer"). This is recorded in the product file.
- HRM-196, HRM-320: kept `sebagian`. The provider chain exists (`support/loop/src/delegate/providers.rs:50`, `fallback_models`), but the management command `hermes fallback` does not exist.
- HRM-378: kept `sebagian`. A plugin is loaded only with a capability grant (`plugin/sdk/src/lib.rs:4,97`).
- OPN-012: kept `ada`.
- ORC-451: suspected to be overstated. The evidence points to `interface/client/src/state/notifications.rs`, which according to the agent-orchestrator notes has no test. The owner needs to decide whether the CLI `notify_test.rs` evidence fits better.

- HRM-172 (`/quit`, alias `/exit`): `belum` → `ada`. The test `chat_test.rs:420-421` checks both commands, and `chat_test.rs:484` checks that the session stops after `/exit`.
- DSH-061 (`/compact`): `belum` → `sebagian`. `chat_test.rs:871-877` checks the history summary. The option that trims large tool output is not yet tested.

## Index notes

- `.plaesy/audits.md` says "Tidak ada baris ada" and "none recorded yet". That is not correct: there are two `ada` rows.
- The `sebagian` count for Agent Orchestrator in the index was 0. The raw count from the inventory is 51. The index was corrected to 51 and points to this folder.
- Paperclip: the index records 265 rows. That includes 15 evidence-table rows that duplicate inventory IDs. The unique inventory rows are 250.

## Module wiring to the binary

AGENTS.md says the modules `identity`, `authz`, `policy`, `secrets`, and others are "not wired into the binary". Checking the callers in `interface/cli`, `interface/http`, and `service`:

- `ApprovalStore` is used in `interface/cli/src/cli/approvals.rs:9,28-31`. Wired through `plaesy approvals`.
- `Tenancy` is used in `interface/cli/src/cli/server.rs:17` and `interface/http/src/tenancy.rs:34-35`. Wired.
- `redact_text` is used in `interface/cli/src/cli/triage.rs:7`. Wired for triage.
- `authz` has no caller in any of the three locations. It is a library only. Rows that depend on it (for example OPN-161..166, NMB-381, NMB-269, HLD-233) apply only at library level.

The note "not wired" in AGENTS.md needs updating for `policy`, `secrets`, and `tenancy`. This is outside the scope of the audit.

## Cross-product themes

1. Gaps not present in the code (checked with keywords):

- A kanban board with a database. What exists: a folder-based board (`plaesy tasks board`, `interface/cli/src/cli/tasks.rs:59`).
- PR/SCM integration. What exists: preparing PR text without network access (`support/common/src/common/git.rs:171,263`).
- Orchestrated worktrees per agent. What exists: `/subagent` creates a separate worktree (`interface/cli/src/cli/chat_subagent.rs:22`).
- A cost budget per company or project. What exists: a daily budget per provider (`support/loop/src/delegate/usage.rs:210,228`) and a usage counter (`adapter/runtime/src/runtime/usage.rs`).
- Gantt, board, time tracking, budget, and work-package attachments (OpenProject). Checked in the openproject notes.
- External tracker integration (Linear, Jira). Keywords matched in two files, but there is no integration. Those files were not read further.

Candidates not yet counted in the inventory. These are not new status claims. Each candidate needs a test per behaviour before it can be raised.

- `chat_subagent.rs` (worktree), `tasks board` (`tasks.rs:59`), `memory_backlinks` (`adapter/memory/src/mcp/mod.rs:363`, tested by `mcp_test.rs:222`), `notify.rs` (durable notifications), `dashboard.rs` (static HTML), `gateway.rs` (local listener), `skills.rs` (copy skills between providers), `triage.rs` (diagnostic bundle), `voice.rs` (parsing only, no audio), `images.rs` (one backend), `chat_tools.rs:475` (web_search in chat).

Existing CLI surface. The subcommands in `interface/cli/src/cli/mod.rs:97-195` cover approvals, audit, security, gateway, notify, skills, dashboard, voice, triage, harness, automation, delegate, loop, reach, install/update/uninstall, acp, mcp, and remote. Many `belum` rows in CLI categories may be raised after each command is checked against its tests.

## Coverage

This section states how far each `belum` row was checked. Two methods were used and are reported separately.

Per-row checks. Done for 699 `belum` rows in in-domain products that have an identifier in backticks (agent-orchestrator 71, hermes-agent 419, openbot 95, deepseek-harness 98, headroom 16). Each identifier was searched exactly in `crates/plaesy//*.rs`, distinguishing source from tests. The results are in `cek-belum-per-baris.tsv`:

| Result | Rows | Meaning |
|---|---:|---|
| identifier not present | 516 | None of the row's identifiers appear in `crates/`. This is negative evidence for the name, not for the capability. |
| only a common word or flag | 108 | The identifier matches, but only with words such as `list`, `all`, `--json`. Not evidence. |
| reviewed at identifier level | 73 | A specific identifier matched. The full row text was not read. All remain `belum`, with the reason per row in the TSV. |
| status raised | 2 | HRM-172 to `ada`, DSH-061 to `sebagian`, with test evidence. |

Per-row total: 699 rows, of which 697 remain `belum`.

Per-category checks. The other rows were not checked one by one. For the products below, the `belum` status is stated per category, with the disposition and candidates in each product file:

| Group | Products | `belum` rows |
|---|---|---:|
| In domain, without identifiers in backticks | agent-orchestrator 68, hermes-agent 159, openbot 165, deepseek-harness 50, headroom 27, nimbalyst 634, orca 437, paperclip 235 | 1,775 |
| Out of domain or mixed | herald-os 394, openproject 347, craft-anything 433, deckcraft 365, figcraft 233, wordcraft 487 | 2,259 |

Overall total: 697 (per row) + 1,775 + 2,259 = 4,731 `belum` rows.

Mapping of the Plaesy surface. The Plaesy capability inventory is in [`plaesy-inventaris.md`](plaesy-inventaris.md): 62 top-level CLI commands, 201 subcommand variants, 16 memory MCP tools, 4 document tools, 14 HTTP routes, 7 ACP methods, and 49 crates with 2,247 test functions. Section G there lists the mappings whose evidence was read. Six were added in this pass (AOR-014, AOR-157, AOR-158, HLD-197, HLD-201, OPN-064). Sections A to F are keyword candidates only.

## Finding rules

These apply to `bugs.md`, `missing-features.md`, and `ux.md`. The full rules for authors are in the audits skill, `references/gaps.md`.

- ID. `<KIND>-<AREA>-<NNN>`. KIND: `BUG`, `FTR`, or `UX`. AREA: a Plaesy module area (`CHAT`, `AUTOMATION`, `RELAY`, `MEM`, `TASK`, `CLI`, `MCP`, `ACP`, `HTTP`, `IDENT`, `AUTHZ`, `RUN`, `GATEWAY`, `DASH`, `UI`). NNN is three digits starting at 001 per area. IDs are never reused.
- Table columns. `ID | Location | Trigger condition | Principle or rule violated | Severity | Evidence | Status | Recommendation`. Location is `file:line` or a test name.
- Violations and observations. Every table row breaks a principle, a contract, or a rule named in the Principle column. Anything that breaks no rule is recorded in the Observations section, not in the table.
- Severity scale 0 to 4. Derived from impact and frequency. If two assessors differ, use the higher value unless there is a strong reason, written in the row. The definition of each level is in the header of each file.
- Evidence labels. A claim gets the highest label reached, in order from lowest to highest: `documented`, `source-reviewed`, `test-read`, `test-executed`, `runtime-verified`. `UNKNOWN` if not yet verified.
- Status. `open`, `fixed`, or `won't-fix`. `fixed` requires a passing test recorded in the Evidence column.

## Findings in Plaesy

Findings about Plaesy itself, split by kind.

- [`bugs.md`](bugs.md) (BUG): 16 violations (severity 3, 2, 1, 2, 1, 3, 1, 1, 1, 1, 2, 1, 3, 2, 2, 2), 9 observations.
- [`missing-features.md`](missing-features.md) (FTR): 8 violations (severity 2, 1, 1, 1, 2, 2, 2, 2), 3 observations.
- [`ux.md`](ux.md) (UX): 4 violations (severity 2, 1, 1, 2), 3 observations.

## Retired IDs

The first scheme used `PLB`, `PLF`, and `PLX`, and the area `AUTO`. Those IDs are retired and are not used again. This mapping comes from the commit history `52886a5c` and `dac2e938`.

| Old ID | Current ID | Note |
|---|---|---|
| PLB-001 | BUG-CHAT-001 | |
| PLB-002 | BUG-AUTOMATION-001 | |
| PLB-003 | BUG-AUTOMATION-002 | |
| PLB-004 | BUG-AUTOMATION-003 | |
| PLB-005 | (none) | Observation in `bugs.md`: flaky test, not reproduced |
| PLF-001 | FTR-RELAY-001 | |
| PLF-002 | FTR-AUTOMATION-001 | |
| PLF-003 | FTR-AUTOMATION-002 | |
| PLF-004 | FTR-RELAY-002 | |
| PLX-001 | UX-AUTOMATION-001 | |
| PLX-002 | UX-CLI-001 | |
| PLX-003 | BUG-MEM-001 | Reclassified: violation of a library convention, not UX |
| BUG-AUTO-001..003 | BUG-AUTOMATION-001..003 | Area `AUTO` replaced by `AUTOMATION` |
| FTR-AUTO-001..002 | FTR-AUTOMATION-001..002 | Area `AUTO` replaced by `AUTOMATION` |
| UX-AUTO-001 | UX-AUTOMATION-001 | Area `AUTO` replaced by `AUTOMATION` |

## Decisions for the owner

1. Is PR/SCM integration (creating PRs, CI status) within Plaesy's scope? Currently only PR text is prepared.
2. Should `authz` be wired into the CLI? That decides the status of about 8 OPN, NMB, and HLD rows.
3. Should out-of-domain categories stay recorded as inventory, or be moved to an archive?
4. The RP-001..046 table is not in this checkout. The RP and backlog mapping is postponed until that table is available.
