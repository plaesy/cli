# Missing features in Plaesy for capabilities that already exist

This file records capabilities that should exist because Plaesy already has a related module or command. These capabilities do not have to exist in any competitor product. The severity scale, evidence labels, and IDs are defined in the [gaps README](README.md#findings-in-plaesy). Observations are not in the table.

Code revision reviewed: `aa54a183d063c0fe8dcaedb91e1410ab0bc3d007`. Date: 2026-12-01.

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
| FTR-RELAY-001 | `crates/plaesy/adapter/relay/src/relay.rs:650` (`release_claim`), `crates/plaesy/interface/cli/src/cli/relay.rs:21-56` (Send, Inbox, Wait, Claim, Ack) | A consumer that claimed a message dies. The claim is held until the lease expires (default 300 seconds). | Capability: `release_claim` exists in the domain and is used through the agent HTTP API (`interface/cli/src/cli/agent_http.rs:129,568-580`), but `plaesy relay` has no release command. | 1 | source-reviewed | open | Add `plaesy relay release` that uses the claim token, in line with `ack`. |
| FTR-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:45-97` (`Action` variants), `:316-327` (`remove` deletes `.runs.jsonl`) | The user wants to change an automation's schedule or prompt. | Capability: `pause` and `resume` exist, but the definition cannot be changed. The user has to run `rm` and then `create`, and `rm` deletes the run history. | 2 | source-reviewed | open | Add `automation edit` that keeps the run history and validates the schedule the same way `create` does. |
| FTR-AUTOMATION-002 | `crates/plaesy/interface/cli/src/cli/automation.rs:97-100` (`RunDue { path }`) | The user wants to see which automations are due without queueing them. | Capability: `run-due` queues immediately and sets `last_run`. There is no preview. | 1 | source-reviewed | open | Add `--dry-run`, which computes the list without writing anything. |
| FTR-RELAY-002 | `crates/plaesy/adapter/relay/src/relay.rs:737` (`purge_completed`) | Completed relay messages pile up in `relay.sqlite`. | Capability: `purge_completed` exists in the domain, but no caller in `crates/plaesy` outside `relay.rs` (searched by function name). | 1 | source-reviewed | open | Expose it as `plaesy relay purge --older-than <duration>`, or schedule the cleanup in `run-due`. |

## Observations (not gaps, not in the table)

- **Relay uses expiring leases.** A claim whose lease has expired returns to `menunggu`. This is correct behaviour. The only thing missing is a way to release a claim earlier (FTR-RELAY-001).
- **Deleting a notification by ID already exists.** `notify clear --id` (`interface/cli/src/cli/notify.rs:37-42`) covers the need that was suspected to be missing.
