//! Durable subagent runs: detached worktrees, background execution, batch submission,
//! progress logs, resumability, and capability inheritance.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Stdio};
use std::time::Duration;

use clap::{Args as ClapArgs, Subcommand};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::chat_tools;
use crate::delegate::{Message, Request};

const MAX_NESTED_DEPTH: u32 = 4;

/// Folder under the repository where subagent worktrees and run state are created.
#[must_use]
pub fn dir(repo: &Path) -> PathBuf {
    repo.join(".plaesy").join("subagents")
}

fn run_dir(repo: &Path, name: &str) -> PathBuf {
    dir(repo).join(name)
}

fn request_path(repo: &Path, name: &str) -> PathBuf {
    run_dir(repo, name).join("request.json")
}

fn result_path(repo: &Path, name: &str) -> PathBuf {
    run_dir(repo, name).join("result.json")
}

fn events_path(repo: &Path, name: &str) -> PathBuf {
    run_dir(repo, name).join("events.jsonl")
}

fn log_path(repo: &Path, name: &str) -> PathBuf {
    run_dir(repo, name).join("live.log")
}

/// Durable lifecycle record for one subagent run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunRecord {
    pub name: String,
    pub task: String,
    pub status: String,
    pub worktree: PathBuf,
}

/// Appends one lifecycle record to the project-local subagent ledger.
///
/// # Errors
///
/// The ledger directory cannot be created or the record cannot be appended.
pub fn record(repo: &Path, record: RunRecord) -> Result<(), String> {
    let folder = dir(repo);
    fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
    let path = folder.join("runs.jsonl");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut file, &record).map_err(|error| error.to_string())?;
    file.write_all(b"\n").map_err(|error| error.to_string())?;
    Ok(())
}

/// Reads the durable subagent lifecycle ledger. Malformed lines are skipped so one damaged record
/// does not hide the rest of the run history.
///
/// # Errors
///
/// Returns an I/O error other than a missing ledger.
pub fn list(repo: &Path) -> Result<Vec<Value>, String> {
    let path = dir(repo).join("runs.jsonl");
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.to_string()),
    };
    Ok(text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        .collect())
}

