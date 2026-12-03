//! Scheduled agent prompts under `.plaesy/automations/`.
//!
//! An automation is a prompt with an agent, a role, and one schedule: a five-field cron
//! expression or an interval such as `30m`. There is no daemon. `plaesy automation run-due`
//! evaluates every enabled automation, and an OS timer or the user may call it again.
//!
//! Each due automation records its run before anything else happens, so a second `run-due`
//! started meanwhile sees it as not due. An OS file lock serializes whole `run-due` passes, and
//! the OS releases it when a pass ends, including when the process is killed.
//! Schedules are evaluated in UTC; the schedule engine has no IANA time zone support.
//!
//! This slice only queues runs. Starting the agent for a queued run belongs to the harness
//! slice and is not done here.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration as StdDuration, SystemTime};

use chrono::{DateTime, Utc};
use clap::Subcommand;
use serde::{Deserialize, Serialize};

use super::CliResult;
use crate::memory::schedule::cron::{cron_is_due, CronSpec};
use crate::memory::schedule::{is_due, parse_every};

/// Longest prompt, in UTF-8 bytes.
pub const PROMPT_MAX_BYTES: usize = 4096;
/// Longest automation name, in characters.
const NAME_MAX_CHARS: usize = 64;
/// A skipped pass whose lock has been held longer than this gets steps to find and stop the
/// running process. Shorter holds are normal and only need waiting.
const STUCK_AFTER: StdDuration = StdDuration::from_secs(5 * 60);
const LOCK_FILE: &str = ".run-due.lock";
const RUNS_SUFFIX: &str = ".runs.jsonl";

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub command: Action,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Create an automation. Give exactly one of --cron or --every.
    Create {
        /// Unique name: letters, digits, `-` and `_`
        name: String,
        /// Prompt sent to the agent (at most 4096 bytes)
        #[arg(long)]
        prompt: String,
        /// Agent that runs the prompt
        #[arg(long)]
        agent: String,
        /// Role the agent acts as
        #[arg(long)]
        role: String,
        /// Five-field cron expression, evaluated in UTC
        #[arg(long, conflicts_with = "every")]
        cron: Option<String>,
        /// Interval such as 30m, 6h or 1d
        #[arg(long)]
        every: Option<String>,
        /// Project root containing `.plaesy/`
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Change an automation's prompt, agent, role, or schedule. Its run history is kept.
    Edit {
        /// Automation to change
        name: String,
        /// New prompt (at most 4096 bytes)
        #[arg(long)]
        prompt: Option<String>,
        /// New agent that runs the prompt
        #[arg(long)]
        agent: Option<String>,
        /// New role the agent acts as
        #[arg(long)]
        role: Option<String>,
        /// New five-field cron expression, evaluated in UTC; replaces the current schedule
        #[arg(long, conflicts_with = "every")]
        cron: Option<String>,
        /// New interval such as 30m, 6h or 1d; replaces the current schedule
        #[arg(long)]
        every: Option<String>,
        /// Project root containing `.plaesy/`
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// List automations with their schedule and state
    Ls {
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Stop an automation from being queued until resumed
    Pause {
        name: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Allow a paused automation to be queued again
    Resume {
        name: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Delete an automation and its run history
    Rm {
        name: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Show the queued runs of one automation
    Runs {
        name: String,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Queue every enabled automation that is due now
    RunDue {
        /// Show which automations would be queued, without queueing them or writing anything
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
}

/// The stored definition, one JSON file per automation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Automation {
    pub name: String,
    pub prompt: String,
    pub agent: String,
    pub role: String,
    /// Set when the schedule is a cron expression.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cron: Option<String>,
    /// Set when the schedule is an interval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<String>,
    pub enabled: bool,
    pub created_at: DateTime<Utc>,
    /// Time of the most recent queued run. `None` means it never ran.
    #[serde(default)]
    pub last_run: Option<DateTime<Utc>>,
}

/// One queued run, appended to the automation's run history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub at: DateTime<Utc>,
    pub agent: String,
    pub role: String,
    pub status: String,
}

/// `<project>/.plaesy/automations`.
pub fn store_dir(project: &Path) -> PathBuf {
    project.join(".plaesy").join("automations")
}

/// Check an automation name. It becomes a file name, so path characters are refused.
///
/// # Errors
///
/// - a message when the name is empty, too long, or has characters outside the allowed set
pub fn validate_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name.chars().count() > NAME_MAX_CHARS {
        return Err(format!(
            "automation name must be 1 to {NAME_MAX_CHARS} characters"
        ));
    }
    if !name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(format!(
            "automation name '{name}' may use only letters, digits, '-' and '_'"
        ));
    }
    Ok(())
}

/// Check a prompt: not blank, and at most [`PROMPT_MAX_BYTES`] bytes.
///
/// # Errors
///
/// - a message when the prompt is blank or longer than the limit
pub fn validate_prompt(prompt: &str) -> Result<(), String> {
    if prompt.trim().is_empty() {
        return Err("automation prompt must not be empty".into());
    }
    if prompt.len() > PROMPT_MAX_BYTES {
        return Err(format!(
            "automation prompt is {} bytes; the limit is {PROMPT_MAX_BYTES}",
            prompt.len()
        ));
    }
    Ok(())
}

/// Check that exactly one schedule is given and that it parses.
///
/// # Errors
///
/// - a message when both or neither of `cron` and `every` are set, or when the value is invalid
pub fn validate_schedule(cron: Option<&str>, every: Option<&str>) -> Result<(), String> {
    match (cron, every) {
        (Some(_), Some(_)) | (None, None) => {
            Err("give exactly one schedule: --cron or --every".into())
        }
        (Some(expr), None) => CronSpec::parse(expr).map(|_| ()).map_err(|e| e.to_string()),
        (None, Some(interval)) => parse_every(interval).map(|_| ()).map_err(|e| e.to_string()),
    }
}

fn file_for(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.json"))
}

fn runs_for(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{RUNS_SUFFIX}"))
}

fn io_err(path: &Path, e: io::Error) -> String {
    format!("{}: {e}", path.display())
}

fn save(dir: &Path, automation: &Automation) -> Result<(), String> {
    let path = file_for(dir, &automation.name);
    let text = serde_json::to_string_pretty(automation).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| io_err(&path, e))
}

/// Load one automation by name.
///
/// # Errors
///
/// - a message when the name is invalid, the automation does not exist, or its file is unreadable
pub fn load(dir: &Path, name: &str) -> Result<Automation, String> {
    validate_name(name)?;
    let path = file_for(dir, name);
    let text = fs::read_to_string(&path).map_err(|e| io_err(&path, e))?;
    serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
}

/// The fields a new automation is created from.
#[derive(Clone, Copy, Debug)]
pub struct NewAutomation<'a> {
    pub name: &'a str,
    pub prompt: &'a str,
    pub agent: &'a str,
    pub role: &'a str,
    pub cron: Option<&'a str>,
    pub every: Option<&'a str>,
}

/// Create a new automation. It is enabled and has never run.
///
/// # Errors
///
/// - a message for an invalid name, prompt, or schedule, or when the name is already taken
pub fn create(dir: &Path, spec: NewAutomation, now: DateTime<Utc>) -> Result<Automation, String> {
    let NewAutomation {
        name,
        prompt,
        agent,
        role,
        cron,
        every,
    } = spec;
    validate_name(name)?;
    validate_prompt(prompt)?;
    validate_schedule(cron, every)?;
    if agent.trim().is_empty() || role.trim().is_empty() {
        return Err("agent and role must not be empty".into());
    }
    fs::create_dir_all(dir).map_err(|e| io_err(dir, e))?;
    if file_for(dir, name).exists() {
        return Err(format!("automation '{name}' already exists"));
    }
    let automation = Automation {
        name: name.to_owned(),
        prompt: prompt.to_owned(),
        agent: agent.to_owned(),
        role: role.to_owned(),
        cron: cron.map(str::to_owned),
        every: every.map(str::to_owned),
        enabled: true,
        created_at: now,
        last_run: None,
    };
    save(dir, &automation)?;
    Ok(automation)
}

/// Every automation in the store, sorted by name. A missing store is an empty list.
///
/// # Errors
///
/// - a message when a definition file cannot be read or parsed
pub fn list(dir: &Path) -> Result<Vec<Automation>, String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_err(dir, e)),
    };
    let mut out = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| io_err(dir, e))?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let stem = match path.file_stem().and_then(|s| s.to_str()) {
            Some(stem) => stem.to_owned(),
            None => continue,
        };
        out.push(load(dir, &stem)?);
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Fields an edit changes. `None` keeps the current value.
#[derive(Clone, Copy, Debug, Default)]
pub struct AutomationEdit<'a> {
    pub prompt: Option<&'a str>,
    pub agent: Option<&'a str>,
    pub role: Option<&'a str>,
    pub cron: Option<&'a str>,
    pub every: Option<&'a str>,
}

