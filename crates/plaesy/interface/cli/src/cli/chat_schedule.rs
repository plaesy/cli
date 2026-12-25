//! Per-user scheduling for persisted `/goal` chat sessions.
//!
//! A schedule invokes `plaesy chat --resume` through a small run-once wrapper. The wrapper owns a
//! per-schedule lock, so overlapping OS timer firings do not create concurrent model runs. The
//! resumed chat writes back to the same session file, making each firing observe the previous run.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, SystemTime};

use clap::{Args as ClapArgs, Subcommand};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use super::chat_history;
use super::CliResult;

const LOCK_MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: CommandKind,
}

#[derive(Debug, Subcommand)]
pub enum CommandKind {
    /// Install a per-user OS timer for one saved chat session.
    Install {
        /// Saved session file name under `<path>/.plaesy/chats/`.
        session: String,
        /// Interval such as `15m`, `1h`, or `1d`.
        #[arg(long, default_value = "30m")]
        every: String,
        /// Project root containing `.plaesy/chats/`.
        #[arg(long, default_value = ".")]
        path: PathBuf,
        /// Preserve the chat's ability to mutate repository state.
        #[arg(long)]
        allow_writes: bool,
        /// Require persisted approvals for mutating tools.
        #[arg(long)]
        supervised: bool,
        /// Skip overdue runs instead of running one collapsed catch-up.
        #[arg(long)]
        no_catch_up: bool,
        /// Maximum lateness in minutes before skipping a missed run.
        #[arg(long, value_parser = clap::value_parser!(u64))]
        grace_minutes: Option<u64>,
        /// Treat an overdue run as catch-up regardless of grace.
        #[arg(long, conflicts_with = "no_catch_up")]
        catch_up: bool,
    },
    /// Execute one due goal run. Used by the installed OS timer.
    #[command(hide = true)]
    RunOnce {
        /// Absolute schedule specification written by `install`.
        #[arg(long)]
        schedule: PathBuf,
    },
    /// Remove one installed goal timer and its specification.
    Uninstall {
        /// Absolute schedule specification written by `install`.
        #[arg(long)]
        schedule: PathBuf,
    },
    /// List installed goal timers for a project.
    List {
        /// Project root containing `.plaesy/goal-schedules/`.
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ScheduleExecution {
    schedule_id: String,
    scheduled_at: u64,
    status: String,
    skipped_slots: u64,
}

fn execution_history_path(schedule: &Path, id: &str) -> io::Result<PathBuf> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid schedule id",
        ));
    }
    let directory = schedule.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "schedule has no parent directory",
        )
    })?;
    Ok(directory.join(format!("{id}.executions.jsonl")))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
struct ScheduleSpec {
    id: String,
    session: String,
    root: PathBuf,
    every_seconds: u64,
    #[serde(default)]
    catch_up: Option<bool>,
    #[serde(default)]
    last_run_at: Option<u64>,
    #[serde(default)]
    grace_minutes: Option<u64>,
    allow_writes: bool,
    supervised: bool,
}

pub fn run(args: &Args) -> CliResult {
    match &args.command {
        CommandKind::Install {
            session,
            every,
            path,
            allow_writes,
            supervised,
            no_catch_up,
            grace_minutes,
            catch_up,
        } => install(
            session,
            every,
            path,
            *allow_writes,
            *supervised,
            *catch_up || !(*no_catch_up || grace_minutes.is_some()),
            *grace_minutes,
        ),
        CommandKind::RunOnce { schedule } => run_once(schedule),
        CommandKind::Uninstall { schedule } => uninstall(schedule),
        CommandKind::List { path } => list(path),
    }
}

