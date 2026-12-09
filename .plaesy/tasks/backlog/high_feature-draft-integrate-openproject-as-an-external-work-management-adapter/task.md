---
spec: plaesy-agent-platform
topic: feature-draft-integrate-openproject-as-an-external-work-management-adapter
title: Draft: integrate OpenProject as an external work-management adapter
phase: implement
status: backlog
---

# Draft: integrate OpenProject as an external work-management adapter

Status: **DRAFT for owner review.** This document is a bounded contract/design proposal, not production support, a compatibility promise, or an approval to deploy.

## Goal

Define the smallest safe Plaesy adapter contract for reading OpenProject work packages and explicitly pushing a mapped status for a manually linked work package. Plaesy remains the local source of truth; OpenProject is an external view and controlled write target.

## Evidence boundary

The proposal is grounded in:

- Existing Plaesy adapter patterns in `crates/plaesy/adapter/work-management/`, especially provider-specific modules, `WorkConfig`, `WorkAdapter`, `WorkError`, `LinkSet`, and fake HTTP tests.
- Existing behavior documented in `docs/commands/work.md` and the OpenProject implementation/tests in `crates/plaesy/adapter/work-management/src/openproject.rs` and `openproject_test.rs`.
- OpenProject's official API v3 documentation: [API introduction](https://www.openproject.org/docs/api/introduction/), [work packages](https://www.openproject.org/docs/api/endpoints/work-packages/), [API example](https://www.openproject.org/docs/api/example/), and [API/webhooks administration](https://www.openproject.org/docs/system-admin-guide/api-and-webhooks/).

The official documentation states that API v3 uses HAL+JSON, supports GET/POST/PATCH/DELETE, supports API-token Bearer and Basic authentication plus OAuth 2.0, and applies the authenticated user's permissions to each request. It documents `lockVersion` as the optimistic-locking value for work-package updates. A universal numeric quota, a provider-wide idempotency-key contract, and a universal webhook delivery contract were not established by the inspected sources and remain UNKNOWN.

## Scope

### In scope

- One configured OpenProject origin and one configured project/workspace scope per adapter instance.
- Read-only projection of work-package ID, subject, status ID/title, assignee title when visible, project link/title when available, and the canonical self link.
- Explicit Plaesy-task-to-OpenProject-work-package links; no automatic matching.
- Explicit status push for a linked work package, guarded by the latest `lockVersion`.
- Typed outcomes for disabled configuration, authentication/authorization failure, validation failure, rate limiting, transport failure, conflict, and parse failure.
- Secret references through the existing secrets path; no token values in task files, config files, logs, error text, or stdout.

### Out of scope

- Creating, deleting, commenting on, watching, assigning, scheduling, time logging, or bulk-editing work packages.
- Bidirectional synchronization, automatic polling, webhooks, or background reconciliation.
- Automatic identity mapping for assignees.
- OpenProject hosting, edition/license selection, UI, deployment, or tenant provisioning.
- Jira, ClickUp, or cross-provider parity claims.

## Proposed contract

### Adapter boundary

```text
WorkAdapter(config, secret_ref, HttpClient)
  list(project_scope) -> WorkPackageView[] | AdapterError
  push_status(link, target_status, operation_id) -> PushResult | AdapterError
```

The adapter must be disabled unless `enabled = true`. Construction and validation must make no network request. A request may occur only after explicit invocation of `list` or `push_status`.

`operation_id` is a Plaesy correlation/idempotency key for local audit and retry decisions. It is not sent as an assumed OpenProject API feature unless a later provider verification proves a supported header.

### Resource and field mapping

| Plaesy concept | OpenProject representation | Direction | Contract |
|---|---|---|---|
| External identity | Work-package numeric `id` plus canonical `self` link | Read/link | Stable link target; never infer from title. |
| Task title | Work-package `subject` | Read only in this slice | Display projection; no title write. |
| Task status | Work-package `status` link, ID, and title | Read | Map by configured numeric status ID. Unknown IDs remain unmapped. |
| Explicit status push | Work-package `status` link in a PATCH body | Write | Only field allowed in this slice, plus required `lockVersion`. |
| Assignee | Visible assignee link/title | Read only | Context only; no identity or permission inference. |
| Project scope | Project/workspace link and configured project ID | Read/filter/write guard | Reject a linked item outside the configured scope. |
| Version/concurrency | Work-package `lockVersion` | Read/write precondition | Required for an update; never invent or omit it. |

The write contract must reject an item whose fetched project identity does not match the configured scope. A missing or undisclosed project link is an explicit failure, not a fallback to an unscoped update.

