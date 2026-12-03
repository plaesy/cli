# Run and principal

`plaesy run` queues, starts, executes, and cancels task runs in `.plaesy/runs.log`. `plaesy principal` registers principals and sets their project roles in `.plaesy/identity.json`. Each command checks authorization first and records the decision in `.plaesy/audit.log`, which `plaesy audit list` reads. The rules are in spec section 12 of `.plaesy/spec/first-replacement-vertical-slice/README.md`.

## Caller

Pass `--principal <id>`, or set `PLAESY_PRINCIPAL`. On this machine the id is self-declared, not authenticated. Remote authentication is out of scope for this slice.

## Commands

- `plaesy run submit --task <id> [--run <id>]`: queue a run owned by the caller. The run id is generated when omitted. It must be new.
- `plaesy run start --run <id>`: move a queued run to running. It records the transition only; no adapter runs.
- `plaesy run cancel --run <id>`: cancel a queued or running run.
- `plaesy run exec --run <id> [--outcome succeed|fail|timeout|cancel] [--reason <text>]`: start a queued run and execute it through the deterministic fake adapter. The outcome is recorded in `runs.log`. Only the fake adapter is wired; no external tool, model, or harness runs. `--reason` is the failure reason for `--outcome fail` (default `scripted_failure`) and must not contain a line break.
- `plaesy run list [--json]` and `plaesy run show --run <id> [--json]`: read-only inspection. They need no principal. `--json` prints the state, attempt, owner, and evidence hash.
- `plaesy principal add <id> --role owner|operator|none`: register a principal. Only an owner may do this, except that the first owner of a project may be added without one.
- `plaesy principal set-role <id> --role owner|operator|none`: change a principal's role. Only an owner may do this.

## Roles

- `owner` and `operator` start and cancel any run in the project. Only `owner` manages roles.
- A principal with no role starts and cancels only the runs it submitted.

A denied command prints `denied: <reason>`, exits with status 1, and changes no run. Reasons: `not_run_owner`, `not_owner`, `unknown_principal`, `wrong_project`.

## Execution

`plaesy run exec` checks the start permission first, then:

1. If an earlier process left the run `running`, the controller restart rule applies: the run is interrupted and requeued as a new attempt while attempts remain, otherwise it fails with `retry_exhausted`. The command then refuses to start a run that is not queued.
2. It records `start`, runs the adapter, and records one terminal event: `complete`, `fail`, `timeout`, or `cancel`.
3. A success stores its evidence under `.plaesy/evidence/<sha256>` before it records `complete:sha256:<sha256>`. If the evidence cannot be stored, the run is recorded as `failed` with reason `evidence_write_failed`, never as succeeded.

The exit status is 0 whenever the outcome was recorded; the printed state says which outcome it was. A run that already has an outcome cannot run again. Execution takes no lock, so run one `exec` per run at a time.

Attempts are limited to 3 per run. This is the proposed default in the spec, owner to confirm. Step and time budgets are not implemented for the fake adapter; their values are still undecided.

## Files

- `.plaesy/runs.log`: run records. Opening it adds an owner record to runs from before owners were recorded. A log that ends in a torn record is refused until repaired. Each submit, start, and cancel also writes a timestamp record, so `plaesy operator show` can report `created_at` and `updated_at`. Runs written before timestamps have none.
- `.plaesy/identity.json`: principals and roles.
- `.plaesy/audit.log`: every decision.
- `.plaesy/evidence/<sha256>`: the bytes of each successful run's evidence. A read re-checks the hash.
