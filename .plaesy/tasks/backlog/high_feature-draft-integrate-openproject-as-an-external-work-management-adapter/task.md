---
spec: plaesy-agent-platform
topic: feature-draft-integrate-openproject-as-an-external-work-management-adapter
title: Draft: integrate OpenProject as an external work-management adapter
phase: implement
status: backlog
---

# Draft: integrate OpenProject as an external work-management adapter

Status: DRAFT for owner review. Not approved for implementation. Scope and acceptance are proposals.

## Goal

Let Plaesy read and update OpenProject work packages through an adapter, so tasks can be reconciled with an external work-management system without making OpenProject the source of truth.

## Scope

- Adapter in the adapter layer (`crates/plaesy/adapter/*`), behind explicit opt-in configuration. No network access by default (CLAUDE.md network rule).
- Read work packages (id, subject, status, assignee, project) and map them to Plaesy task fields.
- Push status changes back only for work packages linked to a Plaesy task by an explicit mapping.
- Credentials supplied through the existing secrets path, never written to task files or logs.
- Capability baseline: `high_chore-audit-openproject-capability-ledger` (done).

## Non-goals

- No claim of OpenProject feature parity.
- No bidirectional sync of every field; only the mapped fields listed in the owner decision.
- No hosting, deployment, or UI decisions.
- No Jira or ClickUp work (separate drafts).

## Deliverables

- Owner decision record: which OpenProject capabilities are in scope (from ledger leaves), sync direction, and mapped fields.
- Adapter interface and mapping table (Plaesy task field <-> work package field).
- Adapter implementation with tests in `<name>_test.rs` beside the module.
- CHANGELOG entry for the user-visible feature.

## Owner decision (draft assumption; confirm provider details before implementation)

- Scope: read work packages and update status only; no comments, creation, deletion, or arbitrary field sync.
- Sync: explicit opt-in, per-project, only manually linked work packages; Plaesy task store remains source of truth. Read remote fields into a view; send only explicit Plaesy status changes back.
- Mapping: stable OpenProject work-package ID/link, subject <-> task title, and status <-> Plaesy status. Assignee/project are read-only context; no automatic identity mapping.
- Auth: use existing secrets integration; never store tokens in task/config files or logs. Require explicit auth method and OpenProject version confirmation before implementation.
- Open questions: exact auth mechanism/edition/version; owner approval of status mapping and conflict policy.

## Dependencies

- `high_chore-audit-openproject-capability-ledger` (done): capability ledger.
- Confirm OpenProject auth mechanism/version and approve status/conflict mapping before implementation.
- Verify existing secrets integration supports the selected provider auth.

## Acceptance criteria

- Owner decision record exists and lists the approved scope (see contracts `owner-decision-recorded`).
- Adapter is disabled unless explicitly configured; a test proves no network call occurs when disabled.
- Mapping table is written and approved by the owner before code is merged.
- Read path returns work packages for a configured project in a scoped test (mocked HTTP).
- Write path is limited to the mapped fields and is covered by a test.
- Credentials never appear in task files, logs, or stdout.
