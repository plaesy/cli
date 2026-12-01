# Orca: gap analysis

- **Upstream revision:** `65c84d41101e2e6255f64155985de873fc81c902`.
- **Ledger:** [README](../../orca/README.md), no leaf table.
- **Rows:** 451. belum 437, sebagian 14. No `ada`.
- **Disposition:** agent orchestration, worktree, git, agent, configuration, CLI, remote, tasks, automation, notifications, and usage are in domain. Editor, browser, mobile, UI, computer use, and emulator are out of domain.

## Verified sebagian

| ID | Feature (short) | Plaesy evidence | Remaining gap |
|---|---|---|---|
| ORC-356 | `task-create` and `task-update`, including blocked | `support/tasks/src/tasks/mod.rs` | |
| ORC-360 | `check` takes FIFO mail; `--peek` does not consume | `adapter/relay/src/relay.rs` | |
| ORC-361 | `send` to a dispatch, run, or group | `adapter/relay/src/relay.rs` | No group address found in `relay.rs` |
| ORC-368 | `worker-stop` freezes the dispatch | `domain/workflow/src/task_run/mod.rs` | Worker control not checked yet |
| ORC-373 | `gate-create` and `gate-resolve` | `domain/workflow/src/policy/mod.rs` | |
| ORC-443 | Durable messages until acknowledged | `adapter/relay/src/relay.rs` | |
| ORC-444 | Each message is sent once | `adapter/relay/src/relay.rs` | |
| ORC-445 | Validated dispatch status transitions | `domain/workflow/src/task_run/mod.rs` | |
| ORC-446 | Exclusive task claim | `support/tasks/src/tasks/claim.rs`, `claim_test.rs` | |
| ORC-447 | Approval per action ID | `domain/workflow/src/policy/approvals.rs`, `approvals_test.rs` | Wired through `plaesy approvals` |
| ORC-448 | Recurring automation | `adapter/memory/src/schedule/mod.rs` | Memory schedule, not agent automation |
| ORC-449 | Token usage per provider | `support/loop/src/delegate/usage.rs` (daily budget at `:210,228`), `usage_test.rs` | Aggregation over other periods not checked |
| ORC-450 | `--json` to stdout | `interface/cli/src/cli/reach.rs` | `--json` coverage per command not checked |
| ORC-451 | Notifications in a fixed-capacity list | `interface/client/src/state/notifications.rs` | **No test** (agent-orchestrator notes); `notify_test.rs` evidence may fit better |

## Belum by category

| Category | Count | Disposition | Plaesy candidates or notes |
|---|---:|---|---|
| git | 51 | in domain, partial | `support/common/src/common/git.rs` |
| agent | 43 | in domain | |
| worktree orchestration | 28 | in domain, partial | `chat_subagent.rs:22` |
| editor | 28 | out of domain | |
| configuration | 27 | in domain | |
| terminal | 24 | in domain, partial | `adapter/pty` |
| remote | 24 | in domain, partial | `interface/cli/src/cli/remote.rs` |
| agent orchestration | 24 | in domain, partial | `adapter/relay`, `task_run`, `policy` |
| browser | 24 | out of domain | |
| CLI | 21 | in domain | |
| UI | 17 | out of domain | |
| external tasks | 15 | in domain | No external tracker integration |
| mobile | 15 | out of domain | |
| plugin | 11 | in domain, partial | `support/plugins`, `plugin/sdk` |
| publishing | 9 | | |
| automation | 9 | in domain, partial | `automation.rs` |
| notifications | 9 | in domain, partial | `notify.rs` |
| account | 9 | in domain | `domain/identity` (library) |
| usage | 8 | in domain, partial | `runtime/usage.rs`, `support/loop/src/delegate/usage.rs` |
| navigation | 8 | out of domain | |
| installation | 8 | in domain, partial | `installer.rs` |
| computer use | 8 | out of domain | |
| telemetry | 6 | in domain, partial | `telemetry.rs` |
| session | 6 | in domain, partial | `sessions.rs` |
| emulator | 3 | out of domain | |
| search | 2 | in domain, partial | `adapter/memory/src/search` |

## Discrepancies

- **ORC-451:** evidence with no test. Owner decision: keep `sebagian` with the `notify_test.rs` evidence, or lower it to `belum`.
- **Categories "publishing" and "account":** not broken down per row. Not analysed further.