fn install(
    session: &str,
    every: &str,
    path: &Path,
    allow_writes: bool,
    supervised: bool,
    catch_up: bool,
    grace_minutes: Option<u64>,
) -> CliResult {
    chat_history::check_name(session)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    let root = fs::canonicalize(path)?;
    let session_path = root.join(".plaesy").join("chats").join(session);
    if !session_path.is_file() {
        return Err(format!("saved session does not exist: {}", session_path.display()).into());
    }
    let every_seconds =
        parse_interval(every).map_err(|err| io::Error::new(io::ErrorKind::InvalidInput, err))?;
    if grace_minutes == Some(0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "grace-minutes must be greater than zero",
        )
        .into());
    }
    let grace_seconds = grace_minutes
        .map(|minutes| {
            minutes.checked_mul(60).ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "grace-minutes is too large")
            })
        })
        .transpose()?;
    let id = schedule_id(&root, session);
    let spec = ScheduleSpec {
        id: id.clone(),
        session: session.to_owned(),
        root: root.clone(),
        every_seconds,
        catch_up: Some(catch_up),
        last_run_at: None,
        grace_minutes: grace_seconds,
        allow_writes,
        supervised,
    };
    let dir = root.join(".plaesy").join("goal-schedules");
    fs::create_dir_all(&dir)?;
    let schedule = dir.join(format!("goal-{id}.json"));
    write_json(&schedule, &spec)?;
    if let Err(err) = register(&schedule, &spec) {
        let _ = fs::remove_file(&schedule);
        return Err(err.into());
    }
    println!("installed goal schedule {} every {}", id, every);
    Ok(())
}

fn run_once(schedule: &Path) -> CliResult {
    run_once_with(schedule, || Ok(SystemTime::now()), launch_chat)
}

fn run_once_with(
    schedule: &Path,
    now: impl FnOnce() -> Result<SystemTime, io::Error>,
    launch: impl FnOnce(&ScheduleSpec) -> CliResult,
) -> CliResult {
    let _lock = match RunLock::acquire(&schedule.with_extension("lock"))? {
        Some(lock) => lock,
        None => {
            let spec: ScheduleSpec = read_json(schedule)?;
            println!(
                "goal schedule {} skipped: previous run is still active",
                spec.id
            );
            return Ok(());
        }
    };
    let mut spec: ScheduleSpec = read_json(schedule)?;
    let now = now()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_secs();
    if let Some(due) = spec
        .last_run_at
        .and_then(|last| last.checked_add(spec.every_seconds))
    {
        if now < due {
            println!("goal schedule {} skipped: not due yet", spec.id);
            return Ok(());
        }
    }
    if should_skip_missed_run(
        spec.last_run_at,
        now,
        spec.every_seconds,
        spec.catch_up.unwrap_or(spec.grace_minutes.is_none()),
        spec.grace_minutes,
        false,
    ) {
        let count = missed_slots(spec.last_run_at, now, spec.every_seconds);
        let first_missed_at = spec
            .last_run_at
            .and_then(|last| last.checked_add(spec.every_seconds))
            .unwrap_or(now);
        append_execution(
            schedule,
            &ScheduleExecution {
                schedule_id: spec.id.clone(),
                scheduled_at: first_missed_at,
                status: "skipped".to_owned(),
                skipped_slots: count,
            },
        )?;
        spec.last_run_at = Some(now);
        write_json(schedule, &spec)?;
        println!(
            "goal schedule {} skipped: missed interval expired ({count} slots)",
            spec.id
        );
        return Ok(());
    }
    // Durable claim precedes scheduler-state advancement and launch.
    append_execution(
        schedule,
        &ScheduleExecution {
            schedule_id: spec.id.clone(),
            scheduled_at: now,
            status: "started".to_owned(),
            skipped_slots: 0,
        },
    )?;
    spec.last_run_at = Some(now);
    write_json(schedule, &spec)?;
    let result = launch(&spec);
    append_execution(
        schedule,
        &ScheduleExecution {
            schedule_id: spec.id.clone(),
            scheduled_at: now,
            status: if result.is_ok() {
                "completed"
            } else {
                "failed"
            }
            .to_owned(),
            skipped_slots: 0,
        },
    )?;
    result
}

fn launch_chat(spec: &ScheduleSpec) -> CliResult {
    let executable = std::env::current_exe()?;
    let mut command = Command::new(executable);
    command
        .arg("chat")
        .arg("--path")
        .arg(&spec.root)
        .arg("--resume")
        .arg(&spec.session)
        .stdin(Stdio::null());
    if spec.allow_writes {
        command.arg("--allow-writes");
    }
    if spec.supervised {
        command.arg("--supervised");
    }
    let status = command.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("goal schedule {} exited with {status}", spec.id).into())
    }
}

