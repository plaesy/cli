# Project, task, run, artifact, and event contract (proposal)

**Status:** proposal; not an approved API or storage design.
**Contract family:** `plaesy.workflow`
**Draft schema version:** `1.0.0`
**Scope:** the first replacement workflow only: agent execution and learning, under the recorded single-organization / project-scoped-principal direction. This document does not select a wire protocol, serializer, database, object store, or deployment topology.

## 1. Decision boundary

The program spec requires stable task/run identity, truthful lifecycle and evidence (R3); replaceable adapters (R4); and operator-visible state and correlation (R10). The owner has selected agent execution and learning, a shared self-hosted profile, deterministic fake adapter before bounded native runtime, and a single organization with project-scoped principals and grants. Existing domain code has a per-attempt run state machine (`crates/plaesy/domain/workflow/src/task_run/mod.rs`) and an append-oriented run log abstraction. These facts are context, not proof that this proposed contract is implemented or approved.

The following are **UNKNOWN** and must not be inferred from this proposal: public API/CLI shape; wire encoding and transport; database, transaction or object-store choice; tenancy beyond the selected single organization; project creation/deletion/transfer policy; resource authorization matrix; schema publication and support windows; retention/deletion/backup semantics; event delivery guarantees and cross-run ordering; artifact visibility and size limits; conflict/CAS policy; whether IDs are externally generated or server generated; and exact error/exit-code mapping.

## 2. Common envelope and schema evolution

Every entity and event is interpreted within a contract family and explicit schema version. A record SHOULD carry:

| Field | Type | Meaning |
| --- | --- | --- |
| `schema` | string | Contract family and major version, e.g. `plaesy.workflow/1`. |
| `id` | opaque string | Stable identity within the documented parent scope. IDs are not display names. |
| `created_at` | timestamp string | Creation time; clock and precision rules are UNKNOWN. |
| `updated_at` | timestamp string | Last accepted record change; monotonicity across replicas is UNKNOWN. |
| `revision` | positive integer | Optimistic concurrency token for the record; atomic compare-and-set implementation is UNKNOWN. |
| `extensions` | object | Namespaced additive fields. Consumers MUST preserve unknown extensions when round-tripping if they modify the record. |

This is a logical schema, not a commitment to JSON. If represented as JSON, timestamps use RFC 3339 UTC strings and objects shown below are closed except for `extensions`. Missing required fields, wrong types, unsupported major versions, or invalid enum values MUST be rejected without silently dropping data. Unknown optional fields under the same major version are ignored for interpretation and preserved where round-tripping applies. A reader MUST NOT interpret an unknown state as success.

Version proposal: MAJOR changes can break required fields, meaning, or state transitions; MINOR adds optional fields or event types that old readers can safely ignore; PATCH clarifies documentation without changing observable behavior. Which compatibility/support window is promised is **UNKNOWN**. No consumer may assume a newer major is readable. Writers MUST NOT emit a new state/event type to a consumer unless capability negotiation or an equivalent compatibility boundary is established; the mechanism is **UNKNOWN**.

## 3. Entity contracts

### 3.1 Project

A project is the top-level workflow scope in the selected organization. Proposed fields:

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Stable project ID. |
| `organization_id` | yes | Organization scope; first slice has one organization. |
| `name` | yes | Human-readable label; not an identity key. |
| `lifecycle` | yes | `active` or `archived`. Archive behavior for active tasks/runs is UNKNOWN. |
| common envelope | yes | As defined above. |

A project ID MUST remain stable when its name changes. Cross-organization access is outside the selected first-slice hierarchy; behavior is UNKNOWN and MUST NOT be implied by this contract.

### 3.2 Task