### OpenProject API operations

| Operation | Proposed request | Success | Non-success handling |
|---|---|---|---|
| List | `GET /api/v3/projects/{project_id}/work_packages` with bounded `pageSize` and explicit filters | Parse HAL+JSON collection and return only complete, in-scope views | Do not silently truncate; return a pagination/parse error when more data remains. |
| Read before push | `GET /api/v3/work_packages/{id}` | Capture current status, project identity, and `lockVersion` | Stop on 401/403/404 or malformed response. |
| Push status | `PATCH /api/v3/work_packages/{id}` with `lockVersion` and only the status link | Read back or use the successful response as evidence, according to the final implementation decision | Treat 409/optimistic-lock failure as conflict; do not blindly retry. |

OpenProject documents an `updateImmediately` action for work packages and a PATCH update that changes only supplied properties. The exact accepted JSON shape and whether the selected OpenProject version prefers the direct action link over a fixed path must be verified against the target instance's API schema before implementation. The adapter should prefer discovered HAL action links where available rather than assuming every installation exposes identical routes.

## Authentication and authorization

### Proposed default

Use one API token stored through the existing secret-reference path. The implementation may use either documented API-token form:

- `Authorization: Bearer <token>`; or
- HTTP Basic authentication with username `apikey` and the token as the password.

The current repository implementation uses the second form. That is a draft baseline, not a requirement that Basic auth remain the long-term choice. The final choice must be explicit in configuration and tested against the supported OpenProject version.

OAuth 2.0 is a future option, not part of this slice. It introduces client registration, token refresh, expiry handling, and secret rotation that are not yet specified here.

### Authorization contract

Every request acts as a specific OpenProject user. The configured principal must have permission to view the project/work packages and edit the target work package/status. A 401/403 is a denied outcome, never a cue to retry with another identity or broaden scope. The adapter must not claim tenant-wide access from a project-scoped token.

Secrets must be injected at runtime, redacted from transport errors and response bodies, excluded from serialized config/task artifacts, and absent from test fixtures except for non-secret sentinel values that cannot authenticate.

## Project and tenant scope

- `base_url` identifies one OpenProject installation/origin. No cross-origin discovery or multi-tenant federation is assumed.
- `project_id` is mandatory for list operations and is the default write-scope guard.
- A work package ID alone is insufficient authorization: before writing, verify its project/workspace link is the configured project.
- Subprojects, shared workspaces, inherited permissions, and installations using the newer workspace terminology require explicit verification. Do not infer that project ID `N` and workspace ID `N` are interchangeable.
- Installation identity may be recorded as non-secret metadata from `/.well-known/openproject-metadata` only if a later design needs tenant pinning; this draft does not require that request.

## Pagination, rate limits, and bounded transport

### Pagination

OpenProject collections are paginated and administrators can configure a maximum page size. The adapter must set a bounded page size, inspect collection metadata, and either follow a bounded, observable page sequence or fail closed when more pages remain. A one-page implementation is acceptable only if it returns an explicit `PaginationRequired` outcome rather than presenting a partial list as complete.

### Rate limits

OpenProject documents an optional API v3 rate limiter that limits API form-endpoint requests per session to 6 requests per 3 seconds when enabled. That is not a universal quota for every endpoint or deployment: administrators and reverse proxies may apply different policies. The effective limit for a target instance is therefore still **UNKNOWN until its configuration and response headers are probed**.

The adapter contract is:

- honor `Retry-After` when supplied;
- classify HTTP 429 and provider-documented temporary 5xx responses as retryable transport outcomes;
- use bounded exponential backoff with jitter and a maximum attempt/deadline configured by Plaesy;
- never retry 401, 403, 404, 409, validation failures, or malformed responses automatically;
- expose retry-after/attempt metadata without exposing authorization headers or tokens; and
- keep read and write retry budgets separate so a write cannot be multiplied by an unbounded loop.

The exact defaults, whether OpenProject emits `Retry-After`, and whether a proxy changes status/header behavior are implementation UNKNOWNs requiring a target-instance probe.

## Idempotency and retry contract

OpenProject API v3 did not provide an inspected provider-wide idempotency-key guarantee. The adapter must not claim that `operation_id` makes a PATCH idempotent remotely.

