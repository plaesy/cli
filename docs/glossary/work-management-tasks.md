# Work Management — Markdown Tasks

This vocabulary describes the repository's Markdown-backed task lifecycle. It is distinct from portfolio work packages and Relay protocol tasks.

## Task records

**Task**:
A folder under `.plaesy/tasks/<status>/` containing `task.md` and optionally `contracts.json`. Its metadata identifies its status, grouping, and topic.
_Avoid_: portfolio work package; Relay task

**Topic**:
The subject a task is about. Multiple tasks may refer to the same topic; its specification and plan live separately under `.plaesy/spec/` and `.plaesy/plan/`.
_Avoid_: task; spec (the task field `spec` is a git branch name, not a document)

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

## Planning

**Sprint**:
A planning period for tasks. It has a status of planned, active, or closed, with start and end dates. Only one sprint is active per project. A task belongs to at most one sprint, stored in its `sprint:` field. Planned behaviour: not yet in the code. See ADR 0025.
_Avoid_: iteration; cycle

## Progress and flow

**Transition log**:
The append-only `history.jsonl` in a task folder, with one line for each status change: time, previous status, new status, and actor. See ADR 0024 in the vault decisions folder.
_Avoid_: task history; audit log

**Burndown chart**:
A chart of the work still to be done against time. The line goes down as work completes. It does not show work added to the backlog in the same period.
_Avoid_: burn-down report

**Burnup chart**:
A chart of the work completed against time, with a line for total scope. A rising scope line shows work added during the period.
_Avoid_: velocity chart

**Cumulative flow diagram (CFD)**:
A stacked area chart that counts the tasks in each status at each time. The height of a band is the work in progress for that status. The horizontal distance between two bands shows the time tasks spend between those statuses.
_Avoid_: flow chart

**Work in progress (WIP)**:
The tasks in a status that means work has started and not finished. Which statuses count as started is an open decision.
_Avoid_: in-progress count

**Cycle time**:
The time a task spends in one workflow status.
_Avoid_: lead time

**Lead time**:
The time from when a request is made until it is completed.
_Avoid_: cycle time
