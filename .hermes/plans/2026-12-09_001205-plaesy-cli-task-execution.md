# Plaesy CLI Task Execution Plan

> **For Hermes:** Use the `subagent-driven-development` skill to implement this plan task-by-task.

**Goal:** Turn the 132-task private GitHub Project backlog into verified, incremental Plaesy CLI changes without reimplementing already completed work or exposing draft work publicly.

**Architecture:** GitHub Project #1 is the private execution index. The Plaesy task metadata remains the detailed source for contracts and dependencies during the transition. Implementation proceeds in dependency-aware waves, with one focused task per change, TDD evidence, spec review, quality review, and integration verification before completion.

**Tech Stack:** Rust workspace, Cargo, Plaesy CLI task contracts, GitHub Project draft items, `gh` CLI.

---

## Current Context

- Project `plaesy/cli` is on `main`, clean, and one commit behind `origin/main`.
- The private Project `plaesy/cli` #1 contains 132 draft items.
- Import verification: 132 task IDs, zero duplicates, zero absolute local paths, `public: false`.
- Source task distribution: 53 backlog, 5 doing, 9 review, 65 done.
- Source task types: 23 bugs, 90 tasks, 11 subtasks, 8 stories.
- Dependency analysis found zero missing dependencies and zero dependency cycles.
- Active work is 67 tasks after excluding the 65 tasks already marked done.
- Active dependency graph has seven waves with sizes 38, 8, 6, 2, 1, 12, and 1. These are dependency waves, not permission to run 38 code changes concurrently.
- Wave 1 progress: BUG-DASH-002 is verified and moved to Done in both the task vault and the private Project.
- The durable task-run lifecycle task is now Blocked because its canonical project/task/run/artifact/event contract and session-store operation inventory are not ratified.
- A draft contract was restored at `docs/platform/contracts/project-task-run-artifact-event-v1.md`; it intentionally leaves persistence, transport, retry, retention, and facade-boundary decisions UNKNOWN.

## Scope Rules

1. Do not reimplement the 65 `done` tasks. Reconcile their evidence first and reopen only when a current check disproves completion.
2. Start with the 5 `doing` and 9 `review` tasks before selecting new backlog work.
3. Treat each bug, contract, feature, audit, and verification task as a separate acceptance unit.
4. Do not expose private draft descriptions, worker notes, local paths, receipts, or credentials through public issues.
5. Do not commit, push, merge, or rewrite history without the applicable user approval.
6. A task is not done because code exists; its contract checks, focused tests, regression tests, and relevant workspace checks must pass.

## Phase 0: Baseline and Reconciliation

### Task 0.1: Freeze the execution baseline

**Objective:** Record the repository, Project, and task counts before implementation.

**Files:**

- Create or update: `.hermes/plans/2026-12-09_001205-plaesy-cli-task-execution.md`
- External read: private GitHub Project #1

**Checks:**

- `git status --short --branch`
- `gh project view 1 --owner plaesy --format json`
- `gh project item-list 1 --owner plaesy --format json --limit 300`
- `gh project field-list 1 --owner plaesy --format json`

**Acceptance:** Main worktree state and Project visibility/item count are captured; Project remains private.

### Task 0.2: Reconcile completed work

**Objective:** Verify the 65 `done` task contracts and receipts before treating them as shipped.

**Files:**

- Read: source task `task.md`, `issue.json`, and `contracts.json`
- Read: repository implementation and tests named by each contract

**Checks:**

- `plaesy tasks validate`
- `plaesy tasks validate --run` only for trusted contracts after inspecting commands
- `make test`
- `make lint`
- `make fmt-check`

**Acceptance:** Each completed task is either evidence-backed and retained as Done, or returned to an active Project status with a concrete failing check.

## Phase 1: Finish Existing Active Work

Work in this order, one task at a time unless file ownership is proven disjoint:

1. The five `doing` items, starting with `critical_feature-implement-durable-task-run-lifecycle-and-recovery`.
2. The nine `review` items, starting with the gateway, HTTP/CORS, dashboard, and UI bugs.
3. Any task whose review result blocks a dependent task.

For each item:

1. Read the full Project draft body and the source task contract.
2. Trace the implementation and tests before editing.
3. Write or update a focused failing test.
4. Run the narrow test and capture RED evidence.
5. Implement the smallest change that satisfies the contract.
6. Run the focused test and capture GREEN evidence.
7. Run the relevant package/workspace checks.
8. Run a spec-compliance review.
9. Run a code-quality/security review when the change touches auth, input, storage, paths, external APIs, or secrets.
10. Update the Project item to Review or Done only after evidence is read back.

## Phase 2: Contracts, Architecture, and Safety Foundations

Implement only after Phase 1 has cleared conflicting active work. Prioritize the foundational items that unblock many dependents:

