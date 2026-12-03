//! `plaesy governance`: assignment, admission, handoff, and review records for tasks.
//!
//! Records are kept in `<root>/.plaesy/governance.log`, one JSON payload per record, with the
//! run log's checksums. The rules are in `plaesy-domain-workflow::governance`. Admission also
//! creates the run in `<root>/.plaesy/runs.log`, through the same `submit` rule as `plaesy run`.
//!
//! Authorization in this version: `assign`, `review`, and `handoff` need the caller to be a
//! registered principal of this project; `assign` and `review` also need the owner or operator
//! role. `admit` uses the `submit` check. The caller is self-declared (`--principal` or
//! `PLAESY_PRINCIPAL`), as for `plaesy run`.

use super::{common::find_root, project_authz as pa, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_adapter_runstore::RunLog;
use plaesy_domain_identity::authz::Action;
use plaesy_domain_identity::identity::{IdentityStore, PrincipalId, ProjectId, Role};
use plaesy_domain_workflow::governance::{
    decode, encode, plan_admission, plan_handoff, resolve_assignee, validate_key, validate_review,
    Admit, AssignOutcome, GovernanceError, HandoffOutcome, Record, ReviewShape,
};
use plaesy_domain_workflow::runstore::RunSink;
use plaesy_domain_workflow::task_run::migrate::open_run_log;
use plaesy_domain_workflow::task_run::{submit, TransitionError};
use std::error::Error;
use std::path::Path;

/// Attempts per admitted run. Same default as `plaesy run`.
const DEFAULT_MAX_ATTEMPTS: u32 = 3;

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Assign a task to a registered principal. An unknown assignee is blocked and recorded.
    Assign {
        #[arg(long)]
        task: String,
        #[arg(long)]
        assignee: String,
        /// Caller principal. Defaults to `PLAESY_PRINCIPAL`.
        #[arg(long)]
        principal: Option<String>,
    },
    /// Admit a run of a task under an idempotency key. A repeated key returns the same run.
    Admit {
        #[arg(long)]
        task: String,
        /// Idempotency key: A-Z a-z 0-9 . _ -, up to 80 characters.
        #[arg(long)]
        key: String,
        #[arg(long)]
        principal: Option<String>,
    },
    /// Record a structured handoff of a run to another principal. A repeated key records nothing.
    Handoff {
        #[arg(long)]
        task: String,
        #[arg(long)]
        run: String,
        /// Receiving principal. Must be registered in this project.
        #[arg(long)]
        to: String,
        #[arg(long)]
        key: String,
        #[arg(long)]
        summary: String,
        /// Artifact path, relative to the project. Repeatable.
        #[arg(long = "artifact")]
        artifacts: Vec<String>,
        #[arg(long)]
        principal: Option<String>,
    },
    /// Record how a task is reviewed: the same card, or a downstream review task.
    Review {
        #[arg(long)]
        task: String,
        /// `same-card` or `downstream`.
        #[arg(long)]
        shape: String,
        /// Downstream only: the review task id.
        #[arg(long = "review-task")]
        review_task: Option<String>,
        /// Downstream only: the review task's declared dependencies, comma-separated. Must
        /// include `--task`.
        #[arg(long = "review-depends-on", value_delimiter = ',')]
        review_depends_on: Vec<String>,
        #[arg(long)]
        principal: Option<String>,
    },
    /// Print the governance records, optionally for one task.
    Log {
        #[arg(long)]
        task: Option<String>,
    },
}