A task is a durable request/work item in one project, distinct from an execution attempt. Proposed fields:

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Stable task ID. |
| `project_id` | yes | Parent project ID; immutable after creation in this proposal. |
| `title` | yes | Human-readable summary. |
| `input` | yes | Versioned task input reference/value; shape and sensitive-data policy are UNKNOWN. |
| `state` | yes | `ready`, `blocked`, `in_progress`, `succeeded`, `failed`, `cancelled`. |
| `active_run_id` | no | Current run, when exactly one is designated active. Concurrency policy is UNKNOWN. |
| `created_by` | yes | Principal ID recorded for attribution, not authorization proof. |
| `common envelope` | yes | As defined above. |

Task state is an aggregate view, not a substitute for run state. A failed/cancelled run does not by itself dictate whether the task is terminal; retry/reopen policy is **UNKNOWN**. A task cannot claim `succeeded` unless a linked run has a success outcome and required acceptance evidence is present.

### 3.3 Run

A run is one execution attempt for a task. Proposed fields:

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Stable run ID; distinct from task ID and attempt number. |
| `project_id`, `task_id` | yes | Immutable parent scope. |
| `attempt` | yes | Positive attempt number; first attempt is 1. |
| `state` | yes | State from the lifecycle table below. |
| `retry_of_run_id` | no | Prior interrupted/failed/unknown run being retried. |
| `adapter` | yes | Adapter identifier and version used; exact format is UNKNOWN. |
| `started_at`, `finished_at` | nullable | Observed timestamps; not proof by themselves of completion. |
| `result_artifact_ids` | yes | Zero or more artifact IDs linked to this run. |
| `error` | nullable | Structured error object when applicable. |
| `common envelope` | yes | As defined above. |

A retry creates a new run ID and increments attempt; it MUST NOT rewrite the prior run into a successful attempt. Existing implementation names `Interrupted` as recoverable/nonterminal and supports requeue; this proposal includes explicit `outcome_unknown` for cases where an external effect may have happened but cannot be confirmed. Whether that state is required for every adapter is governed by adapter conformance and is otherwise **UNKNOWN**.

### 3.4 Artifact

An artifact is immutable evidence or output associated with a project and optionally a task/run. Proposed metadata:

| Field | Required | Meaning |
| --- | --- | --- |
| `id` | yes | Stable artifact ID. |
| `project_id` | yes | Immutable project scope. |
| `task_id`, `run_id` | no | Parent task/run when applicable; IDs must resolve within the project. |
| `kind` | yes | Namespaced semantic type, e.g. `result`, `log`, `patch`, `report`. Allowed registry is UNKNOWN. |
| `media_type` | yes | Media type label; exact validation is UNKNOWN. |
| `size_bytes` | yes | Non-negative byte length. Maximum is UNKNOWN. |
| `digest` | yes | Algorithm-qualified content digest, e.g. `sha256:<lowercase-hex>`. Current evidence implementation verifies hashes; this proposal does not mandate a storage backend. |
| `locator` | yes | Opaque reference resolved only through an authorized artifact operation; representation and access mechanism are UNKNOWN. |
| `created_at` | yes | Creation timestamp. |
| `common envelope` | yes | As defined above. |

Artifact bytes are not embedded in lifecycle events. A digest mismatch MUST fail integrity verification; readers MUST NOT report the artifact as verified. Mutability, garbage collection, deletion, encryption, retention, export, maximum size, and authorization are **UNKNOWN**.

### 3.5 Event

An event is an immutable statement that a transition or related observation was accepted. Proposed envelope:

| Field | Required | Meaning |
| --- | --- | --- |
| `schema` | yes | Event schema family/version. |
| `event_id` | yes | Stable unique event identity for deduplication. |
| `project_id` | yes | Project scope. |
| `task_id`, `run_id` | nullable | Related entity IDs, as applicable. |
| `attempt` | nullable | Run attempt when applicable. |
| `sequence` | nullable | Per-stream ordering token; presence, scope, and allocation are **UNKNOWN**. |
| `type` | yes | Namespaced event type, e.g. `run.started`. |
| `occurred_at` | yes | Producer-observed time; not ordering authority. |
| `correlation_id` | yes | Stable ID linking one user/action intent across retries and resulting events. |
| `causation_id` | nullable | Prior command/event that caused this event. |
| `idempotency_key` | nullable | Caller intent key when a mutating request can be retried. |
| `actor_id` | nullable | Attributed principal or adapter; not authorization proof. |
| `data` | yes | Type-specific payload, validated against event schema. |
| `extensions` | yes | Namespaced additive values. |

