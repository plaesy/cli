//! Workspace sessions on git worktrees (adapter for `plaesy_domain_workflow::workspace`).
//!
//! Each session is a linked worktree on its own branch `plaesy/ws/<id>`, created from the
//! commit `HEAD` had when the session started. The session file lives at
//! `<root>/.plaesy/workspace/sessions.json`. Its writes go through a temporary file and a
//! rename. Two processes that change the file at the same moment are not serialized; run one
//! writer at a time, as with the identity store.
//!
//! Integration never overwrites a file the main checkout changed since the session started.
//! Such a file is kept in `<root>/.plaesy/workspace/recovery/<id>/` together with the main
//! content still in place, and the session stays `active`.

use plaesy_domain_workflow::workspace::{
    decide, transition, validate_session_id, Decision, SessionEvent, SessionState,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Version of the session file. Bump it when the layout changes.
pub const STORE_VERSION: u32 = 1;

/// Errors from workspace sessions.
#[derive(Debug)]
pub enum WorktreeError {
    /// The session id is not valid.
    InvalidId(&'static str),
    /// No session with this id is recorded.
    UnknownSession(String),
    /// An active session with this id already exists.
    AlreadyActive(String),
    /// A session cannot take the requested event in its current state.
    State(String),
    /// Removing the session would discard uncommitted or unintegrated work. Pass `force`.
    Unsafe { id: String, reason: &'static str },
    /// The main checkout has no commit yet, so there is no starting point.
    NoCommit,
    /// A git command failed.
    Git { args: String, stderr: String },
    /// The session file or a file operation failed.
    Io(String),
}

impl std::fmt::Display for WorktreeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidId(reason) => write!(f, "invalid session id: {reason}"),
            Self::UnknownSession(id) => write!(f, "no session named {id}"),
            Self::AlreadyActive(id) => write!(f, "session {id} is already active"),
            Self::State(text) => write!(f, "{text}"),
            Self::Unsafe { id, reason } => write!(
                f,
                "session {id} cannot be removed: {reason} (use --force to discard it)"
            ),
            Self::NoCommit => write!(f, "the repository has no commit yet; make one first"),
            Self::Git { args, stderr } => write!(f, "git {args} failed: {}", stderr.trim()),
            Self::Io(text) => write!(f, "workspace io: {text}"),
        }
    }
}

impl std::error::Error for WorktreeError {}

/// One session as stored in `sessions.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub id: String,
    pub branch: String,
    /// Commit the session started from.
    pub base: String,
    /// Stored label of [`SessionState`].
    pub state: String,
    /// Unix seconds when the session was created.
    pub created: u64,
}

impl SessionRecord {
    /// The state, or an error for a label this version does not know.
    ///
    /// # Errors
    ///
    /// Returns [`WorktreeError::Io`] for an unknown label.
    pub fn state(&self) -> Result<SessionState, WorktreeError> {
        SessionState::parse(&self.state).ok_or_else(|| {
            WorktreeError::Io(format!("unknown state {} for {}", self.state, self.id))
        })
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoreFile {
    version: u32,
    sessions: Vec<SessionRecord>,
}

/// Status line for `plaesy worktree list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionStatus {
    pub record: SessionRecord,
    /// True when the session is active but its worktree folder is gone.
    pub missing: bool,
}

/// One changed file in a session, relative to its starting commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub path: String,
    /// Blob id of the session's file, or `None` when the session deleted it.
    pub session_blob: Option<String>,
}

/// What integration did, per file and in total.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct IntegrationReport {
    pub applied: Vec<String>,
    pub unchanged: Vec<String>,
    /// Paths the main checkout changed since the session started. Left untouched.
    pub conflicts: Vec<String>,
    /// Folder that holds the session's version of each conflicting path.
    pub recovery_dir: PathBuf,
    /// True when the session moved to `integrated`.
    pub integrated: bool,
}

/// Folder of all workspace state under the project root.
#[must_use]
pub fn workspace_dir(root: &Path) -> PathBuf {
    root.join(".plaesy").join("workspace")
}