/// Change an automation's definition. `created_at`, `enabled`, `last_run`, and the run history
/// are kept. A new schedule is checked as `create` checks it, and replaces the old schedule.
///
/// # Errors
///
/// - a message when no field is given, a new value is invalid, or the definition cannot be loaded or saved
pub fn edit(dir: &Path, name: &str, change: AutomationEdit) -> Result<Automation, String> {
    let AutomationEdit {
        prompt,
        agent,
        role,
        cron,
        every,
    } = change;
    if prompt.is_none() && agent.is_none() && role.is_none() && cron.is_none() && every.is_none() {
        return Err(
            "give at least one field to change: --prompt, --agent, --role, --cron or --every"
                .into(),
        );
    }
    let mut next = load(dir, name)?;
    if let Some(prompt) = prompt {
        validate_prompt(prompt)?;
        next.prompt = prompt.to_owned();
    }
    if let Some(agent) = agent {
        if agent.trim().is_empty() {
            return Err("agent must not be empty".into());
        }
        next.agent = agent.to_owned();
    }
    if let Some(role) = role {
        if role.trim().is_empty() {
            return Err("role must not be empty".into());
        }
        next.role = role.to_owned();
    }
    if cron.is_some() || every.is_some() {
        validate_schedule(cron, every)?;
        next.cron = cron.map(str::to_owned);
        next.every = every.map(str::to_owned);
    }
    save(dir, &next)?;
    Ok(next)
}