fn missed_slots(last_run_at: Option<u64>, now: u64, interval: u64) -> u64 {
    let Some(last) = last_run_at else {
        return 0;
    };
    let Some(first_due) = last.checked_add(interval) else {
        return 0;
    };
    if now < first_due {
        return 0;
    }
    now.saturating_sub(first_due) / interval + 1
}

fn should_skip_missed_run(
    last_run_at: Option<u64>,
    now: u64,
    interval: u64,
    catch_up: bool,
    grace_seconds: Option<u64>,
    explicit_catch_up: bool,
) -> bool {
    if catch_up || explicit_catch_up {
        return false;
    }
    let Some(last) = last_run_at else {
        return false;
    };
    let Some(due) = last.checked_add(interval) else {
        return false;
    };
    now > due.saturating_add(grace_seconds.unwrap_or(interval))
}

fn uninstall(schedule: &Path) -> CliResult {
    let spec: ScheduleSpec = read_json(schedule)?;
    unregister(&spec)?;
    if schedule.exists() {
        fs::remove_file(schedule)?;
    }
    println!("uninstalled goal schedule {}", spec.id);
    Ok(())
}

fn schedule_paths(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = fs::read_dir(dir)?
        .map(|entry| entry.map(|entry| entry.path()))
        .collect::<io::Result<_>>()?;
    paths.retain(|path| path.extension().is_some_and(|ext| ext == "json"));
    paths.sort();
    Ok(paths)
}

fn list(path: &Path) -> CliResult {
    let root = fs::canonicalize(path)?;
    let dir = root.join(".plaesy").join("goal-schedules");
    if !dir.is_dir() {
        return Ok(());
    }
    for path in schedule_paths(&dir)? {
        let spec: ScheduleSpec = read_json(&path)?;
        println!(
            "{}\t{}\tevery {}s\twrites={} supervised={}",
            spec.id, spec.session, spec.every_seconds, spec.allow_writes, spec.supervised
        );
    }
    Ok(())
}

fn parse_interval(value: &str) -> Result<u64, String> {
    let value = value.trim();
    let (number, multiplier) = value.split_at(value.len().saturating_sub(1));
    let multiplier = match multiplier {
        "s" => 1,
        "m" => 60,
        "h" => 60 * 60,
        "d" => 24 * 60 * 60,
        _ => return Err(format!("invalid interval {value:?}; use Ns, Nm, Nh, or Nd")),
    };
    let number = number
        .parse::<u64>()
        .map_err(|_| format!("invalid interval {value:?}"))?;
    if number == 0 {
        return Err("interval must be greater than zero".into());
    }
    number
        .checked_mul(multiplier)
        .ok_or_else(|| "interval is too large".to_owned())
}

fn schedule_id(root: &Path, session: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(root.to_string_lossy().as_bytes());
    digest.update([0]);
    digest.update(session.as_bytes());
    let short: String = digest
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    short
}

fn append_execution(schedule: &Path, execution: &ScheduleExecution) -> io::Result<()> {
    let directory = schedule.parent().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "schedule has no parent directory",
        )
    })?;
    fs::create_dir_all(directory)?;
    let path = execution_history_path(schedule, &execution.schedule_id)?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    use std::io::Write;
    serde_json::to_writer(&mut file, execution).map_err(io::Error::other)?;
    file.write_all(b"\n")
}

fn write_json(path: &Path, value: &ScheduleSpec) -> io::Result<()> {
    let temporary = path.with_extension("json.tmp");
    fs::write(
        &temporary,
        serde_json::to_vec_pretty(value).map_err(io::Error::other)?,
    )?;
    // Windows does not replace an existing destination during rename.
    if path.exists() {
        fs::remove_file(path)?;
    }
    fs::rename(temporary, path)
}

fn read_json(path: &Path) -> io::Result<ScheduleSpec> {
    let bytes = fs::read(path)?;
    serde_json::from_slice(&bytes).map_err(io::Error::other)
}

struct RunLock {
    path: PathBuf,
}

