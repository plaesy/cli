//! `plaesy run exec`, `plaesy run list`, and `plaesy run show`: execute a run through the fake
//! adapter and record every step in the run log (spec section 4, VS-02, VS-03, VS-09, VS-16).
//!
//! `exec` checks the start permission, applies the controller restart rule when an earlier
//! process left the run `running`, starts the run, runs the adapter, stores a success's evidence
//! before it records `complete`, and records the terminal event. Only the fake adapter is wired.
//! `exec` takes no lock: run one `exec` per run at a time.

use super::{find_run, open_log, DEFAULT_MAX_ATTEMPTS};
use crate::cli::{project_authz as pa, CliResult};
use plaesy_adapter_runtime::adapter::{
    outcome_violations, CancelFlag, ExecutionAdapter, FakeAdapter, Outcome, Script,
};
use plaesy_common::evidence::EvidenceStore;
use plaesy_domain_identity::authz::Action;
use plaesy_domain_identity::identity::PrincipalId;
use plaesy_domain_workflow::task_run::status::status_line;
use plaesy_domain_workflow::task_run::{list_runs, recover, replay, Event, Run, RunState};
use serde_json::{json, Value};
use std::path::Path;

/// Scripted outcome of the fake adapter, chosen with `plaesy run exec --outcome`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum FakeOutcome {
    /// The run succeeds and its evidence is stored.
    Succeed,
    /// The run fails with the `--reason` text.
    Fail,
    /// The run times out.
    Timeout,
    /// The run is cancelled.
    Cancel,
}

/// Directory under `.plaesy` that holds success evidence, one file per SHA-256.
pub const EVIDENCE_DIR: &str = "evidence";

/// Executes a run through the fake adapter and records the outcome.
///
/// Exit status is success whenever the outcome was recorded, including a scripted failure. The
/// printed state says which outcome it was.
///
/// # Errors
///
/// Returns an error for an invalid id or reason, a denied start, a run that cannot start from
/// its state, or a log or evidence failure before the outcome was recorded.
pub fn exec_at(
    root: &Path,
    run_id: &str,
    principal: Option<&str>,
    outcome: FakeOutcome,
    reason: &str,
) -> CliResult {
    pa::validate_id("run", run_id)?;
    if reason.trim().is_empty() || reason.contains(['\n', '\r']) {
        return Err("reason must not be empty and must not contain a line break".into());
    }
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    let log = open_log(root)?;
    let mut run = find_run(&log, run_id)?;
    let owner = PrincipalId::new(&run.owner);
    pa::authorize(root, &store, &caller, &Action::Start { run_owner: owner })?
        .map_err(pa::denied)?;
    if run.state == RunState::Running {
        // No executor from this process owns the run, so the controller restart rule applies.
        let task = run.task_id.clone();
        run = recover(&log, &task, run_id, run.max_attempts)?;
    }
    if run.state != RunState::Queued {
        return Err(format!("run cannot start from its state: {}", status_line(&run)).into());
    }
    run.apply_logged(&log, &Event::Start)?;

    let mut adapter = FakeAdapter::new(script(outcome, run_id, &run, reason));
    let result = adapter.execute(&run.task_id, &CancelFlag::new());
    let event = if outcome_violations(&result).is_empty() {
        event_for(root, &result)
    } else {
        Event::Fail {
            reason: "adapter_contract_violation".to_owned(),
        }
    };
    run.apply_logged(&log, &event)?;
    println!("{} owner={}", status_line(&run), run.owner);
    Ok(())
}

/// The adapter script for a requested outcome. The success evidence names the run and attempt.
fn script(outcome: FakeOutcome, run_id: &str, run: &Run, reason: &str) -> Script {
    match outcome {
        FakeOutcome::Succeed => Script::Succeed(format!(
            "plaesy fake run {run_id} task {} attempt {}\n",
            run.task_id, run.attempt
        )),
        FakeOutcome::Fail => Script::Fail(reason.to_owned()),
        FakeOutcome::Timeout => Script::Timeout,
        FakeOutcome::Cancel => Script::Cancel,
    }
}

/// Maps an adapter outcome to the event to record. A success is recorded only after its evidence
/// is stored, and a failed store is recorded as a failure rather than a success.
fn event_for(root: &Path, outcome: &Outcome) -> Event {
    match outcome {
        Outcome::Succeeded { evidence } => {
            let store = EvidenceStore::open(root.join(".plaesy").join(EVIDENCE_DIR));
            match store.put(evidence.as_bytes()) {
                Ok(stored) => Event::Complete {
                    evidence: format!("sha256:{}", stored.sha256),
                },
                Err(_) => Event::Fail {
                    reason: "evidence_write_failed".to_owned(),
                },
            }
        }
        Outcome::Failed { reason } => Event::Fail {
            reason: reason.clone(),
        },
        Outcome::TimedOut => Event::Timeout,
        Outcome::Cancelled => Event::Cancel,
    }
}

/// Lists every run in the project's run log, in order of first appearance.
///
/// Read-only. Like `plaesy audit list`, it needs no principal.
///
/// # Errors
///
/// Returns an error when the run log cannot be read or migrated.
pub fn list_at(root: &Path, as_json: bool) -> CliResult {
    let log = open_log(root)?;
    let mut runs = Vec::new();
    for (task, run_id) in list_runs(&log)? {
        runs.push(replay(&log, &task, &run_id, DEFAULT_MAX_ATTEMPTS)?);
    }
    if as_json {
        let values: Vec<Value> = runs.iter().map(run_json).collect();
        println!("{}", serde_json::to_string_pretty(&values)?);
    } else {
        for run in &runs {
            println!("{} owner={}", status_line(run), run.owner);
        }
    }
    Ok(())
}

/// Shows one run from the run log.
///
/// Read-only, like `list_at`.
///
/// # Errors
///
/// Returns an error when the run is unknown or the run log cannot be read or migrated.
pub fn show_at(root: &Path, run_id: &str, as_json: bool) -> CliResult {
    pa::validate_id("run", run_id)?;
    let log = open_log(root)?;
    let run = find_run(&log, run_id)?;
    if as_json {
        println!("{}", serde_json::to_string_pretty(&run_json(&run))?);
    } else {
        println!("{} owner={}", status_line(&run), run.owner);
    }
    Ok(())
}

/// JSON view of a run. `evidence` is the stored SHA-256 when the run succeeded, otherwise null.
fn run_json(run: &Run) -> Value {
    let (state, evidence) = match &run.state {
        RunState::Queued => ("queued", None),
        RunState::Running => ("running", None),
        RunState::Succeeded { evidence } => ("succeeded", Some(evidence.clone())),
        RunState::Failed { .. } => ("failed", None),
        RunState::TimedOut => ("timed_out", None),
        RunState::Cancelled => ("cancelled", None),
        RunState::Interrupted => ("interrupted", None),
        RunState::AmbiguousExternalOutcome { .. } => ("ambiguous_external", None),
    };
    json!({
        "task_id": run.task_id,
        "run_id": run.run_id,
        "attempt": run.attempt,
        "max_attempts": run.max_attempts,
        "state": state,
        "owner": run.owner,
        "evidence": evidence,
        "status": status_line(run),
    })
}

#[cfg(test)]
#[path = "run_exec_test.rs"]
mod run_exec_test;
