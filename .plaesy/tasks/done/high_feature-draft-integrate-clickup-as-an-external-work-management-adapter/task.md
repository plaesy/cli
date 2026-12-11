---
spec: plaesy-agent-platform
topic: feature-draft-integrate-clickup-as-an-external-work-management-adapter
title: Draft: integrate ClickUp as an external work-management adapter
phase: implement
status: backlog
---

# Draft: integrate ClickUp as an external work-management adapter

Status: **DRAFT for owner review.** This is a bounded adapter contract/design proposal. It does not approve or claim a production ClickUp integration.

## Goal

Define how Plaesy could read and explicitly update ClickUp tasks while keeping the Plaesy task store as the source of truth. Production side effects remain disabled until the owner approves this contract and later implementation evidence.

## Scope

- An outbound adapter in `crates/plaesy/adapter/*`, enabled only by explicit configuration; without opt-in, no network request is permitted.
- One configured ClickUp **List** as the read scope. `list_id` is not Workspace-wide discovery.
- Read-only projection of ClickUp task ID, name, status, assignee context, and list context.
- Explicit status push only for a manually linked ClickUp task.
- A provider-neutral adapter boundary that receives a secret at runtime; configuration stores only an approved secret reference.

## Non-goals

- No ClickUp feature parity, Workspace-wide discovery, automatic linking, or background polling.
- No creation, deletion, comments, attachments, descriptions, custom fields, assignees, time tracking, webhooks, or bidirectional reconciliation.
- No automatic conflict resolution and no claim that ClickUp becomes the source of truth.
- No hosting, deployment, UI, OAuth application lifecycle, credential provisioning, Jira, or OpenProject work.
- No production enablement, migration, retry worker, or SLA claim.

## Evidence inspected

The repository has an adjacent work-management pattern in `crates/plaesy/adapter/work-management/`: provider modules, `WorkConfig`, `WorkAdapter`, `WorkError`, `LinkSet`, explicit `enabled` gating, runtime secret injection, redacted errors, mocked HTTP tests, and loopback tests. These are implementation context only, not evidence that this draft is approved or production-ready.

ClickUp's official documentation, checked **2026-12-09**, supports these contract inputs:

- Authentication uses an `Authorization` header. Personal tokens are sent as the token value without `Bearer`; OAuth access tokens use the documented bearer form. See [ClickUp authentication](https://developer.clickup.com/docs/authentication).
- `GET /api/v2/list/{list_id}/task` reads List tasks, uses zero-based `page`, and limits responses to 100 tasks per page. See [Get Tasks](https://developer.clickup.com/reference/gettasks).
- `PUT /api/v2/task/{task_id}` accepts a `status` field and returns success with HTTP 200; custom fields use a separate endpoint. See [Update Task](https://developer.clickup.com/reference/updatetask).
- ClickUp documents rate limiting and non-2xx errors, including HTTP 429 and unauthorized/revoked-token cases. See [Common Errors](https://developer.clickup.com/docs/common_errors).

These sources establish endpoint shape and auth facts only. They do not establish the owner's status vocabulary, conflict policy, secret backend, operational limits, or approval to ship.

## Owner decision (draft assumption; confirm provider details before implementation)

This is a proposed decision record, not owner approval:

- **Capability:** read tasks from one configured ClickUp List; push only a mapped status for a manually linked task.
- **Direction:** ClickUp is read for projection; Plaesy is authoritative for explicit status pushes. No automatic remote-to-local mutation.
- **Mapping:** stable ClickUp task ID/link; ClickUp `name` to a read-only title projection; ClickUp status name to a configured Plaesy status; assignee and List are context only.
- **Authentication:** resolve a personal token or approved OAuth access token through the existing secrets path at runtime. Never place token bytes in task files, config, logs, errors, receipts, or stdout. Exact supported credential mode is UNKNOWN until selected.
- **Scope:** one configured `list_id`; no Workspace discovery or cross-List search.
- **Write policy:** only `status` is sent, after a local link exists and the target Plaesy status has an exact configured external value.
- **Conflict policy:** no automatic merge. A remote read is advisory; a push explicitly overwrites remote status. Stale-read detection is UNKNOWN, not implied.

## Adapter contract

### Inputs

```text
WorkConfig {
  enabled: bool,                 # default false
  base_url: https origin,
  list_id: opaque ClickUp ID,
  credential_ref: approved secret reference,
  status_map: PlaesyStatus -> ClickUp status name,
  timeout: bounded request timeout,
  page_policy: explicit bounded read policy
}
```

Validate configuration locally before any request. Treat `list_id` and task IDs as opaque provider identifiers and safely encode them as path components.

### Capabilities

| Capability | Contract | Side effect |
|---|---|---|
| `list` | Read one configured List with explicit pagination policy; return ID, name, status, assignee context, and unmapped-status indication. | None |
| `push_status` | Require an existing local link and mapped target status; send only `{ "status": "<mapped name>" }` to the linked task endpoint. | Remote status update |
| `health/auth check` | Optional future read-only capability; no mutation. | None |

The first implementation slice must not expose create, delete, comment, custom-field, description, assignee, webhook, or background-sync methods.

### Authentication and credential boundary

- The caller resolves `credential_ref` through the approved secrets integration and passes the secret only in memory.
- The adapter owns request construction but must not persist or print the credential. Redaction covers the raw token, derived authorization header, and provider error text containing either.
- Config, task files, links, receipts, audit records, panic messages, and stdout contain only the credential reference/name.
- Disabled or invalid configuration fails before secret resolution and network I/O where possible.
- Personal-token shape is `Authorization: <token>`; OAuth bearer handling is not part of this draft unless explicitly selected and tested. Do not silently accept ambiguous modes.

### Failure and retry contract

- **Disabled, invalid config, missing link, unmapped status:** deterministic local error; zero network requests.
- **401/403:** auth or authorization failure; do not retry; redact details.
- **404:** linked task or List unavailable; do not recreate or relink.
- **409/provider conflict:** surface conflict; do not overwrite again automatically.
- **429:** surface rate limiting and provider metadata when supplied; no unbounded retry loop.
- **5xx, timeout, transport, malformed JSON, pagination inconsistency:** typed failure; preserve local link/status; never assume success.
- **Partial list read:** fail closed if completeness cannot be proven; never silently truncate.

### Idempotency and replay

- `list` is read-only and repeatable, but callers must tolerate changed remote data.
- `push_status` uses PUT of the same mapped status and is intended to be replay-safe at the adapter boundary; ClickUp notification/audit behavior is not guaranteed idempotent by this draft.
- Do not retry a timed-out write unless the caller explicitly selects a bounded replay policy: timeout does not prove the update was not applied.
- No provider idempotency key is assumed. Durable operation IDs, if needed, require owner approval for storage and reconciliation.
- A successful write must be confirmed by the provider response. Read-after-write verification is optional future work.

### Sync semantics

- No scheduler, webhook consumer, or continuous sync.
- `list` produces a view only; it does not mutate Plaesy tasks.
- `push_status` is one-way, explicit, and limited to a manually linked task. The local status is not changed from the remote response.
- Status mapping is exact after the approved normalization rule. Unmapped remote statuses remain visible as `UNKNOWN`/unmapped and are never guessed.
- A link is an opaque `(plaesy_task_id, clickup_task_id)` pair. Never infer links from title, URL, assignee, or similarity.
- Concurrent pushes are outside this draft; the owner must decide whether a local lock or operation ledger is required.

## Mapping table

| Plaesy field | ClickUp field | Direction | Rule |
|---|---|---|---|
| Task identity | `task.id` | ClickUp -> link/view | Opaque stable ID; manual link required |
| Title projection | `task.name` | ClickUp -> view | Read-only; no title write |
| Status | `task.status.status` / update body `status` | Explicit both | Exact configured map only |
| Assignee context | available assignee identity | ClickUp -> view | Context only; no identity mapping |
| List context | configured `list_id` | ClickUp -> scope | One configured List; no discovery |
| Other fields | custom fields, description, dates, priority, tags, time, attachments | None | Unsupported |

Proposed status-map shape (placeholders are intentional):

```toml
[clickup]
enabled = false
list_id = "<configured-list-id>"
credential_ref = "<approved-secret-reference>"
status_map = [
  { plaesy = "backlog", clickup = "<owner-approved-status>" },
  { plaesy = "doing", clickup = "<owner-approved-status>" },
  { plaesy = "review", clickup = "<owner-approved-status>" },
  { plaesy = "done", clickup = "<owner-approved-status>" },
]
```

Do not invent a Workspace's status names or include credentials.

## Explicit UNKNOWNs and gates

Production acceptance is blocked until the owner resolves and records:

1. Credential mode: personal token, OAuth, or both; and the authoritative secrets backend.
2. API lifecycle: whether API v2 is pinned for the first slice and how version changes are monitored.
3. List scope: closed/multi-List behavior and maximum page/request budget.
4. Status normalization: case sensitivity, duplicate names, renamed statuses, and required mappings.
5. Conflict behavior: stale-read guard, local lock, and read-after-write requirements.
6. Retry policy: maximum attempts, backoff, and handling for 429/5xx/timeouts.
7. Link persistence: exact schema and machine-local versus shareable policy.
8. Observability: safe audit fields and retention; no token-bearing request/response capture.
9. Authorization: which project principal may issue remote writes and how that is audited.
10. Acceptance owner and evidence required before `enabled = true` is documented as supported.

## Deliverables for a later implementation task

- Ratified owner decision resolving every UNKNOWN.
- Provider-neutral trait and ClickUp implementation behind explicit opt-in.
- Mocked HTTP tests for list parsing, pagination bounds, auth/header safety, disabled mode, status mapping, and failure classes.
- Loopback/equivalent tests proving exact read and status-write shapes without external network access.
- Redaction tests proving token bytes do not occur in errors, logs, task files, receipts, or stdout.
- Changelog and command docs only after the implementation is actually shipped and verified.

## Acceptance criteria

- Owner decision record exists with approved scope, sync direction, mapping, credential mode, and conflict policy.
- This draft names capabilities, auth boundaries, failure behavior, idempotency/replay semantics, sync semantics, non-goals, and unresolved UNKNOWNs.
- The contract is bounded to one configured List, read projection, and explicit mapped status push; it does not claim production integration.
- Credentials are described only by a runtime secret boundary; no credential value appears in this task, examples, logs, or fixtures.
- Official ClickUp sources for auth, List reads, status updates, and rate/error behavior are linked above.
- Markdown validation passes for this file.
- Production acceptance remains blocked until the owner resolves UNKNOWNs and a later implementation task supplies executable evidence.