impl RunLock {
    fn acquire(path: &Path) -> io::Result<Option<Self>> {
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(_) => Ok(Some(Self {
                path: path.to_owned(),
            })),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let stale = fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .and_then(|modified| {
                        SystemTime::now()
                            .duration_since(modified)
                            .map_err(io::Error::other)
                    })
                    .is_ok_and(|age| age > LOCK_MAX_AGE);
                if stale {
                    let _ = fs::remove_file(path);
                    return Self::acquire(path);
                }
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}

impl Drop for RunLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn register(schedule: &Path, spec: &ScheduleSpec) -> Result<(), String> {
    #[cfg(windows)]
    {
        let task_name = task_name(spec);
        let command = scheduled_command(schedule)?;
        run_process(
            "schtasks.exe",
            &[
                "/Create",
                "/F",
                "/TN",
                &task_name,
                "/TR",
                &command,
                "/SC",
                "MINUTE",
                "/MO",
                &minutes(spec.every_seconds),
            ],
        )?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        register_linux(schedule, spec)
    }
    #[cfg(target_os = "macos")]
    {
        register_macos(schedule, spec)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = (schedule, spec);
        Err("goal scheduling is supported on Windows, Linux, and macOS".into())
    }
}

fn unregister(spec: &ScheduleSpec) -> Result<(), String> {
    #[cfg(windows)]
    {
        let task_name = task_name(spec);
        let _ = Command::new("schtasks.exe")
            .args(["/Delete", "/F", "/TN", &task_name])
            .status();
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        unregister_linux(spec)
    }
    #[cfg(target_os = "macos")]
    {
        unregister_macos(spec)
    }
    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    {
        let _ = spec;
        Err("goal scheduling is supported on Windows, Linux, and macOS".into())
    }
}

// macOS writes its own ProgramArguments in the plist, so this is only used on Windows and Linux.
#[cfg(any(windows, target_os = "linux"))]
fn scheduled_command(schedule: &Path) -> Result<String, String> {
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    Ok(format!(
        "{} chat-schedule run-once --schedule {}",
        quote_arg(&executable.to_string_lossy()),
        quote_arg(&schedule.to_string_lossy())
    ))
}

fn run_process(program: &str, args: &[&str]) -> Result<(), String> {
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|error| format!("{program}: {error}"))?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("{program} exited with {status}"))
}

#[cfg(windows)]
fn task_name(spec: &ScheduleSpec) -> String {
    format!("Plaesy Goal {}", spec.id)
}

#[cfg(windows)]
fn minutes(seconds: u64) -> String {
    seconds.div_ceil(60).max(1).to_string()
}

#[cfg(any(windows, target_os = "linux"))]
fn quote_arg(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\\\""))
}

#[cfg(target_os = "linux")]
fn register_linux(schedule: &Path, spec: &ScheduleSpec) -> Result<(), String> {
    let root = dirs::config_dir()
        .ok_or_else(|| "could not resolve user configuration directory".to_owned())?
        .join("systemd")
        .join("user");
    fs::create_dir_all(&root).map_err(|error| error.to_string())?;
    let name = format!("plaesy-goal-{}", spec.id);
    let service = format!(
        "[Unit]\nDescription=Run Plaesy goal {}\n\n[Service]\nType=oneshot\nExecStart={}\n",
        spec.id,
        systemd_quote(&scheduled_command(schedule)?)
    );
    let timer = format!(
        "[Unit]\nDescription=Schedule Plaesy goal {}\n\n[Timer]\nOnUnitActiveSec={}s\nPersistent=true\nUnit={name}.service\n\n[Install]\nWantedBy=timers.target\n",
        spec.id, spec.every_seconds
    );
    fs::write(root.join(format!("{name}.service")), service).map_err(|error| error.to_string())?;
    fs::write(root.join(format!("{name}.timer")), timer).map_err(|error| error.to_string())?;
    run_process("systemctl", &["--user", "daemon-reload"])?;
    run_process(
        "systemctl",
        &["--user", "enable", "--now", &format!("{name}.timer")],
    )
}