/// Creates a detached worktree of `HEAD` at `dest`.
///
/// # Errors
///
/// The git error text, or the I/O error when git cannot be started.
pub fn create_worktree(repo: &Path, dest: &Path) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let output = ProcessCommand::new("git")
        .arg("-C")
        .arg(repo)
        .args(["worktree", "add", "--detach"])
        .arg(dest)
        .arg("HEAD")
        .output()
        .map_err(|e| format!("git tidak bisa dijalankan: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// A new name for one subagent run, from the time it starts.
#[must_use]
pub fn new_name() -> String {
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let sequence = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("sub-{millis}-{}-{sequence}", std::process::id())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunRequest {
    repo: PathBuf,
    name: String,
    task: String,
    provider: String,
    timeout_ms: u64,
    max_tokens: u32,
    allow_writes: bool,
    require_approval: bool,
    web: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct RunResult {
    pub(crate) status: String,
    pub(crate) text: String,
}

/// Waits for a durable terminal result without cancelling the worker on timeout.
pub(crate) fn wait_for_result(
    repo: &Path,
    name: &str,
    timeout: Duration,
) -> Result<RunResult, String> {
    let deadline = std::time::Instant::now() + timeout;
    loop {
        match fs::read(result_path(repo, name)) {
            Ok(bytes) => match serde_json::from_slice::<RunResult>(&bytes) {
                Ok(result) if matches!(result.status.as_str(), "completed" | "failed") => {
                    return Ok(result);
                }
                Ok(_) | Err(_) => {}
            },
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
        if std::time::Instant::now() >= deadline {
            return Err(format!("subagent {name} is still running; inspect with `plaesy subagent log --name {name} --follow`"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn append_event(repo: &Path, name: &str, event: &str, detail: &str) -> Result<(), String> {
    let path = events_path(repo, name);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    let value = serde_json::json!({
        "at": std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()),
        "event": event,
        "detail": detail,
    });
    serde_json::to_writer(&mut file, &value).map_err(|e| e.to_string())?;
    file.write_all(b"\n").map_err(|e| e.to_string())?;
    Ok(())
}

fn update_status(
    repo: &Path,
    name: &str,
    task: &str,
    worktree: &Path,
    status: &str,
) -> Result<(), String> {
    record(
        repo,
        RunRecord {
            name: name.to_owned(),
            task: task.to_owned(),
            status: status.to_owned(),
            worktree: worktree.to_owned(),
        },
    )
}

/// Starts one detached background child and returns its durable run name.
///
/// # Errors
///
/// Returns an error when the worktree, request, or child process cannot be created.
#[allow(clippy::too_many_arguments)]
pub fn start_background(
    repo: &Path,
    task: &str,
    provider: &str,
    timeout: Duration,
    max_tokens: u32,
    allow_writes: bool,
    require_approval: bool,
    web: bool,
) -> Result<String, String> {
    if task.trim().is_empty() {
        return Err("task kosong".to_owned());
    }
    let depth = std::env::var("PLAESY_SUBAGENT_DEPTH")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(0);
    if depth >= MAX_NESTED_DEPTH {
        return Err(format!(
            "nested delegation depth limit reached ({MAX_NESTED_DEPTH})"
        ));
    }
    let name = new_name();
    let worktree = dir(repo).join(&name);
    create_worktree(repo, &worktree)?;
    fs::create_dir_all(run_dir(repo, &name)).map_err(|e| e.to_string())?;
    let request = RunRequest {
        repo: repo.to_owned(),
        name: name.clone(),
        task: task.to_owned(),
        provider: provider.to_owned(),
        timeout_ms: timeout.as_millis().try_into().unwrap_or(u64::MAX),
        max_tokens,
        allow_writes,
        require_approval,
        web,
    };
    fs::write(
        request_path(repo, &name),
        serde_json::to_vec_pretty(&request).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    update_status(repo, &name, task, &worktree, "queued")?;
    append_event(repo, &name, "queued", task)?;

    launch_background(repo, &name, task, &worktree, depth, std::env::current_exe())?;
    Ok(name)
}

fn launch_background(
    repo: &Path,
    name: &str,
    task: &str,
    worktree: &Path,
    depth: u32,
    executable: io::Result<PathBuf>,
) -> Result<(), String> {
    let launch = executable.and_then(|path| spawn_background(repo, name, depth, &path));
    if let Err(error) = launch {
        let detail = format!("menjalankan background subagent: {error}");
        fail_run(repo, name, task, worktree, &detail).map_err(|error| error.to_string())?;
        return Err(detail);
    }
    Ok(())
}

fn spawn_background(
    repo: &Path,
    name: &str,
    depth: u32,
    executable: &Path,
) -> io::Result<std::process::Child> {
    let log = File::create(log_path(repo, name))?;
    let err = log.try_clone()?;
    ProcessCommand::new(executable)
        .arg("subagent")
        .arg("run")
        .arg("--path")
        .arg(repo)
        .arg("--name")
        .arg(name)
        .env("PLAESY_SUBAGENT_DEPTH", (depth + 1).to_string())
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .spawn()
}

/// CLI for durable background subagents.
#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start one background run.
    Start {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        task: String,
        #[arg(long, default_value = "")]
        provider: String,
        #[arg(long, default_value = "120s")]
        timeout: String,
        #[arg(long, default_value_t = 0)]
        max_tokens: u32,
        #[arg(long)]
        allow_writes: bool,
        #[arg(long)]
        supervised: bool,
        #[arg(long)]
        web: bool,
    },
    /// Start multiple independent background runs.
    Batch {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long = "task", required = true)]
        tasks: Vec<String>,
        #[arg(long, default_value = "")]
        provider: String,
        #[arg(long, default_value = "120s")]
        timeout: String,
        #[arg(long, default_value_t = 0)]
        max_tokens: u32,
        #[arg(long)]
        allow_writes: bool,
        #[arg(long)]
        supervised: bool,
        #[arg(long)]
        web: bool,
    },
    /// Execute a queued run in the foreground child process.
    Run {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        name: String,
    },
    /// List lifecycle records.
    List {
        #[arg(long, default_value = ".")]
        path: PathBuf,
    },
    /// Print durable progress events and the live log.
    Log {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        name: String,
        #[arg(long)]
        follow: bool,
    },
    /// Resume every queued or running run, or one named run.
    Resume {
        #[arg(long, default_value = ".")]
        path: PathBuf,
        #[arg(long)]
        name: Option<String>,
    },
}

/// Executes the subagent CLI.
///
/// # Errors
///
/// Returns parsing, provider, filesystem, or child-run errors.
pub fn run(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    match &args.command {
        Command::Start {
            path,
            task,
            provider,
            timeout,
            max_tokens,
            allow_writes,
            supervised,
            web,
        } => {
            let timeout = crate::reach::duration::parse(timeout)
                .ok_or_else(|| format!("invalid --timeout {timeout:?}"))?;
            let name = start_background(
                path,
                task,
                provider,
                timeout,
                *max_tokens,
                *allow_writes,
                *supervised,
                *web,
            )?;
            println!("queued {name}");
        }
        Command::Batch {
            path,
            tasks,
            provider,
            timeout,
            max_tokens,
            allow_writes,
            supervised,
            web,
        } => {
            let timeout = crate::reach::duration::parse(timeout)
                .ok_or_else(|| format!("invalid --timeout {timeout:?}"))?;
            for task in tasks {
                let name = start_background(
                    path,
                    task,
                    provider,
                    timeout,
                    *max_tokens,
                    *allow_writes,
                    *supervised,
                    *web,
                )?;
                println!("queued {name}  {task}");
            }
        }
        Command::Run { path, name } => execute(path, name)?,
        Command::List { path } => {
            for record in list(path)? {
                println!(
                    "{}  {}  {}  {}",
                    record["name"].as_str().unwrap_or("?"),
                    record["status"].as_str().unwrap_or("?"),
                    record["worktree"].as_str().unwrap_or("?"),
                    record["task"].as_str().unwrap_or("?")
                );
            }
        }
        Command::Log { path, name, follow } => print_log(path, name, *follow)?,
        Command::Resume { path, name } => resume(path, name.as_deref())?,
    }
    Ok(())
}

fn execute(repo: &Path, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    let worktree = run_dir(repo, name);
    let request = fs::read(request_path(repo, name))
        .and_then(|bytes| serde_json::from_slice::<RunRequest>(&bytes).map_err(io::Error::other));
    let request = match request {
        Ok(request) => request,
        Err(error) => {
            let records = list(repo)?;
            let task = records
                .iter()
                .rev()
                .find(|record| record["name"] == name)
                .and_then(|record| record["task"].as_str())
                .unwrap_or("");
            fail_run(repo, name, task, &worktree, &error.to_string())?;
            return Err(error.into());
        }
    };
    update_status(repo, name, &request.task, &worktree, "running")?;
    append_event(repo, name, "started", &request.task)?;

    let cfg = match super::delegate::load_delegate_config(repo) {
        Ok(cfg) => cfg,
        Err(error) => {
            fail_run(repo, name, &request.task, &worktree, &error.to_string())?;
            return Err(error);
        }
    };
    let provider_name = if request.provider.is_empty() {
        match super::chat::default_provider(&cfg) {
            Ok(name) => name,
            Err(error) => {
                fail_run(repo, name, &request.task, &worktree, &error)?;
                return Err(error.into());
            }
        }
    } else {
        request.provider.clone()
    };
    let getenv: crate::delegate::providers::Getenv =
        std::sync::Arc::new(|key: &str| std::env::var(key).ok());
    let provider = match super::chat::open_provider(&cfg, &provider_name, false, &getenv) {
        Ok(provider) => provider,
        Err(error) => {
            fail_run(repo, name, &request.task, &worktree, &error)?;
            return Err(error.into());
        }
    };
    execute_with_provider(repo, name, &request, provider.as_ref())
}

fn execute_with_provider(
    repo: &Path,
    name: &str,
    request: &RunRequest,
    provider: &dyn crate::delegate::Provider,
) -> Result<(), Box<dyn std::error::Error>> {
    let worktree = run_dir(repo, name);
    let tools = chat_tools::Tools {
        root: worktree.clone(),
        allow_writes: request.allow_writes,
        require_approval: request.require_approval,
        web: request.web,
    };
    let messages = vec![
        Message::system(chat_tools::protocol(&tools)),
        Message::system("Kerjakan tugas ini hanya di worktree subagent yang diberikan."),
        Message::user(request.task.clone()),
    ];
    let req = Request {
        prompt: String::new(),
        max_output_tokens: request.max_tokens,
        timeout: Duration::from_millis(request.timeout_ms),
        dir: worktree.display().to_string(),
    };
    let mut undo = Vec::new();
    let mut notes = String::new();
    let mut progress_event_error = None;
    let result = chat_tools::run_turn(provider, &messages, &req, &tools, &mut undo, &mut |note| {
        notes.push_str(note);
        notes.push('\n');
        if let Err(error) = append_event(repo, name, "progress", note) {
            progress_event_error.get_or_insert(error);
        }
        println!("{note}");
    });
    let (status, text) = match result {
        Ok(response) => ("completed".to_owned(), response.text),
        Err(error) => ("failed".to_owned(), error.to_string()),
    };
    let output = RunResult {
        status: status.clone(),
        text: text.clone(),
    };
    fs::write(result_path(repo, name), serde_json::to_vec_pretty(&output)?)?;
    let event_error = append_event(repo, name, &status, &text)
        .err()
        .or(progress_event_error);
    update_status(repo, name, &request.task, &worktree, &status)?;
    if let Some(error) = event_error {
        return Err(format!("hasil dan status tersimpan tetapi event gagal: {error}").into());
    }
    if !notes.is_empty() {
        println!("{notes}");
    }
    if status == "failed" {
        return Err(text.into());
    }
    Ok(())
}

fn fail_run(
    repo: &Path,
    name: &str,
    task: &str,
    worktree: &Path,
    detail: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let output = RunResult {
        status: "failed".to_owned(),
        text: detail.to_owned(),
    };
    fs::write(result_path(repo, name), serde_json::to_vec_pretty(&output)?)?;
    append_event(repo, name, "failed", detail)?;
    update_status(repo, name, task, worktree, "failed")?;
    Ok(())
}

fn read_live_log(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error),
    }
}

fn appended_log_text(text: &str, offset: u64) -> (&str, u64) {
    let start = usize::try_from(offset).unwrap_or(usize::MAX);
    (text.get(start..).unwrap_or(text), text.len() as u64)
}

fn print_log(repo: &Path, name: &str, follow: bool) -> Result<(), Box<dyn std::error::Error>> {
    let path = log_path(repo, name);
    let events = events_path(repo, name);
    if events.exists() {
        print!("{}", fs::read_to_string(events)?);
    }
    if path.exists() {
        print!("{}", fs::read_to_string(&path)?);
    }
    if follow {
        let mut offset = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let text = read_live_log(&path)?;
            let (appended, next_offset) = appended_log_text(&text, offset);
            if next_offset != offset {
                print!("{appended}");
                io::stdout().flush()?;
                offset = next_offset;
            }
            let records = list(repo)?;
            if records
                .iter()
                .rev()
                .find(|r| r["name"] == name)
                .is_some_and(|r| matches!(r["status"].as_str(), Some("completed" | "failed")))
            {
                break;
            }
        }
    }
    Ok(())
}

fn resumable_runs(records: Vec<Value>, only: Option<&str>) -> Vec<Value> {
    let mut seen = HashSet::new();
    records
        .into_iter()
        .rev()
        .filter(|record| {
            let Some(name) = record["name"].as_str() else {
                return false;
            };
            seen.insert(name.to_owned())
                && only.is_none_or(|selected| selected == name)
                && matches!(
                    record["status"].as_str(),
                    Some("queued" | "running" | "resuming")
                )
        })
        .collect()
}

fn spawn_resume(
    executable: &Path,
    repo: &Path,
    name: &str,
) -> std::io::Result<std::process::Child> {
    let log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_path(repo, name))?;
    let err = log.try_clone()?;
    ProcessCommand::new(executable)
        .args(["subagent", "run", "--path"])
        .arg(repo)
        .args(["--name", name])
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(err))
        .spawn()
}

fn resume_one(
    repo: &Path,
    name: &str,
    task: &str,
    worktree: &Path,
    executable: io::Result<PathBuf>,
) -> Result<(), Box<dyn std::error::Error>> {
    update_status(repo, name, task, worktree, "resuming")?;
    let launch = executable.and_then(|path| spawn_resume(&path, repo, name).map(|_| ()));
    if let Err(error) = launch {
        let detail = format!("melanjutkan subagent {name}: {error}");
        fail_run(repo, name, task, worktree, &detail)?;
        return Err(detail.into());
    }
    println!("resumed {name}");
    Ok(())
}

fn resume(repo: &Path, only: Option<&str>) -> Result<(), Box<dyn std::error::Error>> {
    for record in resumable_runs(list(repo)?, only) {
        let name = record["name"].as_str().unwrap_or("");
        let task = record["task"].as_str().unwrap_or("");
        let worktree = PathBuf::from(record["worktree"].as_str().unwrap_or(""));
        resume_one(repo, name, task, &worktree, std::env::current_exe())?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "chat_subagent_test.rs"]
mod chat_subagent_test;
