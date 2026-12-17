# Finish Durable Task Run Lifecycle and Recovery

> **For Hermes:** Use subagent-driven-development skill to implement this plan task-by-task.

**Goal:** Complete the remaining lifecycle task without claiming success until session-store parity, recovery reconciliation, integration evidence, and GitHub Project status are all verified.

**Architecture:** Keep `RunSink`/`RunLog` as the canonical append/recover boundary. Add a narrow worker/child persistence facade only for operations actually used by runtime consumers; unsupported operations must fail closed. Keep external side effects behind the existing fake/adapter boundary until reconciliation and idempotency tests pass.

**Tech Stack:** Rust workspace, Cargo locked tests, `plaesy-domain-workflow`, `plaesy-adapter-runstore`, `plaesy-interface-cli`, local Plaesy task vault, authenticated `gh` Project commands.

---

## Current verified baseline

- Local task: `C:/Users/User/_/projects/plaesy-cli/tasks/doing/critical_feature-implement-durable-task-run-lifecycle-and-recovery/task.md`
- Project item: `PVTI_lADODbNEp84BtwE5zhPkGdw`
- Project status: `In Progress / In Progress`
- Domain lifecycle tests: 22 passed
- CLI `run_exec` tests: 8 passed
- CLI check and touched-crate clippy: passed
- Remaining gaps: session-store facade parity, interrupted/ambiguous recovery, full acceptance validation, and stale validator paths.

## Phase 1: Establish the canonical operation inventory

### Task 1: Trace runtime consumers

**Files to inspect:**
- `crates/plaesy/interface/acp/src/lib.rs`
- `crates/plaesy/service/src/documents.rs`
- `crates/plaesy/domain/workflow/src/runstore/mod.rs`
- `crates/plaesy/adapter/runstore/src/lib.rs`
- all runtime/session consumers found by `search_files`.

**Steps:**
1. Enumerate every persistence operation called by runtime consumers: create, load, append, recover, list, update, artifact lookup, and delete where applicable.
2. Record the exact method signature, ownership boundary, error behavior, and whether the operation is required for this lifecycle task.
3. Do not implement methods that have no current runtime consumer.

**Gate:** Produce a checked-in inventory document or task evidence table listing canonical operation, facade operation, consumer, and unsupported behavior.

### Task 2: Define the narrow worker/child facade

**Likely files:**
- `crates/plaesy/domain/workflow/src/runstore/mod.rs`
- a new facade module under the owning runtime/domain crate only if the inventory proves it is needed.

**Steps:**
1. Add a trait whose methods mirror the canonical operations exactly where required.
2. Delegate supported operations to `RunSink`/`RunLog` without changing event ordering.
3. Return a typed unsupported-operation error for anything outside the inventory.
4. Add parity tests comparing facade results with direct canonical-store results.

**Gate:** Facade parity tests pass; no adapter or CLI consumer can silently use an incomplete substitute.

## Phase 2: Close recovery and ambiguity semantics

### Task 3: Add interrupted-run reconciliation tests first

**Files:**
- `crates/plaesy/domain/workflow/src/task_run/task_run_test.rs`
- `crates/plaesy/adapter/runstore/*` recovery tests
- `crates/plaesy/plaesy/tests/run_crash_recovery.rs` where process-level evidence is needed.

**Steps:**
1. Add a failing test for a running run that is interrupted and then requeued within retry policy.
2. Add a failing test for retry exhaustion producing a truthful terminal failure.
3. Add a failing test proving stable `run_id` and incremented `attempt` after restart.
4. Implement only the minimum transition/recovery change required.
5. Re-run focused tests after each change.

### Task 4: Preserve ambiguous external outcomes

**Files:**
- `crates/plaesy/domain/workflow/src/task_run/mod.rs`
- recovery/replay tests.

**Steps:**
1. Add a failing test proving an uncertain external result is persisted as `AmbiguousExternalOutcome`, not inferred success.
2. Verify replay preserves the outcome and does not auto-requeue it without an explicit reconciliation command.
3. Define the reconciliation result boundary as an adapter-facing operation; do not enable production side effects.
4. Add idempotency tests for repeated reconciliation and conflicting key reuse.

**Gate:** No recovery path silently converts ambiguous state to success or failure.

## Phase 3: Verify deferred settlement and evidence

### Task 5: Exercise the full lifecycle path

**Files:**
- `crates/plaesy/interface/cli/src/cli/run_exec.rs`
- `crates/plaesy/interface/cli/src/cli/run_exec_test.rs`
- `crates/plaesy/domain/workflow/src/task_run/task_run_test.rs`.

**Steps:**
1. Add a failing integration test for session close → execution completion → waiting for deferred work → settlement.
2. Assert each event is appended in order and replay produces the same state.
3. Assert success evidence is a stored artifact reference with a verifiable hash.
4. Assert completion failure and unknown outcomes preserve their explicit outcome kind in CLI output and JSON.

**Gate:** The real fake-adapter CLI path emits the new lifecycle events and produces durable evidence.

## Phase 4: Repair acceptance evidence and validate

### Task 6: Make task checks portable

**Files:**
- `C:/Users/User/_/projects/plaesy-cli/tasks/doing/critical_feature-implement-durable-task-run-lifecycle-and-recovery/contracts.json`
- task file evidence section.

**Steps:**
1. Replace checks that assume `.plaesy/tasks/...` exists inside the repository with `target/debug/plaesy.exe --plain tasks show ...` or another repository-supported task lookup.
2. Add explicit checks for domain lifecycle tests, CLI lifecycle tests, facade parity tests, and recovery integration tests.
3. Clear stale receipts before validation; never reuse a receipt whose output hash changed.
4. Run `target/debug/plaesy.exe --plain tasks validate --run ...` and require every check to pass.

### Task 7: Review and complete the local task

**Steps:**
1. Run spec review against the ratified contract.
2. Run quality review after all fixes.
3. Verify `cargo test --workspace --locked` only if resource capacity permits; otherwise record exact scoped gates and blocker.
4. Run final diff, format, clippy, and integration checks.
5. Move the task `doing → review → done` only after validation passes and `tasks complete` records the reviewer decision.

## Phase 5: Synchronize GitHub Project

### Task 8: Update and verify Project status

**Steps:**
1. Keep `PVTI_lADODbNEp84BtwE5zhPkGdw` as `In Progress / In Progress` while any acceptance item remains open.
2. After local completion, set both Project status fields to `Done`.
3. Re-read the exact item with `gh project item-list` and verify the status pair.
4. Recount local task folders and Project status pairs; totals must agree before reporting completion.

## Acceptance gates

The lifecycle task is complete only when all are true:

- canonical session-store operation inventory exists;
- worker/child facade parity tests pass and unsupported operations fail closed;
- session close, execution completion, deferred settlement, interrupted recovery, and ambiguous outcomes are persisted and replayed distinctly;
- idempotency and evidence references are tested;
- domain, CLI, adapter, and recovery integration tests pass;
- task validation reports every checklist item passed with current receipts;
- local task is in `done`;
- GitHub Project item is freshly verified as `Done / Done`.

Until then, report the task as `In Progress`, not complete.
