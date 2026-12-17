//! `plaesy run`: submit, start, and cancel runs in the project's run log (spec section 12.4).
//!
//! Runs are kept in `<root>/.plaesy/runs.log`. Each command checks the caller's authorization
//! first and records the decision in `.plaesy/audit.log`. A denial changes no run. Opening the
//! log migrates older logs (spec section 12.3), even for a command that is then denied.

use super::{common::find_root, project_authz as pa, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_adapter_runstore::RunLog;
use plaesy_domain_identity::authz::Action;
use plaesy_domain_identity::identity::PrincipalId;
use plaesy_domain_workflow::task_run::migrate::open_run_log;
use plaesy_domain_workflow::task_run::status::status_line;
use plaesy_domain_workflow::task_run::{list_runs, replay, submit_scoped, Event, Run};
use std::error::Error;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Attempts per run. This is the proposed default in spec section 4, owner to confirm.
pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Queue a run of a task. The caller becomes the run's owner.
    Submit {
        /// Task id.
        #[arg(long)]
        task: String,
        /// Run id. Generated when omitted. Must not already exist.
        #[arg(long)]
        run: Option<String>,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
        /// Project identity persisted with the run.
        #[arg(long)]
        project: Option<String>,
        /// Controller session identity persisted with the run.
        #[arg(long)]
        session: Option<String>,
        /// Idempotency identity for the protected execution request.
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// Move a queued run to running. Records the transition only; no adapter runs.
    Start {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Cancel a queued or running run.
    Cancel {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Start a queued run and execute it through the fake adapter. The outcome and its evidence
    /// are recorded in the run log. A run left `running` by an earlier process is recovered first.
    Exec {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
        /// Scripted fake outcome.
        #[arg(long, value_enum, default_value_t = FakeOutcome::Succeed)]
        outcome: FakeOutcome,
        /// Failure reason, used with `--outcome fail`.
        #[arg(long, default_value = "scripted_failure")]
        reason: String,
    },
    /// Record deferred-work settlement after execution completion.
    Settle {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
        /// Settlement reason.
        #[arg(long)]
        reason: String,
    },
    /// Reconcile an ambiguous external operation through the fake execution adapter.
    Reconcile {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
        /// Provider project identity. Derived from the persisted run when omitted.
        #[arg(long)]
        project: Option<String>,
        /// Provider attempt identity. Derived from the persisted run when omitted.
        #[arg(long)]
        attempt: Option<u32>,
        /// Provider idempotency identity. Derived from the persisted run when omitted.
        #[arg(long)]
        idempotency_key: Option<String>,
    },
    /// List every run in the project's run log. Read-only.
    List {
        /// Print a JSON array.
        #[arg(long)]
        json: bool,
    },
    /// Show one run from the run log. Read-only.
    Show {
        /// Run id.
        #[arg(long)]
        run: String,
        /// Print a JSON object.
        #[arg(long)]
        json: bool,
    },
}

/// The state change a start or cancel command asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Start,
    Cancel,
}

/// Runs the run command in the project found from the working directory.
///
/// # Errors
///
/// Returns the error of the command: no project, a denied action, an invalid transition, or a
/// run log that cannot be read or migrated.
pub fn run(args: &Args) -> CliResult {
    let root = find_root()?;
    match &args.command {
        Command::Submit {
            task,
            run,
            principal,
            project,
            session,
            idempotency_key,
        } => submit_at_scoped(
            &root,
            task,
            run.as_deref(),
            principal.as_deref(),
            project.as_deref(),
            session.as_deref(),
            idempotency_key.as_deref(),
        ),
        Command::Start { run, principal } => {
            change_at(&root, run, principal.as_deref(), Change::Start)
        }
        Command::Cancel { run, principal } => {
            change_at(&root, run, principal.as_deref(), Change::Cancel)
        }
        Command::Exec {
            run,
            principal,
            outcome,
            reason,
        } => run_exec::exec_at(&root, run, principal.as_deref(), *outcome, reason),
        Command::Settle {
            run,
            principal,
            reason,
        } => run_exec::settle_deferred_at(&root, run, principal.as_deref(), reason),
        Command::Reconcile {
            run,
            principal,
            project,
            attempt,
            idempotency_key,
        } => run_exec::reconcile_at(
            &root,
            run,
            principal.as_deref(),
            project.as_deref(),
            *attempt,
            idempotency_key.as_deref(),
        ),
        Command::List { json } => run_exec::list_at(&root, *json),
        Command::Show { run, json } => run_exec::show_at(&root, run, *json),
    }
}

/// Queues a run owned by the caller.
///
/// # Errors
///
/// Returns an error for an invalid id, a denied submit, an existing run id, or a log failure.
pub fn submit_at(
    root: &Path,
    task: &str,
    run_id: Option<&str>,
    principal: Option<&str>,
) -> CliResult {
    submit_at_scoped(root, task, run_id, principal, None, None, None)
}

/// Queues a run with explicit lifecycle identity, while retaining the legacy entry point.
pub fn submit_at_scoped(
    root: &Path,
    task: &str,
    run_id: Option<&str>,
    principal: Option<&str>,
    project_id: Option<&str>,
    session_id: Option<&str>,
    idempotency_key: Option<&str>,
) -> CliResult {
    pa::validate_id("task", task)?;
    if let Some(id) = run_id {
        pa::validate_id("run", id)?;
    }
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    pa::authorize(root, &store, &caller, &Action::Submit)?.map_err(pa::denied)?;
    let log = open_log(root)?;
    let run_id = run_id.map_or_else(generated_run_id, str::to_owned);
    let project_id = project_id.map_or_else(|| default_project_id(root), str::to_owned);
    let session_id = session_id.map_or_else(generated_session_id, str::to_owned);
    let idempotency_key = idempotency_key.map_or_else(|| format!("run:{run_id}"), str::to_owned);
    pa::validate_id("project", &project_id)?;
    pa::validate_id("session", &session_id)?;
    pa::validate_id("idempotency_key", &idempotency_key)?;
    let mut run = submit_scoped(
        &log,
        &project_id,
        task,
        &run_id,
        &session_id,
        &idempotency_key,
        DEFAULT_MAX_ATTEMPTS,
        &caller,
    )?;
    stamp(&log, &mut run)?;
    println!("{} owner={}", status_line(&run), run.owner);
    Ok(())
}

/// Starts or cancels a run. The owner of the run is checked against the caller's authorization.
///
/// # Errors
///
/// Returns an error for an unknown run, a denied action, an invalid transition, or a log failure.
pub fn change_at(root: &Path, run_id: &str, principal: Option<&str>, change: Change) -> CliResult {
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    let log = open_log(root)?;
    let mut run = find_run(&log, run_id)?;
    let owner = PrincipalId::new(&run.owner);
    let action = match change {
        Change::Start => Action::Start { run_owner: owner },
        Change::Cancel => Action::Cancel { run_owner: owner },
    };
    pa::authorize(root, &store, &caller, &action)?.map_err(pa::denied)?;
    let event = match change {
        Change::Start => Event::Start,
        Change::Cancel => Event::Cancel,
    };
    run.apply_logged(&log, &event)?;
    stamp(&log, &mut run)?;
    println!("{} owner={}", status_line(&run), run.owner);
    Ok(())
}

/// Records the current time as a timestamp event on the run. Changes no state.
///
/// # Errors
///
/// Returns the clock error, or the log error when the record cannot be written.
pub(crate) fn stamp(log: &RunLog, run: &mut Run) -> Result<(), Box<dyn Error>> {
    let unix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    run.apply_logged(log, &Event::At { unix })?;
    Ok(())
}

/// Opens `<root>/.plaesy/runs.log` and migrates it (spec section 12.3).
pub(super) fn open_log(root: &Path) -> Result<RunLog, Box<dyn Error>> {
    std::fs::create_dir_all(root.join(".plaesy"))?;
    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    open_run_log(&log)?;
    Ok(log)
}

/// Finds a run by id and replays it. Replay does not apply the controller restart rule.
pub(super) fn find_run(log: &RunLog, run_id: &str) -> Result<Run, Box<dyn Error>> {
    let (task, _) = list_runs(log)?
        .into_iter()
        .find(|(_, run)| run == run_id)
        .ok_or_else(|| format!("no run named {run_id}"))?;
    Ok(replay(log, &task, run_id, DEFAULT_MAX_ATTEMPTS)?)
}

fn generated_run_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    format!("run-{millis}")
}

fn generated_session_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    format!("cli-session-{millis}")
}

fn default_project_id(root: &Path) -> String {
    root.file_name().map_or_else(
        || "project".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

#[path = "run_exec.rs"]
mod run_exec;
use run_exec::FakeOutcome;

#[cfg(test)]
#[path = "run_test.rs"]
mod run_test;
