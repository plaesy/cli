//! `plaesy worktree`: isolated workspace sessions for parallel coding.
//!
//! Each session is a git worktree on its own branch. A session's changes reach the main
//! checkout only through `integrate`, which refuses to overwrite files that changed since the
//! session started. The rules are in `plaesy-domain-workflow::workspace`; the git and file work
//! is in `plaesy-adapter-worktree`.

use super::{common::find_root, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_adapter_worktree as wt;
use plaesy_domain_workflow::workspace::check_change_budget;
use std::path::Path;

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a session: a new branch and worktree at the current commit.
    Create {
        /// Session id: a-z, 0-9 and '-', up to 40 characters.
        id: String,
    },
    /// List sessions. An active session whose folder is gone is shown as `missing`.
    List,
    /// List the files a session changed compared with its starting commit.
    Changes {
        id: String,
        /// Fail when the session changed more paths than this.
        #[arg(long)]
        max_paths: Option<usize>,
    },
    /// Apply a session's changes to the main checkout. Conflicting files are not overwritten.
    Integrate { id: String },
    /// Remove a session's worktree and branch. Refused for unintegrated or dirty sessions
    /// unless `--force` is given.
    Remove {
        id: String,
        /// Discard unintegrated or uncommitted work in the session.
        #[arg(long)]
        force: bool,
    },
    /// Clear git's record of worktrees deleted by hand, and report the sessions left behind.
    Prune,
}

/// Runs the worktree command in the project found from the working directory.
///
/// # Errors
///
/// Returns the command's error: an invalid id, an unknown or unsafe session, a conflict budget
/// breach, or a failed git command.
pub fn run(args: &Args) -> CliResult {
    let root = find_root()?;
    match &args.command {
        Command::Create { id } => create_at(&root, id),
        Command::List => list_at(&root),
        Command::Changes { id, max_paths } => changes_at(&root, id, *max_paths),
        Command::Integrate { id } => integrate_at(&root, id),
        Command::Remove { id, force } => remove_at(&root, id, *force),
        Command::Prune => prune_at(&root),
    }
}

fn create_at(root: &Path, id: &str) -> CliResult {
    let record = wt::create(root, id)?;
    println!(
        "created {} branch={} base={} path={}",
        record.id,
        record.branch,
        short(&record.base),
        wt::worktree_path(root, id).display()
    );
    Ok(())
}

fn list_at(root: &Path) -> CliResult {
    let sessions = wt::list(root)?;
    if sessions.is_empty() {
        println!("No worktree sessions.");
    }
    for status in sessions {
        let state = if status.missing {
            "missing".to_owned()
        } else {
            status.record.state.clone()
        };
        println!(
            "{} {} branch={} base={}",
            status.record.id,
            state,
            status.record.branch,
            short(&status.record.base)
        );
    }
    Ok(())
}

fn changes_at(root: &Path, id: &str, max_paths: Option<usize>) -> CliResult {
    let changes = wt::changes(root, id)?;
    for change in &changes {
        let action = if change.session_blob.is_some() {
            "write"
        } else {
            "delete"
        };
        println!("{action} {}", change.path);
    }
    if let Some(max) = max_paths {
        if let Err((changed, budget)) = check_change_budget(changes.len(), max) {
            return Err(format!(
                "session {id} changed {changed} paths, over the budget of {budget}"
            )
            .into());
        }
    }
    Ok(())
}

fn integrate_at(root: &Path, id: &str) -> CliResult {
    let report = wt::integrate(root, id)?;
    for path in &report.applied {
        println!("applied {path}");
    }
    for path in &report.unchanged {
        println!("unchanged {path}");
    }
    for path in &report.conflicts {
        println!("conflict {path}");
    }
    if report.conflicts.is_empty() {
        println!("integrated {id}");
        return Ok(());
    }
    println!(
        "session {id} stays active. Session versions of conflicting files are in {}. \
         Resolve them in the main checkout, then run integrate again.",
        report.recovery_dir.display()
    );
    Err(format!("{} file(s) conflict", report.conflicts.len()).into())
}

fn remove_at(root: &Path, id: &str, force: bool) -> CliResult {
    wt::remove(root, id, force)?;
    println!("removed {id}");
    Ok(())
}

fn prune_at(root: &Path) -> CliResult {
    let missing = wt::prune(root)?;
    if missing.is_empty() {
        println!("Nothing to prune.");
    }
    for id in missing {
        println!("missing {id}: recreate it or remove it with --force");
    }
    Ok(())
}

fn short(commit: &str) -> &str {
    commit.get(..10).unwrap_or(commit)
}
