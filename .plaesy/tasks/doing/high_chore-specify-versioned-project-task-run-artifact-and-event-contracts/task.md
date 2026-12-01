---
spec: plaesy-agent-platform
topic: chore-specify-versioned-project-task-run-artifact-and-event-contracts
title: Specify versioned project, task, run, artifact, and event contracts
phase: implement
status: doing
---

# Specify versioned project, task, run, artifact, and event contracts

## Goal

Definisikan kontrak domain versioned untuk project/task/run/artifact/event dan transisi lifecycle workflow terpilih.

## Scope

- Tidak membekukan semua-product API atau memilih transport/database tanpa keputusan owner.

## Non-goals

- Tidak membekukan semua-product API atau memilih transport/database tanpa keputusan owner.

- Do not infer parity or mark work complete without execution evidence.

## Deliverables

- Schema/ADR kontrak, lifecycle state machine, compatibility dan error semantics.
- Proposal kontrak: `docs/platform/contracts/project-task-run-artifact-event-v1.md` (draft; unresolved behavior remains UNKNOWN).

## Dependencies

- `high_chore-owner-decisions-for-first-replacement-slice` where decisions affect scope; document UNKNOWN blockers.

- Relevant audit/baseline tasks and approved spec/contract; do not begin dependent implementation before these are satisfied.

## Acceptance criteria

- [ ] Identitas stabil, ownership/scope, valid transitions, terminal states, cancellation, retry dan unknown outcomes didefinisikan.

- [ ] Schema versioning, compatibility, idempotency/correlation, event ordering serta error model tertulis.
- [ ] Setiap kontrak memiliki contoh valid/invalid dan skenario acceptance; unresolved behavior tetap UNKNOWN.

## Progress (2026-12-01)

Drafted `docs/platform/contracts/project-task-run-artifact-event-v1.md`. It defines v1 project/task/run/artifact/event shapes; project scoping; state and error semantics; idempotency, correlation and event ordering; valid/invalid examples; acceptance scenarios; and explicitly unresolved persistence/API/retry/retention choices. Grounded first-slice workflow and identity scope in `.plaesy/spec/first-replacement-vertical-slice/README.md` and `.plaesy/decisions.md`. Compared draft to `crates/plaesy/domain/workflow/src/task_run/mod.rs`; noted implementation retries increment attempt within same run ID, so contract flags ID choice for engineering confirmation. Re-ran `cargo test --locked -p plaesy-domain-workflow task_run` (6/6) and `cargo test --locked -p plaesy-adapter-runstore runstore` (4/4). At 2026-12-01 cleanup check, filesystem had 2.9 GB free (97% used). Preserved active scratch target; removed 13 inactive tiny `.worktrees/*/target` directories, freeing no measurable space. Recheck disk before large build/link tasks. Draft is not a frozen public API or database schema; engineering owner review and listed open decisions remain. Acceptance stays unchecked pending review and implementation/test alignment.