/// Pause or resume an automation.
///
/// # Errors
///
/// - a message when the automation cannot be loaded or saved
pub fn set_enabled(dir: &Path, name: &str, enabled: bool) -> Result<Automation, String> {
    let mut automation = load(dir, name)?;
    automation.enabled = enabled;
    save(dir, &automation)?;
    Ok(automation)
}

/// Delete an automation together with its run history.
///
/// # Errors
///
/// - a message when the definition does not exist or a file cannot be removed
pub fn remove(dir: &Path, name: &str) -> Result<(), String> {
    load(dir, name)?;
    let path = file_for(dir, name);
    fs::remove_file(&path).map_err(|e| io_err(&path, e))?;
    let runs = runs_for(dir, name);
    match fs::remove_file(&runs) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_err(&runs, e)),
    }
}

/// Run history of one automation, oldest first.
///
/// # Errors
///
/// - a message when the automation does not exist or its history cannot be parsed
pub fn history(dir: &Path, name: &str) -> Result<Vec<Run>, String> {
    load(dir, name)?;
    let path = runs_for(dir, name);
    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(io_err(&path, e)),
    };
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).map_err(|e| format!("{}: {e}", path.display())))
        .collect()
}

fn is_job_due(automation: &Automation, now: DateTime<Utc>) -> Result<bool, String> {
    if let Some(expr) = &automation.cron {
        let spec = CronSpec::parse(expr).map_err(|e| e.to_string())?;
        return Ok(cron_is_due(&spec, automation.last_run, now));
    }
    if let Some(interval) = &automation.every {
        let every = parse_every(interval).map_err(|e| e.to_string())?;
        return Ok(is_due(automation.last_run, every, now));
    }
    Ok(false)
}

