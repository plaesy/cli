---
spec: plaesy-agent-platform
topic: feature-implement-durable-run-append-retry-torn-tail-recovery-and-shutdown-drain
title: Implement durable run append, retry, torn-tail recovery, and shutdown drain
phase: implement
status: review
---

# Implement durable run append, retry, torn-tail recovery, and shutdown drain

## Goal

Implementasikan durability dan recovery run store sesuai kontrak yang disetujui; jangan mengasumsikan format incumbent.

## Scope

- Perubahan dibatasi ke persistence Rust dan kontrak terpilih

- hindari migrasi produksi.

## Non-goals

- hindari migrasi produksi.

- Do not infer parity or mark work complete without execution evidence.

## Deliverables

- Store/event append semantics, retry queue, recovery, shutdown drain dan fault tests.

## Dependencies

- `high_chore-specify-versioned-project-task-run-artifact-and-event-contracts` — approve the persistence/event contract before implementation.
- `high_chore-establish-rust-security-and-release-quality-gates` — pinned toolchain and Rust quality gates.
- The approved child spec defines the fake-first, synthetic-only slice; selected-provider and unresolved scope decisions remain explicitly UNKNOWN.
- Relevant audit/baseline tasks and approved spec/contract; do not begin dependent implementation before these are satisfied.

## Acceptance criteria

- [ ] Append-vs-flush durability is specified in the approved contract and proved by focused fault-injection tests at each documented boundary.
- [ ] Retry preserves ordering and batch data; duplicate/replay is idempotent according to the approved contract, verified by deterministic tests.
- [ ] Torn-tail recovery preserves valid records and reports corruption without false success; tests cover partial final records and corruption before the tail.
- [ ] Shutdown drain/cancellation is bounded and tested; restart restores persistent state consistently, with interruption/restart tests.
- [ ] Schema migration compatibility policy is specified; migration tests cover supported versions without production data.
- [ ] Focused locked Rust tests and R14 format/Clippy gates pass; attach exact commands and results. No completion based only on task status or checklist presence.

## Parallel execution

- Lane: D (run and task persistence, recovery)
- Owned paths (exclusive write): `src/runstore/` (new module: append, retry, torn-tail recovery, shutdown drain)
- Integrator-only shared files, never edited inside a task: `Cargo.toml`, `Cargo.lock`, `src/lib.rs`, `src/main.rs`, `src/cli/mod.rs`, `.github/workflows/ci.yml`, `rust-toolchain.toml`
- Focused tests: `cargo test --locked runstore` passes with a non-zero test count.
- Claim rule: claim only when every dependency in `issue.json` is `done` and no unassigned-owner marker remains. Work in its own `git worktree` and branch.

## Progress (2026-11-19)

Implemented: checksummed append-only log with torn-tail report and corruption error (VS-10), shutdown drain that refuses new records, ordered retry queue with dead letters. Earlier gap note about process-kill tests is superseded by process-level recovery evidence recorded in the parent lifecycle task; this runstore-specific acceptance still requires focused fault tests at durability boundaries and bounded shutdown behavior.

## Progress (2026-12-01)

`CARGO_TARGET_DIR=/home/ubuntu/.hermes/cache/scratch/plaesy-relay-e2e-target cargo test --locked -p plaesy-adapter-runstore` passed 14/14 tests: 10 audit-store cases (roundtrip/filter/order/time bounds/limits, corruption, torn tail) and 4 runstore append/recovery cases (roundtrip ordering, newline rejection, torn tail, corruption before tail). This is focused package evidence only. Dependency `high_chore-specify-versioned-project-task-run-artifact-and-event-contracts` remains `doing`, so this task cannot be validated against an approved persistence contract yet; append-vs-flush fault injection, explicit migration policy/tests, bounded shutdown/cancellation tests, and R14 format/Clippy gates remain to verify. A new workflow unit test injects first-append failure during shutdown, verifies both queued records remain pending, verifies retry drains them, then verifies closure rejects further enqueue. `CARGO_TARGET_DIR=/home/ubuntu/.hermes/cache/scratch/plaesy-relay-e2e-target cargo test --locked -p plaesy-domain-workflow runstore_shutdown` passed 2/2; `cargo fmt --check` and `git diff --check` passed. This tests the drain abstraction, not OS-level file sync failures. A Linux-only `/dev/full` adapter test now verifies `RunLog::append` surfaces a real write failure: `CARGO_TARGET_DIR=/home/ubuntu/.hermes/cache/scratch/plaesy-relay-e2e-target cargo test --locked -p plaesy-adapter-runstore runstore_append_reports_full_device_write_failure` passed 1/1; it does not independently force `sync_data` failure. Status stays `review`; reviewer should not complete until dependency and acceptance are satisfied.