- `high_chore-define-rust-domain-architecture-and-approved-deployment-boundaries`
- `high_chore-specify-versioned-project-task-run-artifact-and-event-contracts`
- `high_chore-specify-data-portability-and-source-migration-contracts`
- `high_contract-expected-rules`
- `high_chore-establish-rust-security-and-release-quality-gates`
- `high_feature-enforce-isolated-concurrent-agent-changes`
- `high_validate-behaviour-gate`
- `high_validate-exit-code`
- runtime, authorization, secret-reference, audit, and durable-run tasks whose dependencies are satisfied

Each contract task must produce a versioned decision or schema, compatibility notes, and executable checks. Do not convert a proposal or audit recommendation into an implementation decision without recording the decision boundary.

## Phase 3: Runtime and Operator Vertical Slice

Build and verify one end-to-end operational slice before broad feature expansion:

1. Durable task/run lifecycle and recovery.
2. Authenticated identity and policy boundary.
3. Approval, secret-reference, and audit controls.
4. Bounded supervised execution and usage reporting.
5. Operator observability, recovery controls, relay release/purge, and automation controls.
6. Source-specific migration and reconciliation for one selected workflow.

Acceptance for the slice:

- CLI/API behavior is exercised through the real entry point.
- Restart, retry, failure, cancellation, authorization denial, and recovery paths have tests.
- Persisted state and emitted evidence agree after restart.
- No design-only artifact is claimed as runtime support.

## Phase 4: Selected Product Workflows

Do not implement every audited incumbent feature. Use the existing selection tasks as gates:

- agent execution and learning
- approved OS automation
- design/prototyping
- document authoring
- investigate/build/compare
- presentation authoring
- project portfolio management
- remote runtime/relay
- visual workspace and parallel coding
- work management and governance
- provenance-aware knowledge and memory

For each workflow:

1. Confirm the selection decision and non-goals.
2. Define the smallest vertical slice.
3. Reuse existing adapters and contracts.
4. Add unit, integration, and user-flow evidence.
5. Keep external adapters design-only until authentication, persistence, failure handling, and tests exist.

## Phase 5: Visual Flow and Design-Code Work

Execute the visual-flow dependency chain only after its IR and architecture decisions are approved:

1. Visual flow IR core in Rust.
2. Dioxus web editor and Rust codegen adapter.
3. Visual flow editor and codegen.
4. Design-code IR round trip.
5. Cross-incumbent capability and evidence audits that depend on the above.

Acceptance includes round-trip preservation, invalid-input diagnostics, deterministic code generation, and browser/API evidence for user-visible behavior.

## Phase 6: NFR, Parity, and Release Gate

Run the remaining research and verification tasks against the implemented slices:

- local hardware capacity baseline
- control-plane availability measurement
- target deployment NFR qualification
- install/backup/restore/rollback lifecycle
- incumbent recovery and parity research
- canonical capability inventory
- evidence-backed audits
- incumbent parallel-run and cutover gate

The cutover task remains blocked until parity evidence, migration reconciliation, rollback procedure, and owner approval all exist.

## Task Completion Contract

Every implementation task must leave:

- source and Project status aligned
- a focused test or an explicit reason a test is not applicable
- acceptance evidence in the task contract/receipt
- `git diff --check` clean
- relevant `make test`, `make lint`, or `make fmt-check` result
- review outcome recorded
- no unapproved public promotion

Use the repository's Makefile targets:

```text
make test
make lint
make fmt
make fmt-check
```

## Project Operations

- Keep `Public Ready = No` until the owner explicitly approves publication.
- Use `Plaesy Status` for the exact lifecycle and built-in `Status` for the coarse board view.
- Move an item to `In Progress` only when implementation has started.
- Move an item to `Review` only after focused tests pass.
- Move an item to `Done` only after contract evidence and read-back verification pass.
- Use `Blocked` when a dependency, product decision, or failing external prerequisite prevents work.
- Do not create public GitHub issues for draft work.

## Delegation and Review Gate

Use `subagent-driven-development` for independent implementation tasks, but never dispatch overlapping tasks that touch the same files. Every delegated task receives its full acceptance criteria and repository context; do not make the worker rediscover the plan.

**Gate 1 — Plan approval:** Do not begin code implementation from this plan until the user approves the wave/order or explicitly authorizes execution.

**Gate 2 — Commit approval:** Before committing any implementation batch, present the diff summary, tests, and proposed conventional commit message. Do not push to `main` or `dev` without explicit approval.

## Risks and Open Decisions

- The 67 active tasks span multiple product areas; “implement all” is a program, not one coding change.
- The active graph has broad parallelism, but shared Rust crates and contracts create ownership conflicts; concurrency must be decided per file set.
- Several tasks are research, audit, or decision work, not direct code work.
- The source task vault and private Project may diverge unless every status update is read back.
- Public promotion policy is intentionally unresolved until a task is explicitly marked `Public Ready = Yes`.

## Approval Request

Approve one of these execution scopes before code work begins:

1. **Wave 1 only:** finish the 5 `doing` and 9 `review` tasks.
2. **Foundation program:** Wave 1 plus contracts, runtime, authorization, and safety foundations.
3. **Full program:** execute all 67 active tasks in dependency order, with the 65 completed tasks only reconciled.