/// An automation name with the reason it could not be queued.
pub type Failure = (String, String);

/// What one `run-due` pass that held the lock did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassReport {
    /// Runs queued in this pass, in name order.
    pub queued: Vec<(String, Run)>,
    /// Automations that were due or unreadable but not queued.
    /// A failure does not stop the pass; the others are still queued.
    pub failed: Vec<Failure>,
}

/// Load every definition for a pass. A file that cannot be read or parsed is reported
/// by its file stem and does not stop the other automations from loading.
fn load_each(dir: &Path) -> Result<(Vec<Automation>, Vec<Failure>), String> {
    let entries = fs::read_dir(dir).map_err(|e| io_err(dir, e))?;
    let mut loaded = Vec::new();
    let mut broken = Vec::new();
    for entry in entries {
        let path = entry.map_err(|e| io_err(dir, e))?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        match load(dir, stem) {
            Ok(automation) => loaded.push(automation),
            Err(error) => broken.push((stem.to_owned(), error)),
        }
    }
    loaded.sort_by(|a, b| a.name.cmp(&b.name));
    broken.sort_by(|a, b| a.0.cmp(&b.0));
    Ok((loaded, broken))
}

/// Queue one automation if it is enabled and due. `Ok(None)` means it was not due.
fn queue_if_due(
    dir: &Path,
    mut automation: Automation,
    now: DateTime<Utc>,
) -> Result<Option<(String, Run)>, Failure> {
    let name = automation.name.clone();
    if !automation.enabled {
        return Ok(None);
    }
    let due = is_job_due(&automation, now).map_err(|e| (name.clone(), e))?;
    if !due {
        return Ok(None);
    }
    // Claim before anything else, so a later pass does not queue the same run again.
    let previous_last_run = automation.last_run;
    automation.last_run = Some(now);
    save(dir, &automation).map_err(|e| (name.clone(), e))?;
    let run = Run {
        at: now,
        agent: automation.agent.clone(),
        role: automation.role.clone(),
        status: "queued".into(),
    };
    if let Err(error) = append_run(dir, &name, &run) {
        automation.last_run = previous_last_run;
        if let Err(rollback_error) = save(dir, &automation) {
            return Err((
                name,
                format!(
                    "{error}; additionally failed to restore automation schedule: {rollback_error}"
                ),
            ));
        }
        return Err((name, error));
    }
    Ok(Some((name, run)))
}

/// A `run-due` lock held by a pass that is still running.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockHeld {
    /// The lock file. It is not deleted; the lock is the OS lock held by the running pass.
    pub path: PathBuf,
    /// Time since the running pass wrote its start time. `None` when the file time cannot be read.
    pub age: Option<StdDuration>,
}

/// Result of one `run-due` pass.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pass {
    /// The pass held the lock and ran; the report lists what it queued and failed.
    Ran(PassReport),
    /// Another pass holds the lock, so nothing was queued.
    Busy(LockHeld),
}

/// Time from the lock file's last write to now. `None` when the file time cannot be read.
fn lock_age(path: &Path) -> Option<StdDuration> {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
}

/// The lock for one `run-due` pass: an exclusive OS file lock on the lock file.
///
/// The OS releases the lock when the process ends, even if it was killed, so a stopped pass
/// never blocks the next one. The lock file is not deleted: deleting it while another pass is
/// about to lock it would let two passes each lock a different file.
struct PassLock {
    _file: fs::File,
}

