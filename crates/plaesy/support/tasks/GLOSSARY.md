# Work Management — Markdown Tasks

This vocabulary describes the repository's Markdown-backed task lifecycle. It is distinct from portfolio work packages and Relay protocol tasks.

## Task records

**Task**:
A folder under `.plaesy/tasks/<status>/` containing `task.md` and optionally `contracts.json`. Its metadata identifies its status, grouping, and topic.
_Avoid_: portfolio work package; Relay task

**Topic**:
The subject a task is about. Multiple tasks may refer to the same topic; its specification and plan live separately under `.plaesy/spec/` and `.plaesy/plan/`.
_Avoid_: task

**Contract**:
A checklist in a task's `contracts.json` used to check completion requirements. Validation without `--run` checks format and completeness; execution checks are run only when requested.
_Avoid_: specification

## Lifecycle

**Task status**:
The status represented by the task's containing folder. Moving the folder changes its status. Current statuses are backlog, todo, doing, review, done, blocked, and archive.
_Avoid_: run state; portfolio status

**Archive**:
A terminal task status that retains the task folder rather than deleting it.
_Avoid_: deletion
