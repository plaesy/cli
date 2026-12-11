# Project, Task, Run, Artifact, and Event Contract v1

Status: **ratified for the first replacement slice** (2026-12-09)

This document defines the transport-neutral contract for the first replacement
workflow. It is a design boundary for domain and test work, not a public API,
database schema, or deployment commitment. Decisions not listed as ratified
below remain `UNKNOWN`.

## 1. Scope and invariants

The contract covers one project-scoped task execution and the durable evidence
needed to explain its outcome after restart.

The implementation must preserve these invariants:

1. Every project, task, run, session, artifact, and event has a stable ID within
   its declared scope.
2. Every run is bound to exactly one project and task.
3. Every event is append-only, ordered, and correlated to its run.
4. A terminal outcome cannot be silently replaced by another terminal outcome.
5. Repeating the same idempotent command returns the stored outcome; conflicting
   reuse of an idempotency key fails closed.
6. A success requires an evidence reference; agent prose alone is not evidence.
7. Unknown external outcomes remain explicitly unknown until reconciled.
8. Unsupported persistence operations fail closed rather than being silently
   approximated by a partial facade.

## 2. Stable identity

Identifiers are opaque strings at the domain boundary and must not contain the
record delimiter `|` or a newline in the current file-log adapter.

```text
project_id       identifies the project scope
 task_id         identifies the requested task within the project
run_id           identifies one logical execution of the task
attempt          monotonically increases for retry attempts of the run
session_id       identifies the interactive/controller session, when present
idempotency_key  identifies one caller request for a protected side effect
artifact_id      identifies one persisted evidence/artifact record
event_id         identifies one append-only event
```

For the first slice, callers provide stable project/task/run/session IDs. Retry
keeps the same `run_id` and increments `attempt`; timestamps must not be the
sole source of identity.

## 3. Domain records

### Project

```json
{
  "project_id": "project-1",
  "version": 1,
  "owner": "principal-1",
  "status": "active"
}
```

### Task

```json
{
  "project_id": "project-1",
  "task_id": "task-1",
  "version": 1,
  "status": "ready"
}
```

### Run

```json
{
  "project_id": "project-1",
  "task_id": "task-1",
  "run_id": "run-1",
  "attempt": 1,
  "session_id": "session-1",
  "state": "queued",
  "idempotency_key": "request-1",
  "evidence": []
}
```

### Artifact/evidence reference

```json
{
  "artifact_id": "artifact-1",
  "run_id": "run-1",
  "kind": "acceptance-receipt",
  "sha256": "sha256:...",
  "location": "project-scoped-reference",
  "created_event_id": "event-7"
}
```

The first slice uses a durable, project-scoped artifact reference with a
SHA-256 hash. Physical backend, size limit, retention, encryption, and deletion
policy remain **UNKNOWN** until production integration is approved.

## 4. Run states and transitions

The first slice uses these explicit states:

```text
queued
running
succeeded
failed
 timed_out
cancelled
interrupted
ambiguous_external_outcome
session_closed
execution_completed
waiting_for_deferred_work
deferred_work_settled
```

`session_closed`, `execution_completed`, and `deferred_work_settled` are
lifecycle outcomes/events that must remain distinguishable in persisted records;
they must not be collapsed into a generic `succeeded` state.

Allowed core transitions:

| From | Event | To |
|---|---|---|
| queued | start | running |
| running | complete + evidence | succeeded |
| running | fail + reason | failed |
| running | timeout | timed_out |
| queued/running | cancel | cancelled |
| running | controller restart | interrupted |
| interrupted | retry | queued, with incremented attempt |
| interrupted | unresolved external result | ambiguous_external_outcome |
| running | session close | session_closed |
| running/session_closed | execution complete | execution_completed |
| execution_completed | deferred work remains | waiting_for_deferred_work |
| waiting_for_deferred_work | settlement | deferred_work_settled |

A transition with a missing required payload is rejected. An event that is not
valid for the current state is rejected without writing a state change.

## 5. Events and ordering

Each event has this logical shape:

```json
{
  "event_id": "event-7",
  "version": 1,
  "project_id": "project-1",
  "task_id": "task-1",
  "run_id": "run-1",
  "attempt": 1,
  "sequence": 7,
  "kind": "execution_completed",
  "idempotency_key": "request-1",
  "payload": {},
  "created_at": "unix-seconds"
}
```

Events are appended before the in-memory state is applied. Replay must reproduce
the same state, IDs, attempt number, evidence references, and explicit unknown
outcome. A torn tail is rejected or repaired only by the runstore's existing
migration policy; it must never be treated as a successful event.

