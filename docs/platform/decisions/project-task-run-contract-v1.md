# Decision: First-Slice Project/Task/Run Contract

Date: 2026-12-09
Status: accepted for the first replacement slice

## Decision

Use the versioned project/task/run/artifact/event contract in
`docs/platform/contracts/project-task-run-artifact-event-v1.md` as the domain
and test boundary for the first replacement workflow.

## Ratified choices

- Keep `run_id` stable across retries and increment `attempt`.
- Use the existing append-only `RunSink`/`RunLog` boundary as the canonical
  first-slice persistence model.
- Preserve distinct `session_closed`, `execution_completed`,
  `waiting_for_deferred_work`, and `deferred_work_settled` outcomes.
- Persist uncertain external results as `ambiguous_external_outcome`; never
  infer success from a missing response.
- Require verifiable evidence for success.
- Model and test deferred work, but keep production side effects behind an
  explicit adapter boundary.
- Reference artifacts with project-scoped identity and SHA-256 hashes.
- Fail closed for unsupported worker/session-facade operations until parity is
  demonstrated.

## Scope boundary

This decision authorizes domain behavior, fake-adapter behavior, persistence
contracts, and focused tests. It does not authorize enabling production external
side effects, freezing a transport/API, or selecting artifact retention,
encryption, deployment, or SLO policies.

## Consequences

The durable lifecycle task may proceed with a canonical runstore boundary and a
parity inventory. The next implementation slice must add explicit lifecycle
records and tests for session close, execution completion, deferred settlement,
and ambiguous external outcomes. Remaining production decisions stay visible as
`UNKNOWN` and block side-effect enablement only.
