# Acceptance crosswalk: investigate/build/compare and OS automation workflows

Measured status of the two tasks `high_feature-deliver-selected-investigate-build-compare-workflow` and `high_feature-deliver-selected-approved-os-automation-workflow`. A row is `met` only when the named test ran and passed in this checkout. Anything else stays `open` or `UNKNOWN`.

Scope of evidence: scoped `cargo test -p <crate>` runs only. The owner-only workspace gate (`make verify`) has not been run.

## Investigate, build, compare

| Acceptance criterion | Evidence | Status |
|---|---|---|
| Each stage has inputs, outputs, permissions, timeout and failure semantics | `StageSpec`, `Plan` in `interface/cli/src/cli/workflow.rs`; `workflow_spec_*` tests; `investigate_next_step_matrix`; `investigate_non_zero_exit_stops_the_run...` | met (scoped) |
| Evidence binds source revision, command/environment and result; unsupported claims stay UNKNOWN | `Evidence` in `domain/workflow/src/investigate/mod.rs`; `investigate_evidence_survives_log_round_trip`; `investigate_compare_missing_evidence_is_unknown_never_pass`; `workflow_criterion_on_missing_evidence_is_unknown_not_pass` | met (scoped) |
| Untrusted input cannot override authorization or cause undeclared external effects | `investigate_refused_stage_runs_nothing_and_writes_no_record`; `workflow_unapproved_program_is_refused_and_runs_nothing`; `workflow_relative_program_is_rejected_before_anything_runs`; `workflow_criteria_decide_the_verdict_not_the_output_text` | met (scoped) |
| Retry and recovery do not duplicate non-idempotent side effects | `investigate_crash_mid_stage_does_not_duplicate_non_idempotent_side_effect`; `investigate_crash_mid_idempotent_stage_runs_it_again_after_restart`; `workflow_approved_program_runs_once_and_resumes_without_repeating` | met (scoped) |
| Disposable E2E and Rust quality gates pass | `crates/plaesy/plaesy/tests/workflow_investigate_cli.rs` (fixture: the `plaesy` binary itself); scoped clippy and fmt | partial: E2E run recorded in the task report; workspace gate not run |
| Update measured capability and acceptance crosswalk | this file | met |

Open, not decided by the worker:

- The compare criteria "from audit" are not defined. The audit task `high_chore-complete-evidence-backed-feature-audit-for-11-incumbents` is still in backlog. The mechanism ships; the concrete incumbent criteria stay `UNKNOWN` until that audit names them.
- The dependencies `high_chore-owner-decisions-for-first-replacement-slice` and `critical_feature-specify-first-replacement-vertical-slice` are done. The audit dependency is not.

## OS automation

Status: mechanism in progress. See the task report for the platform decision that the owner must confirm.

| Acceptance criterion | Evidence | Status |
|---|---|---|
| Supported OS/platform and allowed actions are explicitly approved and pinned | Pinned approval file; default empty (deny all). Platform and action list are UNKNOWN until the owner approves them | open (needs owner input) |
| Every action is least-privilege, scoped, auditable and denied without grant | Pending | open |
| Synthetic secrets and prohibited actions produce no side effects; cancel and timeout honored | Pending | open |
| Isolation, failure recovery and operator-visible status pass on the declared platform | Pending | open |
| Rust gates and platform-specific E2E evidence pass | Pending | open |
| Update measured capability and acceptance crosswalk | this file | met |