Events MUST identify project scope and MUST NOT be treated as proof of authorization. Consumers deduplicate only by `event_id` within its documented uniqueness scope; the uniqueness scope and event retention are **UNKNOWN**. `occurred_at` does not establish total order. Per-run state transitions MUST be applied in a valid causal sequence; gap detection, replay, delivery, and ordering guarantees are **UNKNOWN** until a transport/log contract is approved.

## 4. Lifecycle state machine proposal

Run states and allowed transitions:

| Current | Input/observation | Next | Notes |
| --- | --- | --- | --- |
| `queued` | start accepted | `running` | Start is a distinct observable transition. |
| `queued` | cancel accepted before execution | `cancelled` | No execution side effect may be claimed. |
| `running` | completed with required evidence | `succeeded` | Evidence references resolve and pass integrity checks before success is reported. |
| `running` | execution failed with known outcome | `failed` | Structured error required. |
| `running` | deadline reached and stopped/confirmed | `timed_out` | If stop/outcome cannot be confirmed, use `outcome_unknown`. |
| `running` | cancellation confirmed | `cancelled` | Requesting cancellation alone is not completion. |
| `running` | controller/process lost; outcome not established | `interrupted` | Recovery state, nonterminal. |
| `running` | side effect may have happened; cannot reconcile | `outcome_unknown` | Do not claim success/failure or blindly retry protected action. |
| `interrupted` | safe requeue accepted | `queued` in a new run | New run ID, incremented attempt, `retry_of_run_id` set. |
| `interrupted` | reconciliation proves success/failure | matching terminal state | Requires evidence; reconciliation rule is adapter-specific and UNKNOWN. |
| `outcome_unknown` | authoritative reconciliation finds success/failure/cancel | matching terminal state | Evidence and actor/source required. |
| `outcome_unknown` | authorized retry after risk decision | new `queued` run | Policy/authority are UNKNOWN; never mutate old run into the new attempt. |

Terminal run states: `succeeded`, `failed`, `timed_out`, `cancelled`. `outcome_unknown` is unresolved and operationally nonterminal for reconciliation, but MUST NOT be treated as safely retryable by default. `interrupted` is recoverable, not terminal. No transition out of a terminal state is allowed; corrections are separate attributed events/records, not history rewriting. Whether a timed-out/cancelled attempt can later be reconciled to an observed external success is **UNKNOWN**; contradictory evidence must not be silently discarded.

Task aggregate states are proposed as: `ready -> blocked | in_progress | cancelled`; `blocked -> ready | cancelled`; `in_progress -> succeeded | failed | cancelled | blocked`; `failed -> ready` only through explicit retry/reopen action; terminal task reopening and active-run multiplicity are **UNKNOWN**. Run transitions remain authoritative for execution facts.

### Cancellation, retry, and unknown outcome

Cancellation is a request until the adapter confirms a safe stop. If execution is already complete, report its observed outcome rather than rewriting it as cancelled. A retry is a new run and uses the same correlation ID only when it belongs to the same initiating intent; whether manual retry receives a new correlation is **UNKNOWN**. If the previous effect may have occurred, the default contract behavior is to surface `outcome_unknown` and require reconciliation or an explicitly authorized at-risk retry. The exact authorization and reconciliation mechanism is **UNKNOWN**.

## 5. Error model

A failed operation returns a structured error with:

- `code`: stable machine-readable namespaced code;
- `category`: `validation`, `not_found`, `conflict`, `unauthorized`, `forbidden`, `unsupported_version`, `rate_limited`, `unavailable`, `integrity`, or `internal`;
- `message`: concise human-readable text, not a stable parsing surface;
- `retryable`: boolean guidance, not a promise that retry is safe;
- `correlation_id`: required when an operation has an intent;
- `details`: optional safe structured context; secrets and credential material MUST NOT appear.

Unknown error codes MUST be handled as failures, not success. A `conflict` means the requested mutation was not applied under the stated revision/idempotency boundary. An unavailable response after dispatch may leave the outcome unknown; clients MUST query/reconcile using stable IDs and MUST NOT assume that an error means no side effect occurred. Authorization denial must not disclose protected artifact contents. Exact error codes, disclosure policy, HTTP/CLI status mapping, and retry schedule are **UNKNOWN**.

## 6. Idempotency, correlation, and concurrency

1. Each initiating command carries a caller-supplied `idempotency_key` scoped to actor + project + operation (proposed scope; owner/security ratification and uniqueness window are UNKNOWN).
2. Repeating the same key with semantically identical input returns the original operation identity/result or its current truthful state; it MUST NOT create a second protected execution.
3. Reusing a key with different semantic input is a conflict and MUST NOT mutate the original operation.
4. A timeout/lost acknowledgement does not prove the operation failed. The caller retries with the same key or looks up the original correlation/operation ID.
5. Correlation IDs group the initiating intent, task/run creation, lifecycle events, and resulting artifacts. Retries for one intent preserve correlation; independent intents use distinct values.
6. Entity `revision` supports a proposed expected-revision precondition. Stale revisions fail with conflict and preserve both the current record and caller input. Whether this compare-and-set guarantee can cover all writers is **UNKNOWN** and a gate for shared writes.
7. Idempotency-key retention, durable dedupe, concurrent duplicate arbitration, cross-adapter behavior, and exactly-once side effects are **UNKNOWN**. Exactly-once execution is not promised by this document.

## 7. Examples

Examples use JSON only as illustrative notation, not a selected wire format.

### Valid project

```json
{
  "schema": "plaesy.workflow/1",
  "id": "prj_01JEXAMPLE",
  "organization_id": "org_first_slice",
  "name": "agent-learning",
  "lifecycle": "active",
  "created_at": "2026-11-29T03:00:00Z",
  "updated_at": "2026-11-29T03:00:00Z",
  "revision": 1,
  "extensions": {}
}
```

### Valid run failure event

```json
{
  "schema": "plaesy.workflow.events/1",
  "event_id": "evt_01JEXAMPLE",
  "project_id": "prj_01JEXAMPLE",
  "task_id": "tsk_01JEXAMPLE",
  "run_id": "run_01JEXAMPLE",
  "attempt": 1,
  "sequence": null,
  "type": "run.failed",
  "occurred_at": "2026-11-29T03:04:00Z",
  "correlation_id": "cor_01JEXAMPLE",
  "causation_id": "cmd_01JEXAMPLE",
  "idempotency_key": "idem_01JEXAMPLE",
  "actor_id": "adapter.fake/1",
  "data": {"error": {"code": "runtime.process_failed", "category": "unavailable", "retryable": true}},
  "extensions": {}
}
```

### Invalid: success without evidence

```json
{"state":"succeeded","result_artifact_ids":[]}
```

Invalid because completion requires acceptance evidence; an empty artifact list does not establish successful work. If a workflow requires no artifact, the required evidence rule must be explicitly defined; that exception is **UNKNOWN**.

### Invalid: invalid state transition

```text
queued -> succeeded
```

Invalid because `queued` must first enter `running`, and completion evidence must accompany the success transition.

### Invalid: idempotency key reused with different input

```text
create task(key=K, input=A) accepted; create task(key=K, input=B) => conflict
```

The second request MUST NOT create or alter a task. Key scope/window remains subject to approval.

### Invalid: unsupported major version or unknown state