impl PassLock {
    /// `Ok(Err(held))` when a live pass holds the lock.
    ///
    /// # Errors
    ///
    /// - a message when the lock file cannot be opened or written
    fn acquire(dir: &Path) -> Result<Result<Self, LockHeld>, String> {
        use std::io::Write;
        let path = dir.join(LOCK_FILE);
        let mut file = fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| io_err(&path, e))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(fs::TryLockError::WouldBlock) => {
                return Ok(Err(LockHeld {
                    path: path.clone(),
                    age: lock_age(&path),
                }));
            }
            Err(fs::TryLockError::Error(e)) => return Err(io_err(&path, e)),
        }
        // Writing the start time sets the file time that `lock_age` reports to other passes.
        file.set_len(0).map_err(|e| io_err(&path, e))?;
        writeln!(
            file,
            "pid {} started {}",
            std::process::id(),
            Utc::now().to_rfc3339()
        )
        .map_err(|e| io_err(&path, e))?;
        Ok(Ok(Self { _file: file }))
    }
}

/// Queue every enabled automation that is due at `now`, in name order.
///
/// Returns `Ok(None)` when another pass is running, so nothing is queued twice. A broken
/// automation is reported in [`PassReport::failed`] and the pass goes on with the others.
///
/// # Errors
///
/// - a message when the store directory cannot be read or the lock file cannot be created
pub fn run_due(dir: &Path, now: DateTime<Utc>) -> Result<Pass, String> {
    if !dir.is_dir() {
        return Ok(Pass::Ran(PassReport::default()));
    }
    let _lock = match PassLock::acquire(dir)? {
        Ok(lock) => lock,
        Err(held) => return Ok(Pass::Busy(held)),
    };
    let (automations, broken) = load_each(dir)?;
    let mut report = PassReport {
        queued: Vec::new(),
        failed: broken,
    };
    for automation in automations {
        match queue_if_due(dir, automation, now) {
            Ok(Some(entry)) => report.queued.push(entry),
            Ok(None) => {}
            Err(failure) => report.failed.push(failure),
        }
    }
    Ok(Pass::Ran(report))
}

/// What a `run-due --dry-run` pass would queue. Nothing is written for it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DuePreview {
    /// Names of the enabled automations that are due, in name order.
    pub due: Vec<String>,
    /// Automations that could not be read or whose schedule cannot be evaluated.
    pub failed: Vec<Failure>,
}

/// Preview which automations a pass at `now` would queue. It writes nothing, takes no lock,
/// and does not create the store directory.
///
/// # Errors
///
/// - a message when the store directory exists but cannot be read
pub fn preview_due(dir: &Path, now: DateTime<Utc>) -> Result<DuePreview, String> {
    if !dir.is_dir() {
        return Ok(DuePreview::default());
    }
    let (automations, broken) = load_each(dir)?;
    let mut preview = DuePreview {
        due: Vec::new(),
        failed: broken,
    };
    for automation in automations {
        if !automation.enabled {
            continue;
        }
        match is_job_due(&automation, now) {
            Ok(true) => preview.due.push(automation.name),
            Ok(false) => {}
            Err(error) => preview.failed.push((automation.name, error)),
        }
    }
    Ok(preview)
}

fn append_run(dir: &Path, name: &str, run: &Run) -> Result<(), String> {
    use std::io::Write;
    let path = runs_for(dir, name);
    let line = serde_json::to_string(run).map_err(|e| e.to_string())?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| io_err(&path, e))?;
    writeln!(file, "{line}").map_err(|e| io_err(&path, e))
}

/// The message for a `run-due` pass that found a live pass holding the lock. It names the lock
/// file, how long that pass has held it, and what to do.
pub fn skipped_message(held: &LockHeld) -> String {
    let held_for = match held.age {
        Some(age) => format!("held for {}", format_age(age)),
        None => "age unknown".to_owned(),
    };
    let mut message = format!(
        "run-due skipped: lock {} is {held_for} by another pass that is still running. Wait for it to finish, then run again.",
        held.path.display()
    );
    if held.age.is_none_or(|age| age > STUCK_AFTER) {
        message.push_str(
            " If it has been held for more than five minutes, find the process whose command line contains `automation run-due` (PowerShell: `Get-CimInstance Win32_Process | Where-Object CommandLine -like '*automation run-due*'`; Unix: `pgrep -af 'automation run-due'`) and stop it. The lock is released when that process exits.",
        );
    }
    message
}

