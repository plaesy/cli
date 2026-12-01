---
spec: plaesy-agent-platform
topic: plaesy-agent-platform
title: Implement durable task run lifecycle and recovery
phase: implement
status: doing
---

# Implement durable task run lifecycle and recovery

## Goal

Persist task/run identities and truthful state, and recover or reconcile interrupted execution for the selected workflow.

## Scope

- Implement task/run state transitions, stable correlation IDs, idempotent boundaries, persisted results/artifacts, timeout/cancel and restart reconciliation according to child spec. Use fake adapter first; do not enable production side effects before failure tests pass.

## Non-goals

- Do not silently broaden beyond the selected first workflow.

- Do not change upstream source code.
- Do not claim completion without linked evidence and focused test results.

## Deliverables

- Persisted run lifecycle and recovery implementation with integration tests.

## Dependencies

- Adapter contract/fake suite; identity/policy boundary; child spec.

## Acceptance criteria

[ ] Success, failure, timeout, cancel, restart and ambiguous external outcome have explicit persisted states.

- [ ] Repeated request does not duplicate protected side effects or is explicitly surfaced for reconciliation.

- [ ] Restart preserves task/run IDs and linked evidence.
- [ ] A worker/child persistence facade covers every session-store operation needed by its runtime consumers; parity is checked against the canonical store, and unsupported operations fail closed.
- [ ] Session close, execution completion, and deferred-work settlement are distinct persisted lifecycle outcomes; restart reconciliation covers interrupted and ambiguous states.
- [ ] Completion requires acceptance evidence, not agent prose alone.

- [ ] Focused integration tests pass on disposable storage.

## Parallel execution

- Lane: D (run and task persistence, recovery)
- Owned paths (exclusive write): `src/task_run/` (new module: task and run state machine, reconciliation after restart)
- Integrator-only shared files, never edited inside a task: `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/cli/mod.rs`, `.github/workflows/ci.yml`, `rust-toolchain.toml`
- Focused tests: `cargo test --locked task_run` passes with a non-zero test count.
- Claim rule: claim only when every dependency in `issue.json` is `done` and no unassigned-owner marker remains. Work in its own `git worktree` and branch.

## Progress (2026-11-19)

Implemented: run state machine, write-ahead log, restart recovery within the retry budget (VS-01, VS-02, VS-09), content-addressed evidence store with hash verification (VS-16 part), read-only status line. Remaining: operator control surface beyond read-only status. Status stays backlog until every acceptance criterion passes.

## Progress (2026-12-01)

Focused tests on workspace HEAD `e204658e4a4091d2207e9998d414d87fb588ae13`: `cargo test --locked -p plaesy-domain-workflow task_run` passed 6/6; `cargo test --locked -p plaesy-adapter-runstore runstore` passed 4/4. This verifies state-machine recovery and runstore torn-tail handling at unit level.

The first attempt at `cargo test --locked -p plaesy --test run_crash_recovery task_run_real_process_kill_is_recovered_within_policy` failed at link (`ld terminated with signal 7 [Bus error]`) when disk was full (93 MB free); the active scratch target was preserved. After removing 13 inactive tiny worktree `target` directories, free space was 3.9 GB. Reran the focused process-kill recovery test: passed 1/1. Reran the full `cargo test --locked -p plaesy --test run_crash_recovery`: passed 3/3, including worker entry and backup restore drill. Process-level crash-recovery evidence is now verified. Source search for `SessionStore`, `session-store facade`, `deferred-work settlement`, and `execution completion` in `crates/` found no matching runtime facade implementation. The task explicitly requires a worker/child persistence facade but this source tree search did not identify one; do not treat the existing runstore as session-store parity. Still open: implement or identify the required facade and parity tests; prove distinct persisted session-close/execution-completion/deferred-settlement outcomes; model ambiguous external outcomes; verify acceptance-evidence persistence and broader end-to-end integration. Task remains `doing`.
