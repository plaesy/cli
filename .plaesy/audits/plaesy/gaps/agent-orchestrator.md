# Agent Orchestrator: gap analysis

- **Upstream revision:** `0d22e2cd06e95f80e18fd9b13f7df19a39a9d445`.
- **Ledger:** none. The analysis comes only from the [inventory](../../agent-orchestrator/features/README.md).
- **Rows:** 191. belum 139, sebagian 51, ada 1 (unchanged after verification).
- **Disposition:** most categories are in domain (orchestration, PR/SCM, worktree, daemon, tracker, automation). Mobile, browser, chat UI, and cloud are out of domain or partial.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| AOR-003 | `ao doctor` checks git and tmux | `interface/cli/src/cli/doctor.rs`, `doctor_test.rs` | Does not check config and DB file as upstream does |
| AOR-017 | `ao project` list, get, set-config, rm | `interface/cli/src/cli/projects.rs` (local) | No daemon route `/api/v1/projects` |
| AOR-030 | Ordered project context | `--project`, `PLAESY_PROJECT`, working directory (inventory note) | No `AO_PROJECT_ID` or `AO_SESSION_ID` yet (plaesy has no sessions) |
| AOR-035 | `sessions list` with branch and age | `support/common/src/sessions.rs`, `sessions_test.rs` | No PR, CI, review, thread, activity, or `--json` |
| AOR-136 | Task claim with lock | `support/tasks/src/tasks/claim.rs`, `claim_test.rs` | Local tasks only, not PRs |
| AOR-149 | Scheduled automation with prompt, agent, role, time zone | `interface/cli/src/cli/automation.rs` (create, ls, pause, resume, rm, runs, run-due) | No edit, no IANA time zone, no templates, no agent execution |
| AOR-150 | Five-field cron expression or RRULE | `automation.rs` uses `schedule::cron` (UTC) | Plaesy accepts ranges and steps, which upstream rejects. No RRULE yet |
| AOR-152 | A running run does not start twice; deleting an automation deletes its history | `automation.rs` (`run-due` uses a lock, records `last_run` before queueing) | No `running` status yet; deleting an automation still deletes its history |
| AOR-156 | Memory jobs on an interval | `adapter/memory/src/schedule/mod.rs`, `schedule_test.rs` (`due_only_after_the_interval`) | Not cron, RRULE, or agent prompts |
| AOR-161 | SQLite queue between agents | `adapter/relay/src/relay.rs`, `relay_test.rs` (`claim_excludes_other_consumers_and_ack_requires_current_token`) | Not a terminal session or Chat |
| AOR-082..121 (41 rows) | Harness registered | `support/common/src/harness.rs`, `harness_test.rs`; `plaesy harness ls/check` | Registration, PATH, and version only. The claim "TUI yes, Chat yes, reviewer yes" is not supported (inventory note: "no spawn, TUI, chat, or reviewer") |

Row `ada`: AOR-153 (prompt limited to 4,096 bytes). Evidence: `interface/cli/src/cli/automation.rs:28,168`; test `automation_test.rs:46-47`.

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| agent orchestration | 27 | in domain, partial | `adapter/relay/src/relay.rs:195-430` (task, input, and status); no dispatch or worker daemon yet |
| mobile | 12 | out of domain | |
| chat | 12 | in domain, partial | `plaesy chat`; see `cross-product/chat-subset.md` |
| review | 10 | in domain | No automatic per-PR review match found |
| browser | 10 | out of domain | |
| worktree | 9 | in domain, partial | `interface/cli/src/cli/chat_subagent.rs:22` (worktree per `/subagent`), not orchestration |
| daemon | 9 | in domain, partial | `interface/cli/src/cli/remote.rs:217` (`/health`); no `running.json` or `/readyz` yet |
| PR/SCM | 9 | in domain, partial | `support/common/src/common/git.rs:263` (PR text, no network) |
| configuration | 6 | in domain | |
| distribution | 6 | in domain, partial | `support/common/src/installer.rs` |
| terminal | 5 | in domain, partial | `adapter/pty` |
| projects | 5 | in domain, partial | `interface/cli/src/cli/projects.rs` (local, no daemon route) |
| tracker | 4 | in domain, partial | Local tasks only |
| automation | 4 | in domain, partial | `automation.rs` (see the verified rows above) |
| cloud | 4 | out of domain | `adapter/tenancy-postgres` is a library only |
| notifications | 3 | in domain, partial | `interface/cli/src/cli/notify.rs` (durable). `interface/client/src/state/notifications.rs` has no test |
| agent | 3 | in domain | |
| telemetry | 1 | in domain, partial | `interface/cli/src/cli/telemetry.rs` (local opt-in) |

## Discrepancies

- **Harness (41 rows):** `sebagian` only for the registration part. The TUI, chat, and reviewer claims in those rows go beyond the evidence. They need fixing in the inventory or splitting per feature.
- **AOR-150:** Plaesy's behaviour is the opposite of upstream on cron ranges and steps. The row stays `sebagian` because the five-field cron part exists, but the limit needs recording in the inventory.
- **Index:** the `sebagian` count of 0 in `.plaesy/audits.md` was wrong; it has been corrected to the raw 51.