/// A short age such as `42s`, `2m 5s`, or `25h 0m`.
fn format_age(age: StdDuration) -> String {
    let secs = age.as_secs();
    if secs < 60 {
        format!("{secs}s")
    } else if secs < 3600 {
        format!("{}m {}s", secs / 60, secs % 60)
    } else {
        format!("{}h {}m", secs / 3600, (secs % 3600) / 60)
    }
}

/// The error a pass returns after listing the automations it could not queue.
fn failures_error(failed: &[Failure]) -> String {
    let lines: Vec<String> = failed
        .iter()
        .map(|(name, error)| format!("automation '{name}' not queued: {error}"))
        .collect();
    format!(
        "{} automation(s) failed; the others were still processed:\n{}",
        lines.len(),
        lines.join("\n")
    )
}

fn schedule_text(automation: &Automation) -> String {
    match (&automation.cron, &automation.every) {
        (Some(expr), _) => format!("cron {expr} (UTC)"),
        (None, Some(interval)) => format!("every {interval}"),
        (None, None) => "no schedule".into(),
    }
}

pub fn run(args: &Args) -> CliResult {
    match &args.command {
        Action::Create {
            name,
            prompt,
            agent,
            role,
            cron,
            every,
            path,
        } => {
            let dir = store_dir(path);
            let spec = NewAutomation {
                name,
                prompt,
                agent,
                role,
                cron: cron.as_deref(),
                every: every.as_deref(),
            };
            let created = create(&dir, spec, Utc::now())?;
            println!("created {} ({})", created.name, schedule_text(&created));
        }
        Action::Ls { path } => {
            for a in list(&store_dir(path))? {
                let state = if a.enabled { "enabled" } else { "paused" };
                println!("{}\t{}\t{}\t{}", a.name, state, schedule_text(&a), a.agent);
            }
        }
        Action::Edit {
            name,
            prompt,
            agent,
            role,
            cron,
            every,
            path,
        } => {
            let change = AutomationEdit {
                prompt: prompt.as_deref(),
                agent: agent.as_deref(),
                role: role.as_deref(),
                cron: cron.as_deref(),
                every: every.as_deref(),
            };
            let updated = edit(&store_dir(path), name, change)?;
            println!("updated {} ({})", updated.name, schedule_text(&updated));
        }
        Action::Pause { name, path } => {
            set_enabled(&store_dir(path), name, false)?;
            println!("paused {name}");
        }
        Action::Resume { name, path } => {
            set_enabled(&store_dir(path), name, true)?;
            println!("resumed {name}");
        }
        Action::Rm { name, path } => {
            remove(&store_dir(path), name)?;
            println!("removed {name}");
        }
        Action::Runs { name, path } => {
            for r in history(&store_dir(path), name)? {
                println!(
                    "{}\t{}\t{}\t{}",
                    r.at.to_rfc3339(),
                    r.status,
                    r.agent,
                    r.role
                );
            }
        }
        Action::RunDue {
            path,
            dry_run: true,
        } => {
            let preview = preview_due(&store_dir(path), Utc::now())?;
            if preview.due.is_empty() && preview.failed.is_empty() {
                println!("no automation is due");
            }
            for name in &preview.due {
                println!("would queue {name} (dry run, nothing queued)");
            }
            if !preview.failed.is_empty() {
                return Err(failures_error(&preview.failed).into());
            }
        }
        Action::RunDue {
            path,
            dry_run: false,
        } => match run_due(&store_dir(path), Utc::now())? {
            Pass::Busy(held) => println!("{}", skipped_message(&held)),
            Pass::Ran(report) => {
                if report.queued.is_empty() && report.failed.is_empty() {
                    println!("no automation is due");
                }
                for (name, run) in &report.queued {
                    println!("queued {} at {}", name, run.at.to_rfc3339());
                }
                if !report.failed.is_empty() {
                    return Err(failures_error(&report.failed).into());
                }
            }
        },
    }
    Ok(())
}

#[cfg(test)]
#[path = "automation_test.rs"]
mod automation_test;
