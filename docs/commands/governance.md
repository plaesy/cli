# Governance: assignment, admission, handoff, review

`plaesy governance` records how tasks are assigned, admitted as runs, handed off, and reviewed. Records are in `.plaesy/governance.log`, one JSON record per entry with the run log's checksums. Admission also creates the run in `.plaesy/runs.log`, the same log `plaesy run` uses. The rules are in `plaesy-domain-workflow::governance`.

## Caller

Pass `--principal <id>`, or set `PLAESY_PRINCIPAL`. As for `plaesy run`, the id is self-declared, not authenticated.

## Commands

- `plaesy governance assign --task <id> --assignee <principal>`: assign a task. The caller needs the owner or operator role. An assignee that is not registered in the project is not assigned: the outcome is recorded as `blocked` with reason `unknown_assignee`, the command exits with status 1, and no other worker is chosen.
- `plaesy governance admit --task <id> --key <key>`: admit one run of the task under an idempotency key (`A-Z a-z 0-9 . _ -`, up to 80 characters). The run id is `adm-<key>`. A repeated key with the same task returns the stored run and creates nothing. A key used for another task is refused.
- `plaesy governance handoff --task <id> --run <id> --to <principal> --key <key> --summary <text> [--artifact <path>]...`: record a structured handoff from the caller to `--to`. The receiver must be registered; otherwise the outcome is `blocked` with reason `unknown_receiver`. A repeated key records nothing. Artifact paths must be relative and must not contain `..`.
- `plaesy governance review --task <id> --shape same-card`: the work task itself is reviewed. No second task is created.
- `plaesy governance review --task <id> --shape downstream --review-task <id> --review-depends-on <ids>`: a downstream review task reviews the work. The review task's declared dependencies (comma-separated) must include `--task`. The check reads what is passed on the command line, not the task files.
- `plaesy governance log [--task <id>]`: print the records as JSON, optionally for one task.

## Terminal outcomes

A run still has exactly one terminal outcome: the run state machine (`plaesy run`) refuses any transition after `succeeded`, `failed`, `timed_out`, or `cancelled`. An admitted run is only created once, so a retried admission cannot start a second run.

## Limits in this version

- Denied `assign`, `review`, and `handoff` commands are not written to `.plaesy/audit.log`. They fail with a message. `admit` uses the `submit` check and is audited as `plaesy run` is.
- Worker process confinement is not provided. A worker's changes are bounded by `plaesy worktree changes --max-paths`, not by the OS. See `docs/commands/worktree.md`.
- No import or export of external trackers (Paperclip, OpenProject) and no migration mapping are implemented. Those scopes remain open in the task.
- Edition and licence limits are not modelled.