#[cfg(target_os = "linux")]
fn unregister_linux(spec: &ScheduleSpec) -> Result<(), String> {
    let name = format!("plaesy-goal-{}", spec.id);
    let _ = Command::new("systemctl")
        .args(["--user", "disable", "--now", &format!("{name}.timer")])
        .status();
    let root = dirs::config_dir()
        .ok_or_else(|| "could not resolve user configuration directory".to_owned())?
        .join("systemd")
        .join("user");
    for suffix in ["service", "timer"] {
        let path = root.join(format!("{name}.{suffix}"));
        if path.exists() {
            fs::remove_file(path).map_err(|error| error.to_string())?;
        }
    }
    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .status();
    Ok(())
}

#[cfg(target_os = "linux")]
fn systemd_quote(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
    )
}

#[cfg(target_os = "macos")]
fn register_macos(schedule: &Path, spec: &ScheduleSpec) -> Result<(), String> {
    let home = dirs::home_dir().ok_or_else(|| "could not resolve home directory".to_owned())?;
    let agents = home.join("Library").join("LaunchAgents");
    fs::create_dir_all(&agents).map_err(|error| error.to_string())?;
    let label = format!("com.plaesy.goal-{}", spec.id);
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict><key>Label</key><string>{label}</string><key>ProgramArguments</key><array><string>{}</string><string>chat-schedule</string><string>run-once</string><string>--schedule</string><string>{}</string></array><key>StartInterval</key><integer>{}</integer></dict></plist>\n",
        xml(&std::env::current_exe().map_err(|error| error.to_string())?.to_string_lossy()),
        xml(&schedule.to_string_lossy()),
        spec.every_seconds
    );
    let path = agents.join(format!("{label}.plist"));
    fs::write(&path, plist).map_err(|error| error.to_string())?;
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    let qualified = format!("{domain}/{label}");
    let _ = Command::new("launchctl")
        .args(["bootout", &qualified])
        .status();
    run_process(
        "launchctl",
        &[
            "bootstrap",
            &domain,
            path.to_str()
                .ok_or_else(|| "invalid LaunchAgent path".to_owned())?,
        ],
    )
}