## 6. Idempotency and ambiguous outcomes

For a repeated request with the same `(project_id, run_id, idempotency_key)`:

- If the original event and outcome are durable, return that stored outcome and
  append no duplicate side effect.
- If the key is reused with a different protected operation, reject it.
- If the process may have performed an external side effect but no durable
  outcome exists, persist `ambiguous_external_outcome` and require reconciliation.
- Reconciliation must be explicit and idempotent; it must not guess success.

The external operation identity, reconciliation API, and maximum reconciliation
window remain **UNKNOWN** and require adapter decisions before production side
effects are enabled.

## 7. Session and deferred-work semantics

Closing the local session store is not equivalent to execution completion.
Execution completion is not equivalent to settlement of deferred work.

The runtime must be able to persist and replay these distinctions:

- `session_closed`: controller/session resources closed.
- `execution_completed`: execution reached a recorded outcome with evidence or
  an explicit failure/unknown result.
- `waiting_for_deferred_work`: execution completed but durable follow-up remains.
- `deferred_work_settled`: the follow-up was completed, cancelled, or failed with
  a recorded reason.

For the first slice, the existing `RunSink`/`RunLog` is the canonical durable
run boundary. Its append/recover operations are the minimum persistence
inventory. A worker/child facade must prove parity against that boundary before
exposing additional operations; unsupported operations must fail closed.

## 8. Compatibility and errors

The contract version is carried by persisted records and events. Readers must:

- accept the current version;
- reject unsupported future versions with a typed error;
- migrate known older records without losing identity or evidence;
- preserve unknown event payloads only when their ordering and safety can be
  maintained; otherwise fail closed.

Minimum error categories:

```text
InvalidIdentity
InvalidTransition
MissingEvidence
DuplicateIdempotencyKey
ConflictingIdempotencyKey
AmbiguousExternalOutcome
UnsupportedOperation
UnsupportedVersion
CorruptLog
```

Error text is diagnostic; callers must branch on the typed category.

## 9. Valid and invalid examples

Valid:

- `queued -> running -> execution_completed` with an evidence reference.
- A restart records `interrupted`, then requeues attempt 2.
- A repeated completion request with the same idempotency key returns the stored
  completion and creates no second completion event.
- A deferred follow-up records `waiting_for_deferred_work` and later
  `deferred_work_settled`.

Invalid:

- `succeeded -> running`.
- `running -> succeeded` without evidence.
- Reusing an idempotency key for a different external operation.
- Treating a missing external response as success.
- Claiming worker-store parity for an operation that has not been inventoried.
- Replacing `session_closed` with `execution_completed` without a persisted
  execution outcome.

## 10. Acceptance scenarios

1. Replay a successful run and preserve all stable IDs and evidence references.
2. Replay a failed, timed-out, and cancelled run without reopening it.
3. Restart a running run and persist deterministic interruption/retry behavior.
4. Persist and replay an ambiguous external outcome without guessing success.
5. Repeat an idempotent settlement and prove no duplicate event or side effect.
6. Reuse an idempotency key with conflicting payload and prove fail-closed behavior.
7. Persist session close, execution completion, and deferred settlement as
   distinct records and replay them in order.
8. Exercise an unsupported facade operation and prove it returns a typed refusal.
9. Store an acceptance evidence reference and prove it survives restart.

## 11. Ratified first-slice decisions

1. `run_id` remains stable across retries; `attempt` increments.
2. The existing append-only run log is the canonical first-slice persistence
   boundary. Appends are durable before returning and replay is authoritative.
3. `session_closed`, `execution_completed`, and deferred-work settlement remain
   distinct persisted lifecycle outcomes.
4. An uncertain external result is persisted as
   `ambiguous_external_outcome`; the runtime never guesses success.
5. A successful run requires verifiable acceptance evidence.
6. Deferred work is modelled and tested in the first slice, while production
   side effects remain behind an explicit adapter boundary.
7. Artifacts are referenced by project-scoped identity and SHA-256 hash.
8. Unsupported worker/session-facade operations fail closed until parity is
   demonstrated.

## 12. Open decisions required before production integration

These remain **UNKNOWN** and must not be silently selected by implementation:

- external side-effect reconciliation protocol;
- artifact size, retention, encryption, and deletion rules;
- transport/API shape;
- deployment, backup, restore, and operational SLO profile;
- production-side-effect enablement and adapter ownership.

Until these decisions are ratified, this document supports domain and
fake-adapter behavior, not enabled production side effects or a frozen public
API.
