# Spec: first replacement vertical slice (agent execution)

Status: approved by the product owner on 2026-11-19. Owned paths in section 9 were assigned to their tasks on the same date. Delegated cohort, success, incumbent baseline, NFR and cutover decisions are in `docs/platform/decisions.md` (Delegated decisions, 2026-11-19); they are revocable, not personal owner approval. Remaining questions not listed there stay UNKNOWN.
Parent: `.plaesy/spec/plaesy-agent-platform/spec.md` (requirements R2–R7, R9).
Task: `critical_feature-specify-first-replacement-vertical-slice`.

## 1. Decisions applied

Recorded by the product owner on 2026-11-19 (`docs/platform/decisions.md`):

- Workflow: agent execution and learning.
- Deployment profile: shared self-hosted. Local-first and offline rules from `docs/platform/product.md` still apply. Remote trust boundaries are defined in this spec.
- Runtime: deterministic fake adapter first, then a bounded native runtime. External harnesses (Claude Code, Codex) are not enabled in this slice.
- Identity: single organization. Agent principals are scoped per project, with grants and revocation.

## 2. Actors

- **Operator:** a human who owns the project. Submits tasks and cancels runs. Read-only inspection of run state through the CLI.
- **Agent principal:** an authenticated identity bound to one project, holding explicit grants (project, task, tool).
- **Controller:** the Plaesy service that persists tasks and runs, enforces policy, and drives the adapter.
- **Adapter:** the replaceable execution backend. The first adapters are the fake adapter and the bounded native runtime.
- **Recipient agent:** another principal in the same project that receives messages in the shared profile.

## 3. Scope and non-goals

In scope: one agent-execution task submitted by a principal, executed through an adapter, with its state persisted and recovered. Messages between principals in the same project, with truthful delivery state. Policy checks, budgets, cancellation, audit, and secret redaction for the run.

Out of scope for this slice:

- External harness backends and any real external side effect. Tests use synthetic fixtures only.
- Multi-tenant hierarchy, cross-organization sharing, and cross-host delivery beyond the single shared service.
- Workspace isolation for concurrent writers (R8, lane G). This slice has a single writer per run. A later slice must add it before parallel writers exist.
- Operator UI and full R10 controls. Only read-only state inspection is included.
- Production data, migration, and cutover (R11, R13).

## 4. Task and run state machine

A task has one or more runs. Each run has a stable `run_id`, an attempt number, and an append-only event log. The state changes only when an event is persisted.

Run states: `queued` → `running` → `succeeded` | `failed` | `timed_out` | `cancelled`. On restart, a run found in `running` becomes `interrupted`. An interrupted run is re-queued as a new attempt only while attempts remain under the retry policy.

