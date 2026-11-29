---
spec: plaesy-agent-platform
topic: feature-draft-integrate-jira-as-an-external-work-management-adapter
title: Draft: integrate Jira as an external work-management adapter
phase: implement
status: backlog
---

# Draft: integrate Jira as an external work-management adapter

Status: DRAFT for owner review. Not approved for implementation. Scope and acceptance are proposals.

## Goal

Let Plaesy read and update Jira issues through an adapter, so tasks can be reconciled with an external work-management system without making Jira the source of truth.

## Scope

- Adapter in the adapter layer (`crates/plaesy/adapter/*`), behind explicit opt-in configuration. No network access by default (CLAUDE.md network rule).
- Read issues (key, summary, status, assignee, project) and map them to Plaesy task fields.
- Transition issue status only for issues linked to a Plaesy task by an explicit mapping.
- Credentials supplied through the existing secrets path, never written to task files or logs.

## Non-goals

- No claim of Jira feature parity.
- No bidirectional sync of every field; only the mapped fields listed in the owner decision.
- No hosting, deployment, or UI decisions.
- No OpenProject or ClickUp work (separate drafts).

## Deliverables

- Owner decision record: which Jira operations are in scope (read, transition, comment), sync direction, mapped fields, and deployment type.
- Adapter interface and mapping table (Plaesy task field <-> issue field; status <-> workflow transition).
- Adapter implementation with tests in `<name>_test.rs` beside the module.
- CHANGELOG entry for the user-visible feature.

## Owner decision (draft assumption; confirm provider details before implementation)

- Scope: read issues and transition status only; no comments, issue creation/deletion, or arbitrary field sync.
- Sync: explicit opt-in, per-project, only manually linked Jira issues; Plaesy task store remains source of truth. Read remote fields into a view; send only explicit Plaesy status changes back.
- Mapping: stable Jira issue key/link, summary <-> task title, and workflow status <-> Plaesy status. Assignee/project are read-only context; no automatic identity mapping.
- Auth: use existing secrets integration; never store tokens in task/config files or logs. Require explicit Cloud/Data Center and auth-method confirmation before implementation.
- Open questions: deployment type, API/auth method, workflow transition mapping, and conflict policy require owner confirmation.

## Dependencies

- Confirm Jira deployment type (Cloud or Data Center), API/auth method, and approve workflow status/conflict mapping before implementation.
- Verify existing secrets integration supports selected auth.

## Acceptance criteria

- Owner decision record exists and lists the approved scope (see contracts `owner-decision-recorded`).
- Adapter is disabled unless explicitly configured; a test proves no network call occurs when disabled.
- Mapping table, including workflow status mapping, is written and approved by the owner before code is merged.
- Read path returns issues for a configured project in a scoped test (mocked HTTP).
- Transition path is limited to mapped transitions and is covered by a test.
- Credentials never appear in task files, logs, or stdout.