/// Runs the governance command in the project found from the working directory.
///
/// # Errors
///
/// Returns the command's error: an authorization denial, a blocked assignee, an invalid key or
/// record, or a log failure.
pub fn run(args: &Args) -> CliResult {
    let root = find_root()?;
    match &args.command {
        Command::Assign {
            task,
            assignee,
            principal,
        } => assign_at(&root, task, assignee, principal.as_deref()),
        Command::Admit {
            task,
            key,
            principal,
        } => admit_at(&root, task, key, principal.as_deref()),
        Command::Handoff {
            task,
            run,
            to,
            key,
            summary,
            artifacts,
            principal,
        } => handoff_at(
            &root,
            &Handoff {
                task,
                run,
                to,
                key,
                summary,
                artifacts,
            },
            principal.as_deref(),
        ),
        Command::Review {
            task,
            shape,
            review_task,
            review_depends_on,
            principal,
        } => review_at(
            &root,
            task,
            shape,
            review_task.as_deref(),
            review_depends_on,
            principal.as_deref(),
        ),
        Command::Log { task } => log_at(&root, task.as_deref()),
    }
}

/// The fields of a handoff command.
struct Handoff<'a> {
    task: &'a str,
    run: &'a str,
    to: &'a str,
    key: &'a str,
    summary: &'a str,
    artifacts: &'a [String],
}

fn open_governance(root: &Path) -> Result<RunLog, Box<dyn Error>> {
    std::fs::create_dir_all(root.join(".plaesy"))?;
    Ok(RunLog::open(root.join(".plaesy").join("governance.log")))
}

fn load_records(log: &RunLog) -> Result<Vec<Record>, Box<dyn Error>> {
    log.recover()?
        .records
        .iter()
        .map(|payload| decode(payload).map_err(|error| Box::new(error) as Box<dyn Error>))
        .collect()
}

fn append(log: &RunLog, record: &Record) -> CliResult {
    log.append(&encode(record))?;
    Ok(())
}

/// The caller must be a registered principal of this project. Returns the caller and the store.
fn registered_caller(
    root: &Path,
    principal: Option<&str>,
) -> Result<(String, IdentityStore), Box<dyn Error>> {
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    if !is_registered(&store, root, &caller) {
        return Err(format!("{caller} is not registered in this project").into());
    }
    Ok((caller, store))
}

fn is_registered(store: &IdentityStore, root: &Path, id: &str) -> bool {
    let project: ProjectId = pa::project_id(root);
    store
        .get(&PrincipalId::new(id))
        .is_some_and(|p| p.project() == &project)
}

/// The caller must hold the owner or operator role.
fn require_controller(store: &IdentityStore, root: &Path, caller: &str) -> CliResult {
    let project = pa::project_id(root);
    let role = store
        .get(&PrincipalId::new(caller))
        .filter(|p| p.project() == &project)
        .and_then(|p| p.role());
    match role {
        Some(Role::Owner | Role::Operator) => Ok(()),
        _ => Err(format!("{caller} needs the owner or operator role").into()),
    }
}

fn assign_at(root: &Path, task: &str, assignee: &str, principal: Option<&str>) -> CliResult {
    if task.trim().is_empty() {
        return Err(GovernanceError::EmptyField("task").into());
    }
    let (caller, store) = registered_caller(root, principal)?;
    require_controller(&store, root, &caller)?;
    let log = open_governance(root)?;
    let record = match resolve_assignee(is_registered(&store, root, assignee)) {
        AssignOutcome::Assigned => Record::Assign {
            task: task.to_owned(),
            assignee: assignee.to_owned(),
            by: caller.clone(),
        },
        AssignOutcome::Blocked { reason } => Record::Blocked {
            task: task.to_owned(),
            assignee: assignee.to_owned(),
            reason: reason.to_owned(),
            by: caller.clone(),
        },
    };
    append(&log, &record)?;
    match record {
        Record::Assign { .. } => {
            println!("assigned task={task} assignee={assignee}");
            Ok(())
        }
        Record::Blocked { reason, .. } => {
            Err(format!("blocked task={task} assignee={assignee} reason={reason}").into())
        }
        _ => Ok(()),
    }
}

