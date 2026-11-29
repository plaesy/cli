---
spec: plaesy-agent-platform
topic: feature-draft-integrate-clickup-as-an-external-work-management-adapter
title: Draft: integrate ClickUp as an external work-management adapter
phase: implement
status: backlog
---

# Draft: integrate ClickUp as an external work-management adapter

Status: DRAFT for owner review. Not approved for implementation. Scope and acceptance are proposals.

## Goal

Let Plaesy read and update ClickUp tasks through an adapter, so tasks can be reconciled with an external work-management system without making ClickUp the source of truth.

## Scope

- Adapter in the adapter layer (`crates/plaesy/adapter/*`), behind explicit opt-in configuration. No network access by default (CLAUDE.md network rule).
- Read ClickUp tasks (id, name, status, assignees, list) and map them to Plaesy task fields.
- Update task status only for ClickUp tasks linked to a Plaesy task by an explicit mapping.
- Credentials supplied through the existing secrets path, never written to task files or logs.

## Non-goals

- No claim of ClickUp feature parity.
- No bidirectional sync of every field; only the mapped fields listed in the owner decision.
- No hosting, deployment, or UI decisions.
- No OpenProject or Jira work (separate drafts).

## Deliverables

- Owner decision record: which ClickUp operations are in scope (read, status update, comment), sync direction, mapped fields, and status mapping.
- Adapter interface and mapping table (Plaesy task field <-> ClickUp field; status <-> ClickUp status).
- Adapter implementation with tests in `<name>_test.rs` beside the module.
- CHANGELOG entry for the user-visible feature.

## Owner decision (draft assumption; confirm provider details before implementation)

- Scope: read tasks and update status only; no comments, task creation/deletion, or arbitrary field sync.
- Sync: explicit opt-in, scoped to one configured workspace/list, only manually linked ClickUp tasks; Plaesy task store remains source of truth. Read remote fields into a view; send only explicit Plaesy status changes back.
- Mapping: stable ClickUp task ID/link, task name <-> Plaesy title, and ClickUp status <-> Plaesy status. Assignees/list are read-only context; no automatic identity mapping.
- Auth: use existing secrets integration; never store tokens in task/config files or logs. Require confirmation of API version/auth method before implementation.
- Open questions: API version, workspace/list scope, auth method, status mapping, and conflict policy require owner confirmation.

## Dependencies

- Confirm ClickUp API version, workspace/list scoping, and auth method; approve status/conflict mapping before implementation.
- Verify existing secrets integration supports selected auth.

## Acceptance criteria

- Owner decision record exists and lists the approved scope (see contracts `owner-decision-recorded`).
- Adapter is disabled unless explicitly configured; a test proves no network call occurs when disabled.
- Mapping table, including status mapping, is written and approved by the owner before code is merged.
- Read path returns tasks for a configured list in a scoped test (mocked HTTP).
- Status update path is limited to mapped statuses and is covered by a test.
- Credentials never appear in task files, logs, or stdout.