- Retry policy: maximum 3 attempts per task. **Proposed default, owner to confirm.** It is a design parameter, not a product threshold.
- Each side-effecting step carries an idempotency key and is recorded in a side-effect ledger before and after the call. A replacement attempt reads the ledger first and does not repeat a completed step.
- Practice basis: queues deliver at least once, so duplicates must be expected. Effective exactly-once comes from at-least-once delivery plus idempotent effects, not from the transport. Code after the last durable boundary is treated as re-runnable. Sources: [hackernoon: idempotency before checkpoints](https://hackernoon.com/durable-agent-workflows-need-idempotency-before-they-need-checkpoints), [gravitee: workflow engine patterns for AI agents](https://gravitee.io/corpus/gen-1286/workflow-engine/workflow-engine-patterns-for-reliable-long-running-ai-agent-processes-retries-compensation-and-timeouts.html), [Conductor: durable execution](https://docs.conductor-oss.org/architecture/durable-execution). These are practitioner sources, not standards.

## 5. Delivery semantics (shared profile)

Message states: `queued`, `accepted`, `acknowledged`, `failed`, `unknown`. Recipient states: `active`, `busy`, `offline`, `expired`, `terminated`.

- The service never reports a message as read, and never reports a session as woken, without receiver evidence.
- A message carries an idempotency key. Duplicate delivery produces one effect; the second delivery returns the stored result.
- A lost acknowledgement leaves the state `unknown` until the sender gets evidence. Retries reuse the same key.

## 6. Permissions, budgets, and audit

- Every action (submit, start, tool request, message send, cancel) checks the principal's grant at the time of the action. A revoked grant takes effect on the next action.
- A denied action has no side effect. The denial is an audit event with the correlation IDs.
- Budgets: a step budget and a time budget per run. Exceeding either ends the run as `failed` with reason `budget_exceeded`. **The numeric values are owner-defined and UNKNOWN until set.**
- The external-effect flag is off in this slice. An adapter attempt at an external call is blocked and recorded.
- Secrets are referenced by name. Raw values are never written to events, logs, or exports.

## 7. Requirements and acceptance scenarios

Each scenario is Given / When / Then. The test prefix is the focused test filter (`cargo test --locked <prefix>`).

| ID | Req | Scenario | Test prefix |
| --- | --- | --- | --- |
| VS-01 | R3 | Given principal P with grant for project X and tool T, when P submits a task, then a task and run `attempt 1` are persisted in `queued`, with an event and stable IDs. | `task_run` |
| VS-02 | R3, R4 | Given a queued run, when the fake adapter completes, then the run is `succeeded` only after an evidence artifact is stored and hash-linked. | `task_run`, `adapter_conformance` |
| VS-03 | R4 | Given the fake adapter fails, times out, or is cancelled, then the run ends in `failed`, `timed_out`, or `cancelled` with a reason, and no state is written without its event. | `adapter_conformance` |
| VS-04 | R5 | Given P lacks a grant for T, when the adapter requests T, then the request is denied before any side effect and the denial is audited. | `identity_policy` |
| VS-05 | R5 | Given a grant is revoked during a run, when the next action is attempted, then it is denied and the run ends `failed` with reason `grant_revoked`. | `identity_policy` |
| VS-06 | R9 | Given a step budget of N, when the run needs step N+1, then the run ends `failed` with reason `budget_exceeded` and no further adapter step runs. | `bounded_runtime` |
| VS-07 | R9 | Given an operator cancels a running run, then the adapter cancel is invoked and the run ends `cancelled` within the time budget. | `bounded_runtime` |
| VS-08 | R9 | Given the external-effect flag is off, when the adapter attempts an external call, then the call is blocked and recorded. | `bounded_runtime` |
| VS-09 | R3 | Given the controller is killed while a run is `running`, when it restarts, then the run becomes `interrupted`, is re-queued as a new attempt within the retry policy, and a completed step is not repeated. | `task_run`, `runstore` |
| VS-10 | R3 | Given the run log ends in a partial record, when recovery runs, then valid records are kept, the corruption is reported, and no success is reported for the torn record. | `runstore` |
| VS-11 | R6 | Given a message with idempotency key K is delivered twice, then one effect occurs and the second delivery returns the stored result. | `shared_messaging` |
| VS-12 | R6 | Given the acknowledgement of a message is lost, when the sender retries with the same key, then the state is `unknown` until evidence arrives, and no second effect occurs. | `shared_messaging` |
| VS-13 | R7 | Given a recipient is offline, expired, or terminated, when a message is sent, then the delivery state is reported truthfully and no wake or read is claimed. | `shared_messaging` |
| VS-14 | R5, R6 | Given a principal of project B, when it polls for messages, then no message from project A is visible. | `identity_policy`, `shared_messaging` |
| VS-15 | R9 | Given a synthetic secret in task input, when logs, audit events, and exports are produced, then the secret value is absent from all of them. | `approval_secret` |
| VS-16 | R3 | Given any transition or denial, then an audit event with `task_id`, `run_id`, and principal is persisted. | `task_run`, `approval_secret` |

Coverage: R2 is covered by section 1. R3 by VS-01, 02, 09, 10, 16. R4 by VS-02, 03. R5 by VS-04, 05, 14. R6 by VS-11, 12, 14. R7 by VS-13. R9 by VS-06, 07, 08, 15.

## 8. Failure injection

The fake adapter and fixtures must inject: success, denial, timeout, cancellation, crash mid-run, duplicate delivery, lost acknowledgement, restart recovery, torn log tail, and grant revocation mid-run. Each injection maps to a scenario above. Fixtures use synthetic data only.

## 9. Ownership proposal (applied only after approval)

The paths marked (new) do not exist yet. The integrator assigns them when this draft is approved. The matching tasks then drop their `OWNERSHIP-UNASSIGNED` marker.

| Task | Lane | Proposed owned paths |
| --- | --- | --- |
| `critical_feature-implement-durable-task-run-lifecycle-and-recovery` | D | src/task_run/ (new) |
| `high_feature-implement-durable-run-append-retry-torn-tail-recovery-and-shutdown-drain` | D | src/runstore/ (new) |
| `high_feature-define-runtime-adapter-and-fake-conformance-suite` | A | src/adapter/ (new), tests/adapter_conformance.rs (new) |
| `high_feature-implement-bounded-supervised-runtime-execution-and-usage-reporting` | A | src/runtime/ (new) |
| `critical_feature-implement-authenticated-agent-identity-and-policy-boundary` | B | src/identity/ (new), src/authz/ (new) |
| `high_feature-implement-approval-secret-reference-and-audit-controls` | B | src/policy/ (new), src/secrets/ (new) |
| `high_feature-add-authenticated-shared-messaging-and-session-delivery` | C | `src/relay.rs`, `src/relay_test.rs`, src/relay/ (new), `tests/relay_cli.rs` |

Integrator-only files: `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/cli/mod.rs`, `.github/workflows/ci.yml`, `rust-toolchain.toml`.

## 10. Open questions (UNKNOWN, owner and review trigger)

The cohort, success outcome, incumbent baseline, availability/latency/recovery NFRs and parallel-run duration are delegated and revocable per `docs/platform/decisions.md`; they are not UNKNOWN. Remaining open questions:

- Step/time budget values and maximum retry attempts. Owner: product/engineering; set before the first runtime test that depends on them.
- Retention/legal or compliance requirements beyond the delegated 30-day run-log/evidence default. Legal/compliance owner; before any retention claim.
- Shared profile hosting topology and backup/restore support model beyond the delegated RPO/RTO. Operations owner; before deployment qualification.
- Exact cutover and rollback authorization after the delegated two-week parallel run. Owner approval is required before incumbent shutdown, irreversible migration, or cutover.
- Exact DeepSeek Harness and Orca identity/version if those comparisons are in scope; delegated targets are recorded in `docs/platform/decisions.md` and remain revocable by observed evidence.

## 11. Exit criteria for this draft

- Owner approves this draft, or requests changes.
- Every VS scenario has a focused test name prefix that exists in code before the scenario is marked passed.
- No implementation starts until section 9 is applied.

## 12. Run control: project roles, run owner, CLI (owner decision, 2026-12-01)

Owner decision (orchestrator, cli-152): run-control grants are project roles, not tool strings. Revises section 6 for start and cancel. Cross-project access stays denied with no exception (threat T1).

### 12.1 Roles and permissions

Each principal holds at most one role in its project. Without a role it is `none`.

| Action | owner | operator | none, own run | none, another principal's run |
| --- | --- | --- | --- | --- |
| submit a run | allow | allow | allow | allow |
| start a run | allow | allow | allow | deny `not_run_owner` |
| cancel a run | allow | allow | allow | deny `not_run_owner` |
| manage roles (add, set-role) | allow | deny `not_owner` | deny `not_owner` | deny `not_owner` |
| any action, principal of another project | deny `unknown_principal` (not registered here) | same | same | same |

- The difference between owner and operator is role management only. Both control runs.
- A run with no recorded owner (a run from before this change) counts as owned by no principal: only owner and operator may start or cancel it.
- Bootstrap: `principal add --role owner` is allowed while the project has no owner. Afterwards every role change needs an owner caller.
- Denial reasons: `not_run_owner`, `not_owner`, plus the existing `wrong_project` and `unknown_principal`.

### 12.2 Run owner

- The run owner is the principal that submitted the run (VS-01).
- The owner is recorded as the first record of the run in the run log, before any state event.
- Owner is not part of the state machine. It does not change the transitions in section 4.

### 12.3 Migration of the run log

- Opening a run log with the run store (`plaesy run` commands) adds an owner record for each run that has none. The owner is empty, meaning unowned. The migration is idempotent: a second open adds nothing.
- The migration refuses to run when the log ends in a torn record. Appending after a torn tail makes the log permanently corrupt (audit BUG-RUN-001), so the operator must repair the log first.
- Existing record formats are unchanged. Old logs read the same way, with owner empty.
- Test: open a log written without owner records, check the migrated owner is empty and the state is unchanged, then open it again and check nothing was added.

### 12.4 CLI (local, one project root)

Project root is found as for other commands. Project id is the root folder name, as in `plaesy approvals`. Files, all under `<root>/.plaesy/`: `identity.json` (principals and roles), `runs.log` (run log), `audit.log` (authorization decisions).

The caller is given with `--principal <id>` or `PLAESY_PRINCIPAL`. On the local machine this identity is self-declared, not authenticated, the same trust as threat T13 open mode. Remote authentication is out of scope for this slice.

- `plaesy run submit --task <id> [--run <id>] --principal <id>`: checks submit. Creates a queued run with the caller as owner. Default run id is generated. Max attempts is 3 (proposed default, owner to confirm). Fails if the run id exists.
- `plaesy run start --run <id> --principal <id>`: checks start. Moves the run from queued to running. It records the transition only; no adapter runs.
- `plaesy run cancel --run <id> --principal <id>`: checks cancel. Moves a queued or running run to cancelled.
- `plaesy principal add <id> --role owner|operator|none --principal <id>` and `plaesy principal set-role <id> --role owner|operator|none --principal <id>`: check manage roles, except the bootstrap in 10.1.

Every command appends its decision (allowed or denied, with reason) to `audit.log`. On denial, no run changes state, the command prints the reason, and it exits with status 1. Opening the run log can still migrate it (12.3) before the check. A principal of another project is not in this project's `identity.json`, so the result is `unknown_principal`; `wrong_project` applies only when a store holds the principal under another project.

### 12.5 Scope limits

- The tool request path (FTR-AUTHZ-001) is still not wired: there is no tool dispatch surface in the binary.
- No command inspects runs. Output is the run id and its state line.
