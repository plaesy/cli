# UX gaps in Plaesy: confusing CLI and MCP flows

This file records gaps in CLI and MCP flows, error messages, and unhandled states. The principle is usability: a message should explain the state and the next step, and one concept should be named one way. The severity scale, evidence labels, and IDs are defined in the [gaps README](README.md#findings-in-plaesy). Observations are not in the table.

Code revision reviewed: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`. Date: 2026-12-01.

ID. `<KIND>-<AREA>-NNN`, where NNN is three digits starting at 001 per area. IDs are never reused. AREA is the Plaesy module area: `CHAT`, `AUTOMATION`, `RELAY`, `MEM`, `TASK`, `CLI`, `MCP`, `ACP`, `HTTP`, `IDENT`, `AUTHZ`, `RUN`, `GATEWAY`, `DASH`, `UI`.

Violations and observations. Every table row is a violation: a principle, contract, or rule is broken. An observation does not break a principle. It is recorded at the end and is not in the table.

Severity scale, 0 to 4. Derived from impact and frequency.

- 0: no problem.
- 1: small. An inconvenience or a rare case, and there is a workaround.
- 2: moderate. A flow is wrong or blocked, or data impact that can be recovered, and the workaround is unclear.
- 3: serious. Wrong results or a security exposure under a normal condition, or data loss on a normal flow.
- 4: catastrophic. Data loss or security compromise under the default configuration without user action.

If two assessors disagree, use the higher value unless there is a strong reason. This rating was made by one assessor and has not yet been reviewed.

Evidence labels. `documented` (documents or `///` comments), `source-reviewed` (code read, behaviour not run), `test-read` (test assertions read), `test-executed` (tests run with a scoped command), `runtime-verified` (behaviour observed while the program ran), `UNKNOWN` (not yet verified).

Status. `open`, `fixed`, or `won't-fix`.

| ID | Location | Trigger condition | Principle or rule violated | Severity | Evidence | Status | Recommendation |
|---|---|---|---|---|---|---|---|
| UX-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:514-515` (the message "run-due skipped: another pass is active"), `:360-395` (`PassLock`) | A `.run-due.lock` is left behind after a crash. Scheduling is silent for up to 24 hours. | Principle: a message must explain the state and the next step. The message does not say how old the lock is, where the file is, or how to remove it. | 2 | source-reviewed | open | Show the lock's age, the file path, and a command or steps to clear it when the age is more than a few minutes. |
| UX-CLI-001 | `crates/plaesy/interface/cli/src/cli/mod.rs:157,159,185` (Automation, ChatSchedule), `crates/plaesy/adapter/memory/src/schedule/mod.rs` | The user wants to schedule an agent. Three modules with similar names are available. | Principle: one concept, one name. Three schedulers (`automation`, `chat-schedule`, and the memory schedule) with no explanation of how they differ. | 1 | source-reviewed (the `///` comments in `automation.rs:45-97` and `chat_schedule.rs` were also read) | open | Write the differences between the three in `--help` and `docs/commands/`. Consider merging them if their functions overlap. |
| UX-TASK-001 | `crates/plaesy/support/tasks/src/tasks/mod.rs:419-425` (`validate` reports a frontmatter and folder status mismatch). No repair subcommand in `crates/plaesy/interface/cli/src/cli/tasks*.rs` (searched for `repair`, `fix`, `heal`). | After BUG-TASK-001, or a manual edit, `tasks validate` reports the mismatch. | Principle: a reported inconsistency should come with a way to fix it. The message names the problem but gives no next step. | 1 | source-reviewed | open | Add `tasks repair` that sets the frontmatter from the folder (or the reverse, with an explicit flag), and name it in the validate output. |
| UX-GATEWAY-001 | `crates/plaesy/interface/cli/src/cli/chat_agents.rs:222-225` (`run_relay(...).ok()` and `parse_inbox(&raw).ok()`), `:182-186` (doc comment: relay errors are ignored) | The relay database is missing or locked, or its output cannot be parsed. The gateway prints nothing and keeps running. | Principle: a background listener that stops or fails must say so, so the user knows messages are no longer arriving. | 2 | source-reviewed | open | Print one line to stderr when a poll fails, and another when polling recovers. |

## Observations (not violations, not in the table)

- An error from `run-due` does not say which automation failed. This is related to BUG-AUTOMATION-001, which records the behaviour. Fixing BUG-AUTOMATION-001 also fixes this part.
- The `hygiene --strict` error message (`crates/plaesy/adapter/memory/src/cli/dispatch.rs:73`) prints failure details to stderr before exiting. This is consistent with the stdout rule. No gap is recorded.
- The visual result of the admin web (`platform/web_admin.rs` on `ao/admin-web-journey/root`) and of the flow editor in `interface/client` was not run, so it is UNKNOWN. Its `rsx!` output escapes by default, and `orgs_visible_to` (`domain/identity/src/tenancy/mod.rs:328-340`) shows only organizations the caller belongs to, except for super admins.
