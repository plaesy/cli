//! `plaesy operator`: find one run by its id, cancel/retry/recover it, and check queue health.
//!
//! The operator reads the same `<root>/.plaesy/runs.log` as `plaesy run`. Retry and recover check
//! authorization against the run's owner and record the decision in `.plaesy/audit.log`. The
//! audit label carries the task and run id, so the record can be traced back to the run. A denial
//! changes no run. A run log that cannot be read, or that ends in a torn record, is reported as
//! `queue unavailable`, never as an empty queue. Every line printed passes through the secret
//! redactor, and so does every error message.

use super::run::DEFAULT_MAX_ATTEMPTS;
use super::{common::find_root, project_authz as pa, run::open_log, run::stamp, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_adapter_runstore::RunLog;
use plaesy_domain_identity::authz::Action;
use plaesy_domain_identity::identity::PrincipalId;
use plaesy_domain_identity::secrets::redact_text;
use plaesy_domain_workflow::task_run::status::status_line;
use plaesy_domain_workflow::task_run::{
    list_runs, recover, replay, submit, CompletionOutcome, Event, Run, RunState,
};
use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{Display, Write as _};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Show one run by id: task, state, attempt, owner, timestamps, reason, and evidence
    Show {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Print one JSON object instead of a text line.
        #[arg(long)]
        json: bool,
    },
    /// Queue a new run of the same task after a run failed, timed out, or was cancelled
    Retry {
        /// Run id to retry. The run itself is not changed.
        #[arg(long)]
        run: String,
        /// Id of the new run. Generated when omitted. Must not already exist.
        #[arg(long = "new-run")]
        new_run: Option<String>,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Recover a run left running or interrupted. The operator confirms that no executor is alive
    Recover {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Cancel a queued or running run after checking the caller's authorization.
    Cancel {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Report whether the run queue is readable, and how many runs are in each state
    Status {
        /// Print one JSON object instead of text lines.
        #[arg(long)]
        json: bool,
    },
}

/// Runs the operator command in the project found from the working directory.
///
/// # Errors
///
/// Returns the command's error: no project, an unknown run, a denied action, a run that is not in
/// a state the action accepts, or a run queue that is unavailable.
pub fn run(args: &Args) -> CliResult {
    let root = find_root()?;
    match &args.command {
        Command::Show { run, json } => show_at(&root, run, *json),
        Command::Retry {
            run,
            new_run,
            principal,
        } => retry_at(&root, run, new_run.as_deref(), principal.as_deref()),
        Command::Recover { run, principal } => recover_at(&root, run, principal.as_deref()),
        Command::Cancel { run, principal } => cancel_at(&root, run, principal.as_deref()),
        Command::Status { json } => status_at(&root, *json),
    }
}

/// Prints one run. Reading a run needs no authorization; the output is redacted.
///
/// # Errors
///
/// Returns an error for an invalid id, an unknown run, or an unavailable run queue.
pub fn show_at(root: &Path, run_id: &str, json: bool) -> CliResult {
    pa::validate_id("run", run_id)?;
    let log = open_log(root).map_err(unavailable)?;
    let run = fetch(&log, run_id)?;
    if json {
        println!("{}", run_json(&run));
    } else {
        println!("{}", redact_text(&run_line(&run)));
    }
    Ok(())
}

/// Queues a new run of the same task as a run that ended in failure, timeout, or cancellation.
///
/// # Errors
///
/// Returns an error for an invalid id, a denied retry, a run in another state, an existing new
/// run id, or an unavailable run queue.
pub fn retry_at(
    root: &Path,
    run_id: &str,
    new_run: Option<&str>,
    principal: Option<&str>,
) -> CliResult {
    pa::validate_id("run", run_id)?;
    if let Some(id) = new_run {
        pa::validate_id("run", id)?;
    }
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    let log = open_log(root).map_err(unavailable)?;
    let run = fetch(&log, run_id)?;
    let action = Action::Retry {
        run_owner: PrincipalId::new(&run.owner),
        target: target_of(&run),
    };
    pa::authorize(root, &store, &caller, &action)?.map_err(pa::denied)?;
    if !matches!(
        run.state,
        RunState::Failed { .. } | RunState::TimedOut | RunState::Cancelled
    ) {
        return Err(format!(
            "run {run_id} is {}; only failed, timed_out, or cancelled runs can be retried",
            state_name(&run.state)
        )
        .into());
    }
    let new_id = new_run.map_or_else(|| format!("{run_id}-retry-{}", millis()), str::to_owned);
    pa::validate_id("run", &new_id)?;
    let mut queued = submit(&log, &run.task_id, &new_id, DEFAULT_MAX_ATTEMPTS, &caller)?;
    stamp(&log, &mut queued)?;
    println!("{} retry_of={run_id}", redact_text(&status_line(&queued)));
    Ok(())
}

/// Recovers a run left running or interrupted, using the controller's restart rule: the run is
/// requeued while attempts remain and failed with `retry_exhausted` otherwise.
///
/// # Errors
///
/// Returns an error for an invalid id, a denied recovery, a run in another state, or an
/// unavailable run queue.
pub fn recover_at(root: &Path, run_id: &str, principal: Option<&str>) -> CliResult {
    pa::validate_id("run", run_id)?;
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    let log = open_log(root).map_err(unavailable)?;
    let run = fetch(&log, run_id)?;
    let action = Action::Recover {
        run_owner: PrincipalId::new(&run.owner),
        target: target_of(&run),
    };
    pa::authorize(root, &store, &caller, &action)?.map_err(pa::denied)?;
    if !matches!(run.state, RunState::Running | RunState::Interrupted) {
        return Err(format!(
            "run {run_id} is {}; only running or interrupted runs can be recovered",
            state_name(&run.state)
        )
        .into());
    }
    let mut recovered =
        recover(&log, &run.task_id, &run.run_id, DEFAULT_MAX_ATTEMPTS).map_err(unavailable)?;
    stamp(&log, &mut recovered)?;
    println!("{}", redact_text(&run_line(&recovered)));
    Ok(())
}

/// Cancels a queued or running run and records the authorization decision in the audit log.
///
/// # Errors
///
/// Returns an error for an invalid id, a denied cancellation, a run in another state, or an
/// unavailable run queue.
pub fn cancel_at(root: &Path, run_id: &str, principal: Option<&str>) -> CliResult {
    pa::validate_id("run", run_id)?;
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    let log = open_log(root).map_err(unavailable)?;
    let mut run = fetch(&log, run_id)?;
    let action = Action::Cancel {
        run_owner: PrincipalId::new(&run.owner),
    };
    pa::authorize(root, &store, &caller, &action)?.map_err(pa::denied)?;
    if !matches!(
        run.state,
        RunState::Queued | RunState::Running | RunState::SessionClosed
    ) {
        return Err(format!(
            "run {run_id} is {}; only queued, running, or session_closed runs can be cancelled",
            state_name(&run.state)
        )
        .into());
    }
    run.apply_logged(&log, &Event::Cancel)
        .map_err(unavailable)?;
    stamp(&log, &mut run)?;
    println!("{}", redact_text(&run_line(&run)));
    Ok(())
}

/// Reports queue health. An unreadable or torn run log is an error, so the output never reads
/// as an empty queue.
///
/// # Errors
///
/// Returns `queue unavailable` when the run log cannot be read, migrated, or replayed.
pub fn status_at(root: &Path, json: bool) -> CliResult {
    let log = open_log(root).map_err(unavailable)?;
    let runs = list_runs(&log).map_err(unavailable)?;
    let mut counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for (task, run_id) in &runs {
        let run = replay(&log, task, run_id, DEFAULT_MAX_ATTEMPTS).map_err(unavailable)?;
        *counts.entry(state_name(&run.state)).or_insert(0) += 1;
    }
    if json {
        println!(
            "{}",
            serde_json::json!({ "queue": "ok", "runs": runs.len(), "states": counts })
        );
    } else {
        let mut text = format!("queue ok runs={}", runs.len());
        for (state, count) in &counts {
            let _ = write!(text, "\n{state}={count}");
        }
        println!("{text}");
    }
    Ok(())
}

/// Finds a run by id in the log and replays it. A missing id is a user error, not an outage.
fn fetch(log: &RunLog, run_id: &str) -> Result<Run, Box<dyn Error>> {
    let (task, _) = list_runs(log)
        .map_err(unavailable)?
        .into_iter()
        .find(|(_, run)| run == run_id)
        .ok_or_else(|| format!("no run named {run_id}"))?;
    replay(log, &task, run_id, DEFAULT_MAX_ATTEMPTS).map_err(unavailable)
}

/// Marks an error as a queue outage and redacts its text.
fn unavailable(error: impl Display) -> Box<dyn Error> {
    redact_text(&format!("queue unavailable: {error}")).into()
}

fn target_of(run: &Run) -> String {
    format!("{}/{}", run.task_id, run.run_id)
}

fn state_name(state: &RunState) -> &'static str {
    match state {
        RunState::Queued => "queued",
        RunState::Running => "running",
        RunState::Succeeded { .. } => "succeeded",
        RunState::Failed { .. } => "failed",
        RunState::TimedOut => "timed_out",
        RunState::Cancelled => "cancelled",
        RunState::Interrupted => "interrupted",
        RunState::AmbiguousExternalOutcome { .. } => "ambiguous_external_outcome",
        RunState::SessionClosed => "session_closed",
        RunState::ExecutionCompleted { .. } => "execution_completed",
        RunState::WaitingForDeferredWork => "waiting_for_deferred_work",
        RunState::DeferredWorkSettled { .. } => "deferred_work_settled",
    }
}

/// Reason and evidence of a run, when its state carries them.
fn detail(state: &RunState) -> (Option<&str>, Option<&str>) {
    match state {
        RunState::Failed { reason } => (Some(reason), None),
        RunState::Succeeded { evidence } => (None, Some(evidence)),
        RunState::AmbiguousExternalOutcome { reason } => (Some(reason), None),
        RunState::ExecutionCompleted { outcome } => match outcome {
            CompletionOutcome::Succeeded { evidence } => (None, Some(evidence)),
            CompletionOutcome::Failed { reason } | CompletionOutcome::Unknown { reason } => {
                (Some(reason), None)
            }
        },
        RunState::DeferredWorkSettled { reason } => (Some(reason), None),
        _ => (None, None),
    }
}

fn time_text(value: Option<u64>) -> String {
    value.map_or_else(|| "unknown".to_owned(), |unix| unix.to_string())
}

fn run_line(run: &Run) -> String {
    let (reason, evidence) = detail(&run.state);
    let mut line = format!(
        "task={} run={} attempt={}/{} state={} owner={} created_at={} updated_at={}",
        run.task_id,
        run.run_id,
        run.attempt,
        run.max_attempts,
        state_name(&run.state),
        run.owner,
        time_text(run.created_at),
        time_text(run.updated_at),
    );
    if let Some(reason) = reason {
        let _ = write!(line, " reason={reason}");
    }
    if let Some(evidence) = evidence {
        let _ = write!(line, " evidence={evidence}");
    }
    redact_text(&line)
}

fn run_json(run: &Run) -> serde_json::Value {
    let (reason, evidence) = detail(&run.state);
    let outcome = match &run.state {
        RunState::ExecutionCompleted { outcome } => Some(match outcome {
            CompletionOutcome::Succeeded { .. } => "succeeded",
            CompletionOutcome::Failed { .. } => "failed",
            CompletionOutcome::Unknown { .. } => "unknown",
        }),
        _ => None,
    };
    serde_json::json!({
        "task": redact_text(&run.task_id),
        "run": redact_text(&run.run_id),
        "attempt": run.attempt,
        "max_attempts": run.max_attempts,
        "state": state_name(&run.state),
        "owner": redact_text(&run.owner),
        "created_at": run.created_at,
        "updated_at": run.updated_at,
        "reason": reason.map(redact_text),
        "evidence": evidence.map(redact_text),
        "outcome": outcome,
    })
}

fn millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis())
}

#[cfg(test)]
#[path = "operator_test.rs"]
mod operator_test;
