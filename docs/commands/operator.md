# Operator

`plaesy operator` lets an operator find one run by its id, retry or recover it, and check whether the run queue can be read. It works on the same `.plaesy/runs.log` as [`plaesy run`](run.md) and uses the same roles and audit log.

## Caller

Retry and recover take `--principal <id>` or `PLAESY_PRINCIPAL`, as `plaesy run` does. `show` and `status` need no caller.

## Commands

- `plaesy operator show --run <id> [--json]`: print one run: task, run id, state, attempt, owner, `created_at`, `updated_at`, and the reason or evidence when the state has one. `created_at` and `updated_at` are unix seconds. A run written before timestamps were recorded shows `unknown`.
- `plaesy operator retry --run <id> [--new-run <id>] [--principal <id>]`: queue a new run of the same task, owned by the caller. The original run is not changed. Only a run that ended in `failed`, `timed_out`, or `cancelled` can be retried. The new id is generated when `--new-run` is omitted.
- `plaesy operator recover --run <id> [--principal <id>]`: recover a run in `running` or `interrupted`, using the controller's restart rule. An interrupted run is requeued as a new attempt while attempts remain, and failed with reason `retry_exhausted` otherwise. Pass this only when no executor is still working on the run. The CLI cannot check that itself.
- `plaesy operator status [--json]`: print `queue ok` with the run count per state. When the run log cannot be read or ends in a torn record, the command prints `queue unavailable: <reason>` to stderr and exits with status 1. An empty queue is never reported as an outage.

## Roles

- `retry` and `recover` follow the `cancel` rule. An `owner` or `operator` may act on any run. Any other principal may act only on a run it submitted.
- A denied command prints `denied: <reason>`, exits with status 1, and changes no run.

## Audit

Each `retry` and `recover` decision is appended to `.plaesy/audit.log`, allowed or denied. The action label names the run it acts on: `retry:<task>/<run>` or `recover:<task>/<run>`. `plaesy audit list --action retry:<task>/<run>` finds them.

## Output and secrets

Every line printed and every error message passes through the secret redactor, so a token in a run's reason or evidence is masked in `show`, `--json`, and error text.