#[cfg(target_os = "macos")]
fn unregister_macos(spec: &ScheduleSpec) -> Result<(), String> {
    let home = dirs::home_dir().ok_or_else(|| "could not resolve home directory".to_owned())?;
    let label = format!("com.plaesy.goal-{}", spec.id);
    let domain = format!("gui/{}", unsafe { libc::getuid() });
    let qualified = format!("{domain}/{label}");
    let _ = Command::new("launchctl")
        .args(["bootout", &qualified])
        .status();
    let path = home
        .join("Library")
        .join("LaunchAgents")
        .join(format!("{label}.plist"));
    if path.exists() {
        fs::remove_file(path).map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    #[cfg(any(windows, target_os = "linux"))]
    use super::scheduled_command;
    use super::{
        execution_history_path, missed_slots, parse_interval, run_once_with, schedule_id,
        schedule_paths, should_skip_missed_run, ScheduleSpec,
    };
    use std::fs;
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    fn test_spec() -> ScheduleSpec {
        ScheduleSpec {
            id: "test".into(),
            session: "session.jsonl".into(),
            root: Path::new("/tmp").to_path_buf(),
            every_seconds: 60,
            catch_up: Some(true),
            last_run_at: None,
            grace_minutes: None,
            allow_writes: false,
            supervised: false,
        }
    }

    fn at(seconds: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
    }

    #[test]
    fn interval_parser_accepts_units_and_rejects_zero() {
        assert_eq!(parse_interval("15m"), Ok(900));
        assert_eq!(parse_interval("2h"), Ok(7_200));
        assert!(parse_interval("0s").is_err());
        assert!(parse_interval("ten").is_err());
    }

    #[test]
    fn schedule_id_is_stable_and_scoped_to_root_and_session() {
        let a = schedule_id(Path::new("C:/project"), "chat-1.jsonl");
        assert_eq!(a, schedule_id(Path::new("C:/project"), "chat-1.jsonl"));
        assert_ne!(a, schedule_id(Path::new("C:/other"), "chat-1.jsonl"));
        assert_ne!(a, schedule_id(Path::new("C:/project"), "chat-2.jsonl"));
    }

    #[test]
    fn schedule_paths_filters_and_sorts_specs_and_reports_directory_errors() {
        let temp = tempfile::tempdir().expect("tempdir");
        fs::write(temp.path().join("b.json"), "{}").expect("b spec");
        fs::write(temp.path().join("a.json"), "{}").expect("a spec");
        fs::write(temp.path().join("ignore.txt"), "{}").expect("other file");
        let paths = schedule_paths(temp.path()).expect("read directory");
        assert_eq!(
            paths,
            [temp.path().join("a.json"), temp.path().join("b.json")]
        );
        let file = temp.path().join("not-a-directory");
        fs::write(&file, "x").expect("file");
        assert!(schedule_paths(&file).is_err());
    }

    #[cfg(any(windows, target_os = "linux"))]
    #[test]
    fn scheduled_command_uses_resolved_executable_and_quoted_schedule_path() {
        let schedule = Path::new("/tmp/path with spaces/schedule.json");
        let command = scheduled_command(schedule).expect("resolve current executable");
        let executable = std::env::current_exe().expect("test executable");
        assert!(command.starts_with(&format!(
            "\"{}\" chat-schedule run-once --schedule ",
            executable.display()
        )));
        assert!(command.ends_with("\"/tmp/path with spaces/schedule.json\""));
    }

    #[test]
    fn run_once_persists_due_guard_before_launch_and_consumes_failed_occurrence() {
        let temp = tempfile::tempdir().expect("tempdir");
        let schedule = temp.path().join("schedule.json");
        let mut spec = test_spec();
        spec.last_run_at = Some(100);
        super::write_json(&schedule, &spec).expect("write schedule");

        let launched = std::cell::Cell::new(0);
        let result = run_once_with(
            &schedule,
            || Ok(at(160)),
            |_| {
                launched.set(launched.get() + 1);
                Ok(())
            },
        );
        assert!(result.is_ok());
        assert_eq!(launched.get(), 1);
        let saved: ScheduleSpec = super::read_json(&schedule).expect("read schedule");
        assert_eq!(saved.last_run_at, Some(160));
        let history = fs::read_to_string(temp.path().join("test.executions.jsonl"))
            .expect("execution history persists");
        let executions: Vec<super::ScheduleExecution> = history
            .lines()
            .map(|line| serde_json::from_str(line).expect("parse execution"))
            .collect();
        assert_eq!(
            executions
                .iter()
                .map(|item| item.status.as_str())
                .collect::<Vec<_>>(),
            ["started", "completed"]
        );
        assert!(executions.iter().all(|item| item.scheduled_at == 160));

        run_once_with(
            &schedule,
            || Ok(at(200)),
            |_| {
                launched.set(launched.get() + 1);
                Ok(())
            },
        )
        .expect("not-due execution is harmless");
        assert_eq!(launched.get(), 1);

        let error = run_once_with(
            &schedule,
            || Ok(at(220)),
            |_| Err(std::io::Error::other("launch failed").into()),
        )
        .expect_err("launch failure should surface");
        assert!(error.to_string().contains("launch failed"));
        let saved: ScheduleSpec = super::read_json(&schedule).expect("read schedule");
        assert_eq!(saved.last_run_at, Some(220));
        let history = fs::read_to_string(temp.path().join("test.executions.jsonl"))
            .expect("execution history persists");
        let executions: Vec<super::ScheduleExecution> = history
            .lines()
            .map(|line| serde_json::from_str(line).expect("parse execution"))
            .collect();
        assert_eq!(
            executions
                .iter()
                .map(|item| item.status.as_str())
                .collect::<Vec<_>>(),
            ["started", "completed", "started", "failed"]
        );
        assert!(executions
            .iter()
            .all(|item| item.scheduled_at == 160 || item.scheduled_at == 220));

        // Timestamp commits before launch: a launch error is ambiguous, so do not replay.
        run_once_with(
            &schedule,
            || Ok(at(220)),
            |_| {
                launched.set(launched.get() + 1);
                Ok(())
            },
        )
        .expect("failed occurrence must not be dispatched twice");
        assert_eq!(launched.get(), 1);
    }

    #[test]
    fn execution_history_path_rejects_unsafe_schedule_ids() {
        let schedule = Path::new("/tmp/schedule.json");
        assert_eq!(
            execution_history_path(schedule, "abc-123").unwrap(),
            Path::new("/tmp/abc-123.executions.jsonl")
        );
        assert!(execution_history_path(schedule, "../escape").is_err());
        assert!(execution_history_path(schedule, "").is_err());
    }

    #[test]
    fn no_catch_up_persists_skipped_slot_execution() {
        let temp = tempfile::tempdir().expect("tempdir");
        let schedule = temp.path().join("schedule.json");
        let mut spec = test_spec();
        spec.catch_up = Some(false);
        spec.last_run_at = Some(100);
        super::write_json(&schedule, &spec).expect("write schedule");
        let launched = std::cell::Cell::new(false);

        run_once_with(
            &schedule,
            || Ok(at(280)),
            |_| {
                launched.set(true);
                Ok(())
            },
        )
        .expect("expired schedule is skipped");

        assert!(!launched.get());
        let history = fs::read_to_string(temp.path().join("test.executions.jsonl"))
            .expect("execution history persists");
        let execution: super::ScheduleExecution =
            serde_json::from_str(history.trim()).expect("parse execution");
        assert_eq!(execution.schedule_id, "test");
        assert_eq!(execution.scheduled_at, 160);
        assert_eq!(execution.status, "skipped");
        assert_eq!(execution.skipped_slots, 3);
    }

    #[test]
    fn old_spec_defaults_to_catch_up() {
        let spec: ScheduleSpec = serde_json::from_str(
            r#"{"id":"x","session":"s","root":"/tmp","every_seconds":60,"allow_writes":false,"supervised":false}"#,
        )
        .unwrap();
        assert_eq!(spec.catch_up, None);
        assert_eq!(spec.last_run_at, None);
        assert_eq!(spec.grace_minutes, None);
    }

    #[test]
    fn catch_up_collapses_overdue_slots_into_one_run() {
        assert!(!should_skip_missed_run(
            Some(100),
            10_000,
            60,
            true,
            None,
            false
        ));
        assert!(should_skip_missed_run(
            Some(100),
            10_000,
            60,
            false,
            None,
            false
        ));
    }

    #[test]
    fn missed_slots_counts_expired_intervals_without_overflow() {
        assert_eq!(missed_slots(None, 1_000, 60), 0);
        assert_eq!(missed_slots(Some(100), 159, 60), 0);
        assert_eq!(missed_slots(Some(100), 160, 60), 1);
        assert_eq!(missed_slots(Some(100), 280, 60), 3);
        assert_eq!(missed_slots(Some(u64::MAX - 5), u64::MAX, 60), 0);
        assert_eq!(missed_slots(Some(0), u64::MAX, 1), u64::MAX);
    }

    #[test]
    fn grace_override_controls_missed_run_boundary() {
        assert!(!should_skip_missed_run(
            Some(100),
            460,
            60,
            false,
            Some(300),
            false
        ));
        assert!(should_skip_missed_run(
            Some(100),
            461,
            60,
            false,
            Some(300),
            false
        ));
        assert!(!should_skip_missed_run(
            Some(100),
            10_000,
            60,
            true,
            Some(300),
            false
        ));
        assert!(!should_skip_missed_run(
            Some(100),
            10_000,
            60,
            false,
            Some(300),
            true
        ));
    }

    #[test]
    fn schedule_spec_round_trips() {
        let spec = ScheduleSpec {
            id: "abc".into(),
            session: "chat-1.jsonl".into(),
            root: Path::new("C:/project").into(),
            every_seconds: 900,
            catch_up: Some(true),
            last_run_at: Some(100),
            grace_minutes: None,
            allow_writes: false,
            supervised: true,
        };
        let json = serde_json::to_string(&spec).expect("serialize");
        assert_eq!(
            serde_json::from_str::<ScheduleSpec>(&json).expect("parse"),
            spec
        );
    }
}
