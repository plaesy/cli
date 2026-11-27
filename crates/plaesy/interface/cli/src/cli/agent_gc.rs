//! `plaesy agent gc`: removes finished agent messages and tasks older than the retention window.
//!
//! The purge runs only when this command runs. It never runs on a timer or inside `agent serve`,
//! so it is always an explicit operation. The rules are documented on `MessageStore::purge_completed`.
//! The default window is `RETENTION` (30 days), the default decision in
//! `docs/platform/agent-protocol-design.md`.

use std::path::PathBuf;
use std::time::Duration;

use plaesy_adapter_relay::relay::{MessageStore, PurgeReport, PENDING_OBSERVATION, RETENTION};

use super::CliResult;

#[derive(Debug, clap::Args)]
pub struct GcArgs {
    /// Repository whose relay database is purged.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    /// Remove finished tasks and messages older than this many days. Default: 30.
    #[arg(long, value_parser = clap::value_parser!(u64).range(1..))]
    pub older_than_days: Option<u64>,
    /// Count what would be removed, and delete nothing.
    #[arg(long)]
    pub dry_run: bool,
}

pub fn run(args: &GcArgs) -> CliResult {
    let db = args.path.join(".plaesy").join("relay.sqlite");
    if !db.exists() {
        println!(
            "agent gc: no relay database at {}; nothing to purge",
            db.display()
        );
        return Ok(());
    }
    let report = purge(args)?;
    let verb = if args.dry_run {
        "would remove"
    } else {
        "removed"
    };
    println!(
        "agent gc: {verb} {} messages and {} tasks",
        report.messages, report.tasks
    );
    println!(
        "agent gc: kept {} unfinished tasks and {} finished tasks with unreadable timestamps",
        report.unfinished_tasks, report.unreadable_tasks
    );
    if args.dry_run {
        // Observation only: reads message rows and changes no message or task. Opening an older
        // database can still run the existing schema migration (see `MessageStore::open`).
        let store = MessageStore::open(&db)?;
        let old = store.old_pending_messages(PENDING_OBSERVATION)?;
        println!(
            "agent gc: observation, no message or task changed: {old} unfinished messages older than 30 days (kept, not failed)"
        );
    }
    Ok(())
}

/// Runs the purge and returns its counts. The database must already exist.
fn purge(args: &GcArgs) -> Result<PurgeReport, Box<dyn std::error::Error>> {
    let db = args.path.join(".plaesy").join("relay.sqlite");
    let older_than = args.older_than_days.map_or(RETENTION, |days| {
        Duration::from_secs(days.saturating_mul(86_400))
    });
    let mut store = MessageStore::open(&db)?;
    Ok(store.purge_completed(older_than, args.dry_run)?)
}

#[cfg(test)]
#[path = "agent_gc_test.rs"]
mod agent_gc_test;
