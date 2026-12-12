---
spec: plaesy-agent-platform
topic: feature-draft-integrate-jira-as-an-external-work-management-adapter
title: Draft: integrate Jira as an external work-management adapter
phase: implement
status: backlog
---

# Draft: integrate Jira as an external work-management adapter

Status: DRAFT for owner review. This document is a bounded design contract, not an approval to ship, a compatibility promise, or evidence of production readiness.

## Owner decision (draft assumption; confirm provider details before implementation)

This draft assumes a Jira Cloud REST v3, single-site and single-project integration using runtime-injected credentials, explicit linked-issue writes, Plaesy as the task-state source of truth, bounded reads, and fail-closed conflict handling. These are draft assumptions for review, not owner approval; the UNKNOWNs below remain unresolved until the owner records the supported deployment, authentication method, scope, mapping, and conflict policy.

## Goal

Let Plaesy read Jira issues and explicitly project selected Plaesy task-status changes to linked Jira issues without making Jira the source of truth.

## Evidence boundary

The repository already contains an adjacent provider pattern in `crates/plaesy/adapter/work-management/`: provider modules, `WorkConfig`, `WorkAdapter`, `WorkError`, `LinkSet`, explicit `enabled` gating, runtime secret injection, redacted errors, mocked HTTP tests, and loopback HTTP tests. The Jira module and tests currently exercise Jira Cloud REST v3 issue search and transitions. These are implementation-context and test-fixture facts only; they do not establish approval, live-tenant compatibility, Data Center compatibility, complete pagination, rate-limit handling, remote idempotency, or production readiness.

The provider facts below are based on Atlassian's Jira Cloud documentation inspected on 2026-12-09:

- Jira Cloud REST v3 exposes `POST /rest/api/3/search/jql` and returns a `nextPageToken`; Atlassian documents search as eventually consistent and provides `reconcileIssues` for read-after-write reconciliation of specified issues.
- Jira Cloud exposes `GET /rest/api/3/issue/{issueIdOrKey}/transitions` and `POST` to the same path. A successful transition returns `204 No Content`; the documented write requires the user's project permissions and may return `400`, `401`, `404`, `409`, `413`, or `422`.
- Jira Cloud basic authentication for REST uses an Atlassian account email address and API token. Password and cookie authentication are deprecated. Atlassian recommends OAuth 2.0 or app-based authentication for distributable integrations.
- Jira Cloud rate limiting has independent points/quota, burst, and per-issue write dimensions. `429` responses can include `Retry-After`, `RateLimit-Reason`, and `X-RateLimit-*` headers. Atlassian recommends bounded exponential backoff with jitter and retrying only operations that are safe to replay.

Sources:

- [Jira Cloud REST API v3: issues and transitions](https://developer.atlassian.com/cloud/jira/platform/rest/v3/api-group-issues/)
- [Jira Cloud search and reconcile](https://developer.atlassian.com/cloud/jira/platform/search-and-reconcile/)
- [Jira Cloud basic authentication for REST APIs](https://developer.atlassian.com/cloud/jira/platform/basic-auth-for-rest-apis/)
- [Jira Cloud rate limiting](https://developer.atlassian.com/cloud/jira/platform/rate-limiting/)

## Scope

- Cloud-first adapter boundary in the adapter layer (`crates/plaesy/adapter/*`), behind explicit opt-in configuration. No network access is permitted unless the caller enables the adapter.
- Read a bounded issue projection for one configured Jira project: stable issue key, summary, workflow status, assignee display context, and project scope.
- Transition status only for a Jira issue explicitly linked to a Plaesy task through `LinkSet`.
- Use the existing secrets path at runtime; credentials and authorization headers must never be written to task files, configuration, logs, stdout, test fixtures, or error messages.
- Keep provider-specific behavior behind the existing `WorkAdapter`/`WorkError` boundary rather than leaking Jira JSON into domain code.

## Non-goals

- No Jira feature parity, issue creation, deletion, editing arbitrary fields, comments, attachments, worklogs, sprint operations, bulk edits, webhook service, or UI.
- No automatic discovery or linking of Jira issues to Plaesy tasks.
- No bidirectional synchronization of every field. Plaesy remains the source of truth for task lifecycle state.
- No automatic assignee or identity mapping. Assignee and project are read-only context in this draft.
- No Data Center or Server compatibility claim until a separate versioned contract and endpoint/auth review exists.
- No live-tenant validation, deployment, hosting, OAuth app registration, or Atlassian Marketplace decision.

## Proposed contract

### Capabilities

| Operation | Contract | Explicit boundary |
| --- | --- | --- |
| `list` | Query one configured project and return the selected issue projection, ordered by `updated DESC`. | One bounded page per call unless pagination is separately approved; a continuation token must not be silently discarded. |
| `push_status` | Resolve the linked issue's available transitions, select a transition whose target status matches the configured external status, then POST that transition. | No request is made when the Plaesy task is unlinked or the target status is unmapped. No arbitrary field update. |
| status mapping | Map Jira workflow status names to Plaesy statuses through an explicit one-to-one configuration. | Unknown remote statuses remain unmapped/read-only; the adapter must not infer equivalence from spelling or category. |
| link identity | Use the Jira issue key or another provider-approved stable identifier retained in the explicit link. | Never identify an issue by summary, assignee, ordinal position, or search result position. |

The minimum mapped fields are:

| Plaesy view field | Jira field | Direction | Required behavior |
| --- | --- | --- | --- |
| external ID/link | `key` (or a separately approved stable issue ID) | Jira -> Plaesy | Preserve exactly; use as the linked target. |
| title | `fields.summary` | Jira -> Plaesy view | Read-only in this adapter. |
| status key/label | `fields.status.name` | Jira -> Plaesy view | Preserve provider value; map only through configured pairs. |
| task status | transition target status | Plaesy -> Jira | Send only an explicit mapped status change for a linked issue. |
| assignee context | `fields.assignee.displayName` when present | Jira -> Plaesy view | Read-only; null is valid; no identity synchronization. |
| project context | configured project key / query scope | Jira -> Plaesy view | Read-only scope; reject results outside the configured project. |

### Authentication and authorization

- The first implementation target is **Jira Cloud REST v3**. `base_url` is a single approved Jira Cloud site origin; a tenant/site identifier must not be accepted from an untrusted issue or response field.
- The narrow script/integration auth option is Basic auth constructed from an Atlassian account email and API token supplied at runtime through the secrets path. The token is never persisted or logged.
- OAuth 2.0 (3LO) is a future auth option, not assumed by this draft. If selected, the design must define consent, token refresh, revocation, tenant/site discovery, and secure token storage before implementation.
- The authenticated principal's Jira permissions govern visibility and transitions. The adapter must treat `401`/`403` as authorization failure and must not broaden scope or retry with another identity.
- Data Center/Server authentication, URL shape, API availability, and version support are UNKNOWN and out of scope for this Cloud contract.

### Project and tenant scope

- One adapter instance represents one Jira Cloud site/tenant and one configured project key. It must not mix results from multiple sites or projects.
- The project key is configuration, not user-controlled JQL. Construct the bounded JQL from the validated project-key segment and fixed ordering; do not accept arbitrary JQL in this first contract.
- Search results must be constrained to the configured project. A response containing an issue that violates the expected project scope is a parse/contract error, not an invitation to widen the link set.
- Tenant identity must be represented in the adapter configuration and local link metadata if links are persisted. A Jira issue key alone is not globally unique across sites.
- Cross-tenant links, tenant migration, site rename behavior, and Atlassian organization-level tenancy are UNKNOWNs requiring owner/provider confirmation.

### Rate limits and request budgeting

- The adapter must treat `429` as a bounded, observable provider refusal. It must honor a valid `Retry-After` value when present and never spin or retry indefinitely.
- Read operations may be retried only within a small configured attempt/time budget after `429` or an explicitly retryable transient `5xx`. The retry policy must use exponential backoff with jitter and preserve the original operation context.
- A status transition is a remote write. The default contract is **no automatic retry after an ambiguous transport failure** unless a later implementation can reconcile the issue state safely. A `429` before the request is sent and a confirmed provider response are different from a connection drop after send.
- The adapter must request only required fields and use bounded page sizes. It must not claim a numeric universal quota for all Jira Cloud tenants; Atlassian documents multiple limit dimensions and says limits can vary by endpoint/auth/app context.
- Per-tenant and per-issue pacing, concurrency limits, metrics, and shared rate-limit state are implementation decisions, not established by this draft. No rate-limit testing against a real Atlassian tenant is permitted.

### Idempotency and replay contract

- `operation_id` is a local Plaesy correlation/idempotency key for audit and retry decisions. It is not assumed to be a Jira-supported idempotency header or provider-side deduplication key.
- The adapter must make a repeated **known-success** status projection harmless by comparing the observed status/transition target before sending. If the issue is already at the requested mapped status, return success without a write.
- A transition request is not claimed to be remotely idempotent merely because the target status is the same: workflows can have multiple transitions, transition screens, post-functions, notifications, or validators.
- After an ambiguous write outcome, reconcile by reading the linked issue's current status (or by a bounded search request using `reconcileIssues` when the issue ID is known). Return success only when the requested target is observed; otherwise return an indeterminate/conflict result that requires operator review.
- No durable operation log, deduplication store, provider idempotency key, or exactly-once guarantee is part of this draft. If retries can outlive one process, storage and retention must be approved separately.

### Conflict and retry policy

- Plaesy is the source of truth for the mapped task status, but it must not overwrite a remote change blindly. Before a write, read the current Jira status and available transitions.
- If the current Jira status already equals the requested mapped status, do not transition.
- If the current Jira status differs from both the last observed state and the requested target, classify this as a remote divergence. Do not auto-force a transition; return a conflict requiring an explicit operator decision or a separately approved reconciliation policy.
- If Jira reports no transition whose target exactly matches the configured status, return a typed no-transition error and send no POST.
- Do not retry `400`, `401`, `403`, `404`, `409`, `413`, or `422` as transient errors. `409` may indicate a workflow or concurrent-update conflict and requires fresh state, not blind replay.
- Search-after-write may be stale by default. When a read must confirm a just-completed write, use the documented reconciliation mechanism where the issue ID and endpoint contract support it; otherwise report that confirmation is delayed/unknown rather than asserting synchronization.

### Failure and observability contract

- Errors must identify the provider operation, HTTP status, retryability, and reconciliation state without including the token, Basic header, cookies, or unbounded remote response content.
- A disabled adapter fails before constructing or sending a network request. Missing links and unmapped statuses fail before any network request.
- Remote payloads are untrusted input. Missing required fields, malformed JSON, unexpected pagination markers, and scope violations are parse/contract errors.
- stdout remains the CLI protocol. Diagnostics belong on stderr or structured error fields according to the existing CLI contract.
- No credentials, authorization headers, or secret-bearing URLs may occur in fixtures or evidence files.

## Existing implementation evidence and explicit gaps

The current repository implementation/test evidence establishes only this bounded starting point:

- `jira.rs` posts a project-scoped JQL request to `/rest/api/3/search/jql`, requests `summary`, `status`, and `assignee`, and rejects a non-null `nextPageToken` rather than silently truncating.
- `jira.rs` gets transitions and posts a matching transition ID to `/rest/api/3/issue/{issueKey}/transitions`; a missing target match sends no POST.
- `WorkAdapter::new` requires explicit enablement, validates the Jira email/configuration, builds Basic auth from runtime input, and redacts the token from remote error text.
- `jira_test.rs`, the work-management tests, and the loopback end-to-end test cover mocked request shape, status mapping, disabled/unlinked behavior, missing transitions, and token redaction.

Those facts do **not** establish that the implementation satisfies this expanded contract. In particular, the current shared HTTP boundary does not yet expose response headers needed for `Retry-After`/rate-limit-aware behavior, and the current Jira write path does not yet implement preflight status comparison, ambiguous-write reconciliation, typed conflict states, or a durable `operation_id` record. These are implementation gaps, not reasons to invent compatibility claims.

## UNKNOWNs requiring owner/provider confirmation

1. Whether the first release is strictly Jira Cloud or must support Data Center, and which Jira/API versions are supported.
2. Whether runtime Basic email/API-token auth is acceptable for the intended deployment, or whether one OAuth 2.0 (3LO) app and secure refresh-token storage are required.
3. How tenant/site identity is stored with a link, and how site renames, migrations, or revoked access are handled.
4. Whether one configured project is sufficient, or whether a bounded multi-project scope is required.
5. Whether the owner approves status-name matching, or requires stable Jira status IDs plus workflow-transition IDs in configuration.
6. Whether Plaesy may auto-reconcile a remote divergence, and which operator-visible conflict resolution is required.
7. Whether a durable operation ledger is available for `operation_id`, retention, replay, and ambiguous write recovery.
8. Which retry/time budgets and concurrency limits are acceptable for interactive CLI use versus scheduled runs.
9. Whether comments, audit metadata, notifications, or transition-screen fields are intentionally excluded from the first contract.
10. Whether webhook/event ingestion is desired later; this draft does not assume a webhook delivery or signature contract.
11. Which Jira permission failures should be surfaced distinctly (`401`, `403`, issue security, project browse, or transition permission).
12. Whether live smoke testing is authorized and, if so, which non-production tenant and test issue may be used. No credentials or tenant secrets belong in this task.

## Dependencies

- Owner approval of this bounded contract and the UNKNOWNs that affect interoperability.
- Confirm Jira Cloud versus Data Center and the selected auth method before implementation work is treated as compatible.
- Extend the HTTP response abstraction if rate-limit headers and reconciliation metadata are required.
- Approve status/transition identifiers, tenant-aware link persistence, conflict handling, retry budgets, and any durable operation record.

## Acceptance criteria

- This task remains a draft until the owner records the deployment target, auth method, mapped operations, sync direction, tenant scope, and conflict policy.
- The adapter is disabled unless explicitly configured; a test proves no network call occurs when disabled.
- The mapping table and link identity are explicit, tenant-scoped, and reject unknown/unmapped statuses without inference.
- Read behavior is bounded and tested with mocked HTTP, including a non-null `nextPageToken`/continuation case.
- Transition behavior is limited to linked issues and exact configured targets; no matching transition sends no write.
- Rate-limit behavior defines `429`, `Retry-After`, bounded retries, and no blind retry of ambiguous writes; implementation must not claim this until headers are available and tested.
- Idempotency/replay behavior distinguishes known success, already-at-target, and ambiguous write outcomes; no provider-side idempotency is assumed.
- Conflict behavior refuses blind overwrite after remote divergence and documents reconciliation limitations from eventual search consistency.
- Credentials never appear in task files, logs, stdout, fixtures, or evidence.
- Markdown and task-contract validation pass for the owned task path.

## Prior implementation record

- The Jira adapter was previously added in `plaesy-adapter-work-management` (commit `d4ecf313`) alongside ClickUp and OpenProject. That implementation record is retained as historical evidence only; it is not a claim that this draft's expanded contract is implemented.
- The task remains in `backlog/`. Do not move it to `review/` or `done/` as part of this draft update.

## Implementasi (2026-12-02)

- Status: Jira diimplementasikan di `plaesy-adapter-work-management` (ADR 0014, `projects/plaesy-cli/decisions/0014-work-management-adapter.md`). Commit adapter: `d4ecf313`. Perintah CLI `plaesy work` dan tes ujung-ke-ujung: `bcfb1a32` (merge ke dev `34618331`; belum dikompilasi, verifikasi ditunda ke orchestrator).
- Persetujuan pemilik: instruksi 2026-12-02 ("implementasi tanpa reviewer, push langsung ke dev") diterima sebagai persetujuan atas bagian "Owner decision" dan pemetaan status. Pemetaan ada di `docs/commands/work.md`.
- Batas yang diakui: baca hanya satu halaman (100 item), tanpa pagination. Tercatat di `docs/commands/work.md` dan ADR 0014.
- Bukti: `cargo test -p plaesy-adapter-work-management --locked` dan `cargo test -p plaesy --locked --test work_cli`.
- Tugas tetap di `backlog/`. Pemindahan ke `review/` atau `done/` dilakukan pemilik (ADR 0014).
