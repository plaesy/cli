# Run and principal

`plaesy run` queues, starts, and cancels task runs in `.plaesy/runs.log`. `plaesy principal` registers principals and sets their project roles in `.plaesy/identity.json`. Each command checks authorization first and records the decision in `.plaesy/audit.log`, which `plaesy audit list` reads. The rules are in spec section 12 of `.plaesy/spec/first-replacement-vertical-slice/README.md`.

## Caller

Pass `--principal <id>`, or set `PLAESY_PRINCIPAL`. On this machine the id is self-declared, not authenticated. Remote authentication is out of scope for this slice.

## Commands

- `plaesy run submit --task <id> [--run <id>]`: queue a run owned by the caller. The run id is generated when omitted. It must be new.
- `plaesy run start --run <id>`: move a queued run to running. It records the transition only; no adapter runs.
- `plaesy run cancel --run <id>`: cancel a queued or running run.
- `plaesy principal add <id> --role owner|operator|none`: register a principal. Only an owner may do this, except that the first owner of a project may be added without one.
- `plaesy principal set-role <id> --role owner|operator|none`: change a principal's role. Only an owner may do this.

## Roles

- `owner` and `operator` start and cancel any run in the project. Only `owner` manages roles.
- A principal with no role starts and cancels only the runs it submitted.

A denied command prints `denied: <reason>`, exits with status 1, and changes no run. Reasons: `not_run_owner`, `not_owner`, `unknown_principal`, `wrong_project`.

## Files

- `.plaesy/runs.log`: run records. Opening it adds an owner record to runs from before owners were recorded. A log that ends in a torn record is refused until repaired. Each submit, start, and cancel also writes a timestamp record, so `plaesy operator show` can report `created_at` and `updated_at`. Runs written before timestamps have none.
- `.plaesy/identity.json`: principals and roles.
- `.plaesy/audit.log`: every decision.