```json
{"schema":"plaesy.workflow/99","state":"success-ish"}
```

Reject as unsupported/invalid; never coerce to `succeeded`.

## 8. Acceptance scenarios

These are proposal-level observable scenarios, not evidence that the repository currently passes them.

| ID | Given | When | Then |
| --- | --- | --- | --- |
| C1 | A valid project and task exist | A run is accepted | A distinct stable run ID, task/project links, attempt 1, initial `queued` state, and correlation are observable. |
| C2 | A queued run has not begun execution | Cancellation is accepted | Run becomes `cancelled`; no execution is reported as having started. |
| C3 | A running run finishes with validated evidence | Completion is accepted | Run becomes `succeeded` and references retrievable, integrity-verified evidence. |
| C4 | A running run fails with a known error | Failure is accepted | Run becomes `failed` with structured error; no success is inferred. |
| C5 | A running run exceeds deadline and stop is confirmed | Timeout is accepted | Run becomes `timed_out`; if outcome/stop cannot be confirmed, state is `outcome_unknown`. |
| C6 | A controller restarts while a run is active | Recovery scans its last accepted state | Run becomes/retains `interrupted`; recovery does not invent completion. |
| C7 | An interrupted run is safe to retry | Retry is accepted | A new run ID and incremented attempt link to the prior run; prior history is unchanged. |
| C8 | A caller retries a mutating command after losing its acknowledgement | Same idempotency key and same input are submitted | One operation identity is observed; no duplicate protected execution is created. |
| C9 | A caller reuses an idempotency key with changed input | The second command is submitted | Conflict is reported; the original task/run is unchanged. |
| C10 | An artifact has a mismatched digest | The artifact is read/verified | Integrity failure is reported; it is not presented as verified evidence. |
| C11 | A client sends an unsupported major version or invalid transition | The request is validated | It is rejected without partial mutation and with a correlation identifier when available. |
| C12 | Two writers submit a change from the same revision | The second stale write is applied | A conflict is surfaced and neither writer’s input is silently overwritten; atomicity mechanism remains UNKNOWN until selected. |
| C13 | Event delivery is duplicated or reordered | A consumer applies events | It deduplicates stable event IDs and refuses invalid causal state transitions; delivery/sequence guarantees remain UNKNOWN. |

## 9. Open questions (all UNKNOWN)

- Which public interface(s) consume this logical contract, and which canonical serialization/schema language is used?
- What schema publication, compatibility window, deprecation, and migration rules are supported?
- What are the stable ID format, generation authority, and uniqueness scope?
- What are the atomic transaction/CAS boundaries and how are non-cooperating writers detected or fenced?
- What are event ordering scope, persistence, replay, delivery, retention, and gap-recovery guarantees?
- Which actor/action authorization matrix governs projects, tasks, runs, events, and artifact bytes?
- What are task scheduling, multiple-active-run, retry budget, backoff, manual retry, and reopen rules?
- Which adapter outcomes are reconcilable, and what evidence is authoritative after timeout/cancellation/restart?
- What artifact kinds, maximum sizes, sensitive-content rules, lifecycle/deletion, retention, backup, and export guarantees apply?
- Which error codes and protocol/CLI mappings are stable, and when is retry safe?
- What are clock source/precision, timestamp skew, and audit retention requirements?
- Which unresolved elements require owner approval versus engineering/security approval before implementation?

## 10. Traceability and current status

This proposal elaborates program requirements R3, R4, and R10 and the first-slice run lifecycle task. It is not an implementation contract, approved public API, or evidence of runtime behavior. Existing `RunState` currently has `Queued`, `Running`, `Succeeded`, `Failed`, `TimedOut`, `Cancelled`, and `Interrupted`, with restart/requeue transitions; it does not establish this complete project/task/artifact/event schema or `outcome_unknown`. The focused implementation task still needs tests/evidence for ambiguous outcomes, idempotency, artifact linkage, and recovery before its acceptance can be considered complete.
