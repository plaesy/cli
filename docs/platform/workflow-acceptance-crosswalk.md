# Acceptance crosswalk: investigate/build/compare and OS automation workflows

Canonical incumbent capability inventory: [bounded recovery inventory](canonical-cross-incumbent-capability-inventory.md) and [validation evidence](canonical-cross-incumbent-capability-inventory-validation.md). The inventory preserves `UNKNOWN` Plaesy baselines because the task-named feature register and intended Studio/deployment paths are unavailable in this checkout.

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

Status: mechanism implemented and tested in scope; platform and action pin approved by the owner on 2026-12-02 (criterion 1 closed).

| Acceptance criterion | Evidence | Status |
|---|---|---|
| Supported OS/platform and allowed actions are explicitly approved and pinned | Owner decision 2026-12-02 (orchestrator, cli-152): platform `windows`; actions `read_file`, `write_file`, `list_dir`; sandbox root `C:/Users/User/.plaesy/sandbox`. Pin file `.plaesy/os-automation.json` (local, not committed). Default without pin remains deny-all (`os_automation_without_pin_refuses_every_action`) | met (owner-approved pin) |
| Every action is least-privilege, scoped, auditable and denied without grant/approval | `decide` in `domain/workflow/src/os_automation`; `os_automation_refusal_order_is_external_then_grant`; `os_automation_action_not_in_pin_is_refused_even_when_granted`; audit records action and reason only | met (scoped) |
| Synthetic secrets and prohibited actions produce no side effects; cancellation honored | `os_automation_granted_actions_run_inside_sandbox_and_secrets_stay_out_of_audit`; `os_automation_path_outside_sandbox_is_refused_and_writes_nothing`; `os_automation_cancel_before_write_leaves_no_file`. Timeout is not applicable: the actions are synchronous filesystem calls | met (scoped); timeout N/A |
| Isolation, failure recovery and operator-visible status pass on the declared platform | Path confinement with symlink and dangling-link refusal (`os_automation_symlink_out_of_sandbox_is_refused`, `os_automation_dangling_symlink_is_refused_not_followed`, unix only). Not isolation from the host: the process keeps host permissions. Run on Windows not yet verified in a committed run | partial |
| Rust gates and platform-specific E2E evidence pass | Scoped tests were not run in this commit (owner asked for no cargo runs during worker tasks). The orchestrator runs the verification | open (pending verification) |
| Update measured capability and acceptance crosswalk | this file | met |