fn store_path(root: &Path) -> PathBuf {
    workspace_dir(root).join("sessions.json")
}

/// Folder of the worktree for a session.
#[must_use]
pub fn worktree_path(root: &Path, id: &str) -> PathBuf {
    workspace_dir(root).join("worktrees").join(id)
}

/// Branch name of a session.
#[must_use]
pub fn branch_name(id: &str) -> String {
    format!("plaesy/ws/{id}")
}

fn recovery_dir(root: &Path, id: &str) -> PathBuf {
    workspace_dir(root).join("recovery").join(id)
}

/// Reads the session file. A missing file is an empty list.
///
/// # Errors
///
/// Returns [`WorktreeError::Io`] when the file cannot be read or parsed.
pub fn load(root: &Path) -> Result<Vec<SessionRecord>, WorktreeError> {
    match std::fs::read_to_string(store_path(root)) {
        Ok(text) => {
            let file: StoreFile = serde_json::from_str(&text)
                .map_err(|error| WorktreeError::Io(format!("sessions.json: {error}")))?;
            if file.version != STORE_VERSION {
                return Err(WorktreeError::Io(format!(
                    "sessions.json version {} is not supported",
                    file.version
                )));
            }
            Ok(file.sessions)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(WorktreeError::Io(error.to_string())),
    }
}

fn save(root: &Path, sessions: &[SessionRecord]) -> Result<(), WorktreeError> {
    let io = |error: std::io::Error| WorktreeError::Io(error.to_string());
    std::fs::create_dir_all(workspace_dir(root)).map_err(io)?;
    let file = StoreFile {
        version: STORE_VERSION,
        sessions: sessions.to_vec(),
    };
    let text = serde_json::to_string_pretty(&file)
        .map_err(|error| WorktreeError::Io(error.to_string()))?;
    let path = store_path(root);
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, text).map_err(io)?;
    std::fs::rename(&temp, &path).map_err(io)
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// Runs `git -C <dir> <args>` and returns its stdout.
fn git(dir: &Path, args: &[&str]) -> Result<String, WorktreeError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|error| WorktreeError::Io(format!("cannot run git: {error}")))?;
    if !output.status.success() {
        return Err(WorktreeError::Git {
            args: args.join(" "),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Blob id of a file in the working tree, or `None` when it does not exist.
fn file_blob(root: &Path, relative: &str) -> Result<Option<String>, WorktreeError> {
    let path = root.join(relative);
    if !path.is_file() {
        return Ok(None);
    }
    let path_text = path.to_string_lossy().into_owned();
    let out = git(root, &["hash-object", "--", &path_text])?;
    Ok(Some(out.trim().to_owned()))
}

/// Blob id of a path at a commit, or `None` when the commit does not have it.
fn base_blob(root: &Path, base: &str, relative: &str) -> Result<Option<String>, WorktreeError> {
    let spec = format!("{base}:{relative}");
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["rev-parse", "--verify", "--quiet", &spec])
        .output()
        .map_err(|error| WorktreeError::Io(format!("cannot run git: {error}")))?;
    if output.status.success() {
        Ok(Some(
            String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        ))
    } else {
        Ok(None)
    }
}

/// Parses `git diff --name-status -z` output into `(status, path)` pairs.
fn parse_name_status(text: &str) -> Vec<(char, String)> {
    let mut parts = text.split('\0').filter(|part| !part.is_empty());
    let mut out = Vec::new();
    while let Some(status) = parts.next() {
        let Some(path) = parts.next() else { break };
        if let Some(code) = status.chars().next() {
            out.push((code, path.to_owned()));
        }
    }
    out
}

/// Creates a session: a new branch and worktree at the current `HEAD` commit.
///
/// # Errors
///
/// Returns an error for an invalid or already active id, a repository without commits, or a
/// failed git command.
pub fn create(root: &Path, id: &str) -> Result<SessionRecord, WorktreeError> {
    validate_session_id(id).map_err(WorktreeError::InvalidId)?;
    let mut sessions = load(root)?;
    if sessions
        .iter()
        .any(|s| s.id == id && s.state().is_ok_and(|st| st == SessionState::Active))
    {
        return Err(WorktreeError::AlreadyActive(id.to_owned()));
    }
    let base = git(root, &["rev-parse", "--verify", "HEAD"])
        .map_err(|_| WorktreeError::NoCommit)?
        .trim()
        .to_owned();
    let branch = branch_name(id);
    let path = worktree_path(root, id);
    if path.exists() {
        return Err(WorktreeError::Io(format!(
            "{} already exists; remove it first",
            path.display()
        )));
    }
    std::fs::create_dir_all(path.parent().unwrap_or(root))
        .map_err(|error| WorktreeError::Io(error.to_string()))?;
    let path_text = path.to_string_lossy().into_owned();
    git(root, &["worktree", "add", "-b", &branch, &path_text, &base])?;
    let record = SessionRecord {
        id: id.to_owned(),
        branch,
        base,
        state: SessionState::Active.label().to_owned(),
        created: now_secs(),
    };
    sessions.retain(|s| s.id != id);
    sessions.push(record.clone());
    save(root, &sessions)?;
    Ok(record)
}

/// Lists every recorded session. An active session whose folder is gone is marked `missing`.
///
/// # Errors
///
/// Returns the error from reading the session file.
pub fn list(root: &Path) -> Result<Vec<SessionStatus>, WorktreeError> {
    let mut out = Vec::new();
    for record in load(root)? {
        let missing =
            record.state()? == SessionState::Active && !worktree_path(root, &record.id).exists();
        out.push(SessionStatus { record, missing });
    }
    Ok(out)
}

fn find(sessions: &[SessionRecord], id: &str) -> Result<SessionRecord, WorktreeError> {
    sessions
        .iter()
        .find(|s| s.id == id)
        .cloned()
        .ok_or_else(|| WorktreeError::UnknownSession(id.to_owned()))
}

/// Lists the files a session changed compared with its starting commit. This covers both
/// committed and uncommitted changes, and files the session created.
///
/// # Errors
///
/// Returns an error for an unknown session or a failed git command.
pub fn changes(root: &Path, id: &str) -> Result<Vec<Change>, WorktreeError> {
    let record = find(&load(root)?, id)?;
    let wt = worktree_path(root, id);
    let mut paths: BTreeMap<String, ()> = BTreeMap::new();
    let diff = git(
        &wt,
        &["diff", "--name-status", "-z", "--no-renames", &record.base],
    )?;
    for (_, path) in parse_name_status(&diff) {
        paths.insert(path, ());
    }
    let untracked = git(&wt, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for path in untracked.split('\0').filter(|p| !p.is_empty()) {
        paths.insert(path.to_owned(), ());
    }
    let mut out = Vec::new();
    for path in paths.into_keys() {
        let session_blob = file_blob(&wt, &path)?;
        out.push(Change { path, session_blob });
    }
    Ok(out)
}

/// Integrates a session into the main checkout.
///
/// Each changed file is decided by [`decide`]: applied when the main checkout still matches the
/// starting commit, left alone when it already has the session's version, and kept in the
/// recovery folder as a conflict otherwise. The session becomes `integrated` only when no
/// conflict remains. Running it again is safe.
///
/// # Errors
///
/// Returns an error for an unknown or non-active session, or when a file operation fails.
pub fn integrate(root: &Path, id: &str) -> Result<IntegrationReport, WorktreeError> {
    let mut sessions = load(root)?;
    let record = find(&sessions, id)?;
    let state = transition(record.state()?, SessionEvent::Integrate)
        .map_err(|error| WorktreeError::State(error.to_string()))?;
    let wt = worktree_path(root, id);
    let recovery = recovery_dir(root, id);
    let io = |error: std::io::Error| WorktreeError::Io(error.to_string());
    let mut report = IntegrationReport {
        recovery_dir: recovery.clone(),
        ..IntegrationReport::default()
    };
    for change in changes(root, id)? {
        let base = base_blob(root, &record.base, &change.path)?;
        let main = file_blob(root, &change.path)?;
        let main_path = root.join(&change.path);
        let session_path = wt.join(&change.path);
        match decide(
            base.as_deref(),
            main.as_deref(),
            change.session_blob.as_deref(),
        ) {
            Decision::Unchanged => report.unchanged.push(change.path),
            Decision::Apply => {
                if change.session_blob.is_some() {
                    if let Some(parent) = main_path.parent() {
                        std::fs::create_dir_all(parent).map_err(io)?;
                    }
                    std::fs::copy(&session_path, &main_path).map_err(io)?;
                } else if main_path.is_file() {
                    std::fs::remove_file(&main_path).map_err(io)?;
                }
                report.applied.push(change.path);
            }
            Decision::Conflict => {
                let kept = recovery.join(&change.path);
                if let Some(parent) = kept.parent() {
                    std::fs::create_dir_all(parent).map_err(io)?;
                }
                if change.session_blob.is_some() {
                    std::fs::copy(&session_path, &kept).map_err(io)?;
                } else {
                    std::fs::write(recovery.join(format!("{}.deleted", change.path)), b"")
                        .map_err(io)?;
                }
                report.conflicts.push(change.path);
            }
        }
    }
    if report.conflicts.is_empty() {
        for s in &mut sessions {
            if s.id == id {
                s.state = state.label().to_owned();
            }
        }
        save(root, &sessions)?;
        report.integrated = true;
    }
    Ok(report)
}

/// Removes a session's worktree and branch and marks it `removed`.
///
/// A session that is still `active` has unintegrated changes, and one with uncommitted work in
/// its worktree has work that would be lost. Both are refused unless `force` is set.
///
/// # Errors
///
/// Returns [`WorktreeError::Unsafe`] when work would be lost without `force`, or the git
/// error from removing the worktree.
pub fn remove(root: &Path, id: &str, force: bool) -> Result<(), WorktreeError> {
    let mut sessions = load(root)?;
    let record = find(&sessions, id)?;
    let state = record.state()?;
    transition(state, SessionEvent::Remove)
        .map_err(|error| WorktreeError::State(error.to_string()))?;
    let wt = worktree_path(root, id);
    if !force {
        if state == SessionState::Active {
            return Err(WorktreeError::Unsafe {
                id: id.to_owned(),
                reason: "it has not been integrated",
            });
        }
        if wt.exists() && !git(&wt, &["status", "--porcelain"])?.trim().is_empty() {
            return Err(WorktreeError::Unsafe {
                id: id.to_owned(),
                reason: "its worktree has uncommitted changes",
            });
        }
    }
    if wt.exists() {
        let wt_text = wt.to_string_lossy().into_owned();
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&wt_text);
        git(root, &args)?;
    }
    // The branch can be removed once its files are integrated or the caller forced it.
    git(root, &["worktree", "prune"])?;
    let branch_exists = !git(root, &["branch", "--list", &record.branch])?
        .trim()
        .is_empty();
    if branch_exists {
        git(root, &["branch", "-D", &record.branch])?;
    }
    for s in &mut sessions {
        if s.id == id {
            s.state = SessionState::Removed.label().to_owned();
        }
    }
    save(root, &sessions)
}

/// Clears git's record of worktrees whose folders were deleted by hand. Returns the ids of the
/// active sessions that are now `missing`. Their state is kept so the operator can decide.
///
/// # Errors
///
/// Returns the error from `git worktree prune` or from reading the session file.
pub fn prune(root: &Path) -> Result<Vec<String>, WorktreeError> {
    git(root, &["worktree", "prune"])?;
    Ok(list(root)?
        .into_iter()
        .filter(|s| s.missing)
        .map(|s| s.record.id)
        .collect())
}

#[cfg(test)]
#[path = "worktree_test.rs"]
mod worktree_test;
