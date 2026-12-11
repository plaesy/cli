# Feature delivery program

**Status:** active implementation program
**Decision source:** [first replacement vertical slice](decisions/first-replacement-vertical-slice.md)

## Objective

Develop every approved feature as a working local/development slice instead of
waiting for production deployment decisions. Production readiness is a separate
release gate; it must not block development that can be exercised with local,
disposable, mocked, or FlyEnv-backed evidence.

## Operating rule

A task is `Blocked` only when no safe development work remains. A missing
production environment, secret manager, public endpoint, 28-day observation
window, or owner-approved release profile creates a production-readiness gate,
not an automatic development blocker.

Use the task lifecycle as follows:

- `Backlog`: not started.
- `Doing`: an implementation lane has an active branch/worktree and a concrete
  next action.
- `Review`: the development slice is implemented and its focused checks pass;
  reviewer or evidence reconciliation remains.
- `Done`: the development acceptance criteria are complete and verified.
- `Blocked`: development itself cannot proceed without an owner decision or an
  unavailable dependency. Production-only unknowns belong in a separate gate.

## First vertical slice

The adopted first slice is the web tenancy/control-plane workflow:

1. runtime configuration and persistent tenancy parity;
2. authenticated HTTP tenancy flow and append-only audit verification;
3. install, backup, restore, and rollback for the local development profile;
4. operator observability and recovery controls;
5. production readiness evidence, without enabling external effects.

The development profile is loopback HTTP, local SQLite, disposable FlyEnv-managed
PostgreSQL for integration tests, no public exposure, and no production
credentials or external effects.

## Feature waves

### Wave 0 — delivery control plane

- Keep this document as the program source of truth.
- Every active lane has one task, one owned path set, one branch/worktree, one
  current SHA, one next action, and one verification command.
- Record handoffs in the task file or a checked-in lane checkpoint; do not rely
  on conversation history.

### Wave 1 — foundation and first slice

Implement and integrate these in dependency order:

- runtime configuration and persistence adapters;
- authenticated HTTP tenancy and audit flow;
- session/run/task artifact contracts;
- local install and bounded recovery behavior;
- operator observability and recovery controls.

Each lane must include implementation, focused tests, documentation, and one
end-to-end acceptance path before it moves to `Review`.

### Wave 2 — product feature lanes

Run independent lanes in isolated worktrees, then integrate one wave at a time:

- web chat and task interaction;
- visual flow editor on the completed flow IR;
- admin web/OIDC;
- WebSocket and REST `/v1` surfaces;
- relay and runtime;
- design/document authoring;
- presentation/portfolio;
- visual workspace/governance;
- observability and memory;
- agent isolation and design IR;
- external work-management adapters.

A lane may use a development stub or fixture when the production integration is
not available, but the boundary and limitation must be tested and documented.

### Wave 3 — integration and end-to-end coverage

Run one integration branch with a single test runner. Exercise the complete
local flow from authentication through tenancy, task/run lifecycle, persistence,
recovery, audit, and the user-facing surface. Resolve integration failures on
the combined tree, not only on isolated worker branches.

### Wave 4 — production gates

Only after development slices are complete, collect target-environment receipts
for private networking, secret injection, backup/restore, rollback authority,
availability windows, and external-effects approval. FlyEnv is never used as a
production receipt.

## Session protocol

A new session must not rescan the entire project by default. It reads this
program document, `.plaesy/context.md`, and the active lane checkpoints, then
performs only these checks:

1. current integration SHA and dirty state;
2. each active lane's last SHA and next action;
3. the focused test for the lane being resumed;
4. changed dependencies since the last checkpoint.

The full Project board is reconciled only at wave boundaries or when a status
write is required. Progress is measured by merged development slices, focused
checks, and end-to-end paths—not by repeated status polling.

## Required lane checkpoint

Each active task records:

```text
Lane:
Current commit:
Owned paths:
Implemented:
Focused verification:
End-to-end verification:
Next action:
Blocker type: none | development | production-gate | owner-decision
```

`production-gate` never prevents unrelated development lanes from advancing.

## Definition of progress

Every iteration must produce at least one of:

- a merged feature slice;
- a new failing test that exposes the next implementation gap;
- a verified fix with focused and end-to-end evidence;
- a checked-in lane checkpoint that enables immediate resume without rediscovery;
- a precise owner question that blocks only one lane.

An iteration that only rechecks unchanged status is not considered progress.
