# Missing features in Plaesy for capabilities that already exist

This file records capabilities that should exist because Plaesy already has a related module or command. These capabilities do not have to exist in any competitor product. The severity scale, evidence labels, and IDs are defined in the [gaps README](README.md#findings-in-plaesy). Observations are not in the table.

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
| FTR-RELAY-001 | `crates/plaesy/adapter/relay/src/relay.rs:650` (`release_claim`), `crates/plaesy/interface/cli/src/cli/relay.rs:21-56` (Send, Inbox, Wait, Claim, Ack) | A consumer that claimed a message dies. The claim is held until the lease expires (default 300 seconds). | Capability: `release_claim` exists in the domain and is used through the agent HTTP API (`interface/cli/src/cli/agent_http.rs:129,568-580`), but `plaesy relay` has no release command. | 1 | source-reviewed | open | Add `plaesy relay release` that uses the claim token, in line with `ack`. |
| FTR-AUTOMATION-001 | `crates/plaesy/interface/cli/src/cli/automation.rs:45-97` (`Action` variants), `:316-327` (`remove` deletes `.runs.jsonl`) | The user wants to change an automation's schedule or prompt. | Capability: `pause` and `resume` exist, but the definition cannot be changed. The user has to run `rm` and then `create`, and `rm` deletes the run history. | 2 | source-reviewed | open | Add `automation edit` that keeps the run history and validates the schedule the same way `create` does. |
| FTR-AUTOMATION-002 | `crates/plaesy/interface/cli/src/cli/automation.rs:97-100` (`RunDue { path }`) | The user wants to see which automations are due without queueing them. | Capability: `run-due` queues immediately and sets `last_run`. There is no preview. | 1 | source-reviewed | open | Add `--dry-run`, which computes the list without writing anything. |
| FTR-RELAY-002 | `crates/plaesy/adapter/relay/src/relay.rs:737` (`purge_completed`) | Completed relay messages pile up in `relay.sqlite`. | Capability: `purge_completed` exists in the domain, but no caller in `crates/plaesy` outside `relay.rs` (searched by function name). | 1 | source-reviewed | open | Expose it as `plaesy relay purge --older-than <duration>`, or schedule the cleanup in `run-due`. |
| FTR-AUTHZ-001 | `crates/plaesy/domain/identity/src/authz/mod.rs:86-118` (`check`, `decide`). No caller in `crates/plaesy` outside the tests (searched by function name). | A tool request, run start, or cancel in the binary. | Capability: grants and denials exist in the domain, but nothing in the binary calls `check`, so they are not enforced anywhere. | 2 | source-reviewed | open | Call `authz::check` at the tool and run entry points, or state in the docs that authz is library-only until it is wired. |
| FTR-AUTHZ-002 | `crates/plaesy/domain/identity/src/authz/mod.rs:57-70` (`AuditLog` is a `Vec` in memory), `crates/plaesy/domain/identity/src/authz/export.rs:8` (export only). | The process restarts. All decisions recorded in the log are gone. | Capability: the module doc says every decision is recorded in an append-only audit log. Nothing persists the log. | 2 | source-reviewed | open | Append each decision to a durable run log (the `RunLog` in `adapter/runstore` already provides this). |
| FTR-AUTHZ-003 | `crates/plaesy/domain/identity/src/authz/mod.rs:112-118` (`Submit`, `Start`, `MessageSend`, `Cancel` return `Ok` for any registered principal in the project). | A principal in the project cancels or starts a run that another principal owns. | Capability: cancel and start should be limited to the run owner or a role. The decision does not receive the run owner, so it cannot check one. | 2 | source-reviewed | open | Pass the run owner into `decide` and deny `Cancel` and `Start` for principals who are neither the owner nor a role that allows it. |
| FTR-UI-001 | `.plaesy/decisions/0011-client-structure.md:13,22,28,109-110` (features `desktop` and `mobile`). `crates/plaesy/interface/client/Cargo.toml:14-15` (`desktop = []`, `mobile = []`, both empty on `main`). `crates/plaesy/interface/client/src/platform/` contains only `web/` and `mod.rs` on `main`. Scaffolding exists only on `ao/client-s10` (commits `ee96595c`, `529c9805`) and `ao/client-s11` (commit `97e4b8d9`). PR #19 merged into `ao/client-s4b` and PR #22 merged into `ao/client-s10` (checked with `gh pr view`). `origin/main` is `aa54a183`, which does not contain either commit. | Source: permintaan pemilik. The owner requires desktop and mobile clients. | Capability: the desktop and mobile targets exist in the decision record, but their code is not on `main`. `.plaesy/plan/plaesy-client-parity/plan.md:42-43` says "belum" while lines 111-112 say S10 and S11 are done, so the plan contradicts itself. | 2 | source-reviewed; PR state documented (`gh pr view`, MERGED) | open | Merge `ao/client-s10` and `ao/client-s11` into `main`, or re-target PR #19 and #22. Keep one status in plan.md. Mobile also needs the offline-network decision recorded in plan.md:50. |

## Observations (not gaps, not in the table)

- Relay uses expiring leases. A claim whose lease has expired returns to `menunggu`. This is correct behaviour. The only thing missing is a way to release a claim earlier (FTR-RELAY-001).
- Deleting a notification by ID already exists. `notify clear --id` (`interface/cli/src/cli/notify.rs:37-42`) covers the need that was suspected to be missing.
- Relay HTTP open mode is limited to loopback. `interface/cli/src/cli/remote.rs` refuses a non-loopback bind without a token (`validate_config`). In open mode, any local process can act as any sender, which matches the local trust model.