- GET list/read operations are safe to retry when the request is replay-safe and the deadline permits.
- A status PATCH is semantically convergent only when the same target status and a still-valid `lockVersion` are used; duplicate-request behavior remains UNKNOWN.
- Before a write, fetch the current work package and compare project scope and current status. If it already has the requested status, return `AlreadyApplied` without PATCH.
- After a timeout or connection break following a write, return `OutcomeUnknown` unless a read-back/reconciliation GET proves the target status and records the observed version.
- Do not replay a timed-out write solely because the transport failed.
- If a future provider-specific idempotency mechanism is verified, bind it to `operation_id` and document its scope; otherwise idempotency remains an adapter-level reconciliation property.

## Conflict and retry policy

`lockVersion` is the optimistic concurrency boundary. The default policy is fail closed:

1. GET the linked work package.
2. Verify project scope, read current status/version, and short-circuit if already at target.
3. PATCH only the mapped status and fetched `lockVersion`.
4. On a conflict (normally HTTP 409 or the provider's documented update-conflict error), return `Conflict` with the current remote version if available; do not overwrite the intervening change.
5. A later owner-approved reconciliation command may re-read, show the changed status, and ask for a fresh explicit push. It must not silently retry against a newer version.

A bounded automatic conflict retry is **not approved** by this draft because it can erase a human's intervening status decision.

## Errors and observability

The adapter should expose stable categories, without provider secrets:

- `disabled`
- `invalid_config`
- `unauthorized`
- `forbidden`
- `not_found`
- `scope_mismatch`
- `validation_failed`
- `rate_limited`
- `transport_failed`
- `conflict`
- `pagination_required`
- `outcome_unknown`
- `parse_failed`

Each attempted operation should carry a local `operation_id`, provider, origin fingerprint (not the token), project scope, external ID, attempt count, and terminal category. Bodies may be retained only after redaction and size bounding. No credential, Authorization header, or raw secret-bearing URL may enter logs.

## Current repository baseline versus target contract

The repository already contains a non-production OpenProject slice that:

- uses Basic `apikey:<token>` authentication;
- lists one project path with `pageSize=100` and errors when the response reports more than one page;
- reads `lockVersion`, PATCHes the status link, and returns a 409 without retry; and
- has fake HTTP and loopback end-to-end coverage.

Those facts are implementation evidence for the starting point only. They do **not** establish production readiness, complete pagination, provider-version compatibility, numeric rate limits, remote idempotency, tenant isolation, or successful live endpoint validation.

## UNKNOWNs requiring owner/provider confirmation

1. Which OpenProject release(s), deployment edition(s), and API v3 schema revision are supported?
2. Is Basic API-token auth acceptable, or is Bearer/OAuth2 required by deployment policy?
3. Does the target instance expose `/api/v3/projects/{id}/work_packages`, or must the adapter use a discovered workspace route/query?
4. What exact HAL action link and payload does the target instance require for an immediate status update?
5. What status transition rules, permissions, and custom workflow constraints can reject a status even when the status ID exists?
6. What page-size ceiling, rate limits, proxy behavior, and `Retry-After` semantics apply to each deployment?
7. Should tenant identity be pinned using installation metadata, and what is the approved behavior when an origin is reused or redirected?
8. Is a read-back after successful PATCH mandatory for the product's audit guarantee?
9. How should subprojects, shared projects/workspaces, archived projects, and hidden/undisclosed links be handled?
10. What retention and redaction policy governs operation metadata and remote error details?
11. Are webhooks or scheduled reconciliation desired later, and what delivery/authentication contract would be required?

## Acceptance criteria

- [ ] This task remains explicitly marked as a draft and does not claim production OpenProject support.
- [ ] An owner decision records supported OpenProject version/edition, auth form, project/workspace scope, status mapping, pagination behavior, retry budget, and conflict policy.
- [ ] The adapter is disabled unless explicitly configured; a test proves disabled construction performs no network call.
- [ ] A scoped read test proves HAL+JSON work-package mapping, project guard, unmapped-status behavior, and pagination refusal or bounded continuation.
- [ ] A scoped write test proves only the mapped status plus `lockVersion` is sent, and a same-status read short-circuits without PATCH.
- [ ] Tests cover 401, 403, 404, 409, 429 with `Retry-After`, timeout-after-write resulting in `outcome_unknown`, malformed HAL+JSON, and scope mismatch.
- [ ] Conflict handling never blindly retries with a newly fetched version; any future reconciliation is explicit and auditable.
- [ ] No credential appears in task files, source fixtures, logs, error output, or stdout.
- [ ] Markdown and local-link validation pass for the changed task file.

## Proposed next step

Keep this task in backlog until the owner resolves the UNKNOWNs and records the decision. Only then split implementation into a provider-versioned adapter contract, focused tests, and a separately approved live-instance verification; none of those steps are authorized by this draft alone.
