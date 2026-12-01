# Bugs in Plaesy: violations of contracts or invariants

This file records behaviour that violates a contract, an invariant, or a convention written in the code or in AGENTS.md.

Code revision reviewed: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007` (`crates/` has not changed since then). Date: 2026-12-01.

**ID.** `<KIND>-<AREA>-NNN`, where NNN is three digits starting at 001 per area. IDs are never reused. AREA is the Plaesy module area: `CHAT`, `AUTOMATION`, `RELAY`, `MEM`, `TASK`, `CLI`, `MCP`, `ACP`, `IDENT`, `AUTHZ`, `RUN`.

**Violations and observations.** Every table row is a violation: a principle, contract, or rule is broken. An observation does not break a principle. It is recorded at the end and is not in the table.

**Severity scale, 0 to 4.** Derived from impact and frequency.

- 0: no problem.
- 1: small. An inconvenience or a rare case, and there is a workaround.
- 2: moderate. A flow is wrong or blocked, or data impact that can be recovered, and the workaround is unclear.
- 3: serious. Wrong results or a security exposure under a normal condition, or data loss on a normal flow.
- 4: catastrophic. Data loss or security compromise under the default configuration without user action.

If two assessors disagree, use the higher value unless there is a strong reason. This rating was made by one assessor and has not yet been reviewed.

**Evidence labels.** `documented` (documents or `///` comments), `source-reviewed` (code read, behaviour not run), `test-read` (test assertions read), `test-executed` (tests run with a scoped command), `runtime-verified` (behaviour observed while the program ran), `UNKNOWN` (not yet verified).

**Status.** `open`, `fixed`, or `won't-fix`.

| ID | Location | Trigger condition | Principle or rule violated | Severity | Evidence | Status | Recommendation |
|---|---|---|---|---|---|---|---|
| BUG-CHAT-001 | `crates/plaesy/interface/cli/src/cli/chat_tools.rs:457-464` (`web_fetch`), `crates/plaesy/support/common/src/chat_webhook.rs:76` | The `--tools --web` flag is on. The model calls `web_fetch` on a public `https` URL that redirects to `http://127.0.0.1/...` or to a private address. | Invariant: the URL is checked (`https` for any host, `http` only for loopback). Webhook rule: the implementation does not follow redirects. The check runs only once at the start, and `ureq` follows redirects by default. | 3 | source-reviewed (the default behaviour of `ureq` 3 has not been tested) | open | Turn off redirects on the `ureq` agent, or validate every hop. Add a test with a loopback server that redirects to a non-loopback address. |
| BUG-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:347-349` (`is_job_due`), `:413-421` (`run_due` loop) | One automation file contains a cron expression that cannot be parsed, for example because it was edited by hand or the parser changed. `create` validates the cron (`:187`), so this happens only through an edit. | Invariant: one broken definition does not stop other automations. `run_due` uses `?` inside the loop. | 2 | source-reviewed | open | Catch the error per automation, record its name, and continue with the next automation. |
| BUG-AUTOMATION-002 | `crates/plaesy/interface/cli/src/cli/automation.rs:406-439` (`run_due`), caller `:514` | `save` or `append_run` fails on the second automation. The first automation is already recorded and its `last_run` is already saved. | Invariant: runs that were already recorded must be visible to the user. `run_due` returns `Err` without a partial result list. | 1 | source-reviewed | open | Return the partial results together with the error, or print the results before the error. |
| BUG-AUTOMATION-003 | `crates/plaesy/interface/cli/src/cli/automation.rs:32` (`LOCK_MAX_AGE` 24 hours), `:360-395` (`PassLock`) | The `run-due` process is killed (SIGKILL or forced termination) while a pass is running. `Drop` does not run and `.run-due.lock` is left behind. | Invariant: the lock must not block scheduling longer than is reasonable. The 24-hour limit silences scheduling for a whole day. | 2 | source-reviewed | open | Store the PID and check whether the process is still alive, or use an OS lock that is released automatically when the process dies. |
| BUG-MEM-001 | `crates/plaesy/adapter/memory/src/cli/dispatch.rs:73,271`, `crates/plaesy/adapter/memory/src/config/mcp.rs:36` | `hygiene --strict` fails, or the app name in `mcp` is unknown. | AGENTS.md convention: library code returns typed errors (`thiserror`) and does not exit the process. `std::process::exit` in adapter code skips destructors and cannot be tested as a function. | 1 | source-reviewed | open | Return the error to `interface/cli`. Only `main` or the CLI layer may call `exit`. |

## Observations (not violations, not in the table)

- **Flaky test `concurrent_workers_claim_a_task_only_once`** (`crates/plaesy/support/tasks/src/tasks/claim_test.rs:30-39`). Both tests passed on the first build. Repeating the run 40 times in `plaesy-tasks` passed every time (`test-executed`, no code change). The root cause noted in `.plaesy/context.md` has not been found. No violation can be pointed to in the code.
- **`unwrap` and `expect` in library code** (81 uses). Nearly all are static regexes or marked invariants. `designlint` has no panic from user input. No violation.
- **stdout protocol output** in `interface/mcp`, `interface/acp`, and `adapter/memory/src/serve`. No `println!` on the protocol path. Only `eprintln!` in `interface/http/src/auth.rs`, which is consistent with the stdout rule.

## Checks with no findings

- `unwrap` and `expect` in library code (81 uses) are nearly all static regexes or marked invariants. `designlint` has no panic from user input.
- `claim_one` (`support/tasks/src/tasks/claim.rs:97-110`) treats a missing source as `Ok(false)` through `NotFoundIn` and `WrongStatus`.
- Relay leases expire correctly (`adapter/relay/src/relay.rs:550-590`).
- stdout messages on the protocol path (MCP, ACP, and service) do not break the rule.