fn admit_at(root: &Path, task: &str, key: &str, principal: Option<&str>) -> CliResult {
    validate_key(key)?;
    let caller = pa::caller(principal)?;
    let store = pa::load_store(root)?;
    pa::authorize(root, &store, &caller, &Action::Submit)?.map_err(pa::denied)?;
    let log = open_governance(root)?;
    let proposed = format!("adm-{key}");
    let existing = load_records(&log)?;
    match plan_admission(&existing, key, task, &proposed)? {
        Admit::Existing { run } => {
            println!("admitted task={task} run={run} key={key} (existing)");
            Ok(())
        }
        Admit::Created { run } => {
            let runs = open_runs(root)?;
            match submit(&runs, task, &run, DEFAULT_MAX_ATTEMPTS, &caller) {
                Ok(_) => {}
                // A crash after the run was written but before the admission was recorded.
                // The run exists, so record the admission for it and do not create another.
                Err(TransitionError::RunExists) => {}
                Err(error) => return Err(error.into()),
            }
            append(
                &log,
                &Record::Admission {
                    key: key.to_owned(),
                    task: task.to_owned(),
                    run: run.clone(),
                    by: caller,
                },
            )?;
            println!("admitted task={task} run={run} key={key}");
            Ok(())
        }
    }
}

/// Opens `<root>/.plaesy/runs.log` the way `plaesy run` does, including its migration.
fn open_runs(root: &Path) -> Result<RunLog, Box<dyn Error>> {
    std::fs::create_dir_all(root.join(".plaesy"))?;
    let log = RunLog::open(root.join(".plaesy").join("runs.log"));
    open_run_log(&log)?;
    Ok(log)
}

fn handoff_at(root: &Path, handoff: &Handoff<'_>, principal: Option<&str>) -> CliResult {
    let (caller, store) = registered_caller(root, principal)?;
    let log = open_governance(root)?;
    if !is_registered(&store, root, handoff.to) {
        append(
            &log,
            &Record::Blocked {
                task: handoff.task.to_owned(),
                assignee: handoff.to.to_owned(),
                reason: "unknown_receiver".to_owned(),
                by: caller.clone(),
            },
        )?;
        return Err(format!(
            "blocked handoff task={} to={} reason=unknown_receiver",
            handoff.task, handoff.to
        )
        .into());
    }
    let record = Record::Handoff {
        key: handoff.key.to_owned(),
        task: handoff.task.to_owned(),
        run: handoff.run.to_owned(),
        from: caller,
        to: handoff.to.to_owned(),
        summary: handoff.summary.to_owned(),
        artifacts: handoff.artifacts.to_vec(),
    };
    let existing = load_records(&log)?;
    match plan_handoff(&existing, &record)? {
        HandoffOutcome::Existing => {
            println!("handoff key={} already recorded", handoff.key);
        }
        HandoffOutcome::Recorded => {
            append(&log, &record)?;
            println!("handoff key={} recorded", handoff.key);
        }
    }
    Ok(())
}

fn review_at(
    root: &Path,
    task: &str,
    shape: &str,
    review_task: Option<&str>,
    depends_on: &[String],
    principal: Option<&str>,
) -> CliResult {
    let (caller, store) = registered_caller(root, principal)?;
    require_controller(&store, root, &caller)?;
    let shape = match (shape, review_task) {
        ("same-card", None) => ReviewShape::SameCard,
        ("downstream", Some(id)) => ReviewShape::Downstream {
            review_task: id.to_owned(),
        },
        ("same-card", Some(_)) => {
            return Err("--review-task applies only to --shape downstream".into())
        }
        ("downstream", None) => return Err("--shape downstream needs --review-task".into()),
        _ => return Err(format!("unknown shape {shape}: use same-card or downstream").into()),
    };
    validate_review(task, &shape, depends_on)?;
    let log = open_governance(root)?;
    append(
        &log,
        &Record::Review {
            task: task.to_owned(),
            shape,
        },
    )?;
    println!("review recorded task={task}");
    Ok(())
}

fn log_at(root: &Path, task: Option<&str>) -> CliResult {
    let log = open_governance(root)?;
    for record in load_records(&log)? {
        if task.is_none_or(|t| record.task() == t) {
            println!("{}", encode(&record));
        }
    }
    Ok(())
}
