//! Checkpoints for chat turns, kept in a shadow git store under the Plaesy data folder.
//!
//! The store is one bare repository shared by every workspace. A chat session keeps its own stack of
//! checkpoints as a chain of commits under `refs/plaesy/<workspace>/sessions/<session>`. A checkpoint
//! holds the working tree as it was before a turn changed it. Undo restores the newest checkpoint and
//! removes it from the stack. The project's own `.git` is never touched.
//!
//! The agent-write ledger records the content hash of each file as the agent last wrote it. Undo uses
//! it to tell the agent's version from a user edit: a file the user changed is skipped unless forced.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest, Sha256};

/// Paths never stored in a checkpoint. Keeps secrets and generated output out of the shadow store.
const EXCLUDES: &str = "\
.git/
.plaesy/
.env
.env.*
node_modules/
dist/
build/
.venv/
venv/
__pycache__/
*.pyc
*.log
.DS_Store
";

/// Longest diff shown in one chat line before it is cut.
const DIFF_CHARS: usize = 12_000;

/// Retention of checkpoints, read from the `[checkpoints]` table of `config.toml`. Zero disables a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckpointPolicy {
    pub retention_days: u64,
    pub max_snapshots: usize,
}

impl Default for CheckpointPolicy {
    fn default() -> Self {
        Self {
            retention_days: 30,
            max_snapshots: 50,
        }
    }
}

/// What an undo did: files restored, and files skipped because the user edited them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Restore {
    pub restored: Vec<String>,
    pub skipped: Vec<String>,
}

/// The shadow store under the Plaesy data folder.
pub struct Shadow {
    git_dir: PathBuf,
}

impl Shadow {
    /// Opens the shadow store under `data_dir`, creating it on first use.
    ///
    /// # Errors
    ///
    /// The folder cannot be created, or git cannot initialise the store.
    pub fn open(data_dir: &Path) -> Result<Self, String> {
        let git_dir = data_dir.join("checkpoints").join("store");
        if !git_dir.join("HEAD").is_file() {
            fs::create_dir_all(&git_dir).map_err(|e| e.to_string())?;
            // No template: git would copy sample hooks, which fails when two chats open the same store at once.
            let output = Command::new("git")
                .args(["init", "--bare", "-q", "--template="])
                .arg(&git_dir)
                .output()
                .map_err(|e| format!("git tidak bisa dijalankan: {e}"))?;
            // Another chat may have created the store in the meantime; that is success too.
            if !output.status.success() && !git_dir.join("HEAD").is_file() {
                return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
            }
        }
        fs::create_dir_all(git_dir.join("info")).map_err(|e| e.to_string())?;
        // Rewritten only when it differs: two chats opening the same store at once would otherwise race on
        // the file, and git reading it meanwhile fails with "Permission denied" on Windows.
        let exclude = git_dir.join("info").join("exclude");
        if fs::read_to_string(&exclude).map_or(true, |text| text != EXCLUDES) {
            fs::write(&exclude, EXCLUDES).map_err(|e| e.to_string())?;
        }
        Ok(Self { git_dir })
    }

    /// Records the workspace as it is now, unless it matches the newest checkpoint of `session`.
    /// Returns the new checkpoint's commit id, or `None` when nothing changed.
    ///
    /// # Errors
    ///
    /// git fails while reading the workspace or writing the store.
    pub fn record(
        &self,
        workspace: &Path,
        session: &str,
        label: &str,
    ) -> Result<Option<String>, String> {
        let tree = self.snapshot(workspace)?;
        let refname = session_ref(workspace, session);
        let parent = self.resolve(&refname);
        if let Some(head) = &parent {
            if self.tree_of(head)? == tree {
                return Ok(None);
            }
        }
        let commit = self.commit_tree(&tree, parent.as_deref(), label)?;
        self.update_ref(&refname, &commit)?;
        Ok(Some(commit))
    }

    /// Restores the workspace to the newest checkpoint of `session` and removes that checkpoint.
    ///
    /// Files the user edited after the agent last wrote them are skipped unless `force` is set. While
    /// anything is skipped the checkpoint stays on the stack, so a later forced undo still works. The
    /// state replaced by the undo is saved first as a pre-undo snapshot.
    ///
    /// # Errors
    ///
    /// No checkpoint exists for the session, or a file cannot be read or written.
    pub fn undo(&self, workspace: &Path, session: &str, force: bool) -> Result<Restore, String> {
        self.undo_paths(workspace, session, None, force, None)
    }

    /// Restores one file to its state in the newest checkpoint. The checkpoint stays on the stack.
    ///
    /// # Errors
    ///
    /// The same as [`Shadow::undo`].
    pub fn undo_file(
        &self,
        workspace: &Path,
        session: &str,
        path: &str,
        force: bool,
    ) -> Result<Restore, String> {
        let path = path.trim().trim_start_matches("./").replace('\\', "/");
        self.undo_paths(workspace, session, Some(&path), force, None)
    }

    fn undo_paths(
        &self,
        workspace: &Path,
        session: &str,
        only: Option<&str>,
        force: bool,
        at: Option<&str>,
    ) -> Result<Restore, String> {
        let refname = session_ref(workspace, session);
        let top = self
            .resolve(&refname)
            .ok_or_else(|| "tidak ada checkpoint untuk sesi ini".to_owned())?;
        // `at` must be a checkpoint of this stack: the undo then returns to it and drops it with every newer one.
        let head = match at {
            Some(commit) => {
                let chain = self.run_text(&["rev-list", &top])?;
                if !chain.lines().any(|line| line == commit) {
                    return Err("checkpoint tidak ditemukan".to_owned());
                }
                commit.to_owned()
            }
            None => top,
        };
        let target = self.tree_of(&head)?;
        let current = self.snapshot(workspace)?;
        if current != target {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_millis());
            let commit = self.commit_tree(&current, None, "pre-undo")?;
            self.update_ref(
                &format!("refs/plaesy/{}/pre-undo/{stamp}", workspace_key(workspace)),
                &commit,
            )?;
        }

        let mut ledger = self.load_ledger(workspace)?;
        let mut report = Restore::default();
        for (status, path) in self.changed_paths(&current, &target)? {
            if only.is_some_and(|wanted| wanted != path) {
                continue;
            }
            let abs = workspace.join(&path);
            let on_disk = self.disk_oid(&abs)?;
            // A file edited after the agent's last write belongs to the user.
            let user_owned = on_disk
                .as_ref()
                .is_some_and(|oid| ledger.get(&path) != Some(oid));
            if user_owned && !force {
                report.skipped.push(path);
                continue;
            }
            if status == 'D' {
                if on_disk.is_some() {
                    fs::remove_file(&abs).map_err(|e| format!("{path}: {e}"))?;
                }
                ledger.remove(&path);
            } else {
                let bytes = self.show(&target, &path)?;
                if let Some(parent) = abs.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("{path}: {e}"))?;
                }
                fs::write(&abs, &bytes).map_err(|e| format!("{path}: {e}"))?;
                let oid = self.disk_oid(&abs)?.unwrap_or_default();
                ledger.insert(path.clone(), oid);
            }
            report.restored.push(path);
        }
        self.save_ledger(workspace, &ledger)?;

        // Only a whole-workspace undo removes the checkpoint, and only when nothing was left behind.
        if only.is_none() && (report.skipped.is_empty() || force) {
            match self.resolve(&format!("{head}^")) {
                Some(parent) => self.update_ref(&refname, &parent)?,
                None => self.run_text(&["update-ref", "-d", &refname]).map(|_| ())?,
            }
        }
        Ok(report)
    }

    /// Records the state before a turn and returns the commit that represents it. When the workspace
    /// already matches the newest checkpoint, that checkpoint is returned instead.
    ///
    /// # Errors
    ///
    /// git fails while reading the workspace or writing the store.
    pub fn mark(&self, workspace: &Path, session: &str, label: &str) -> Result<String, String> {
        match self.record(workspace, session, label)? {
            Some(commit) => Ok(commit),
            None => self
                .resolve(&session_ref(workspace, session))
                .ok_or_else(|| "checkpoint tidak bisa dibuat".to_owned()),
        }
    }

    /// Files that differ from the newest checkpoint of `session`, as `(status, path)`. Empty when the
    /// session has no checkpoint yet.
    ///
    /// # Errors
    ///
    /// git fails while reading the workspace.
    pub fn changed_since(
        &self,
        workspace: &Path,
        session: &str,
    ) -> Result<Vec<(char, String)>, String> {
        let Some(head) = self.resolve(&session_ref(workspace, session)) else {
            return Ok(Vec::new());
        };
        let base = self.tree_of(&head)?;
        let current = self.snapshot(workspace)?;
        self.changed_paths(&base, &current)
    }

    /// Returns the workspace to checkpoint `commit` of `session`, dropping it and every newer one. Files
    /// the user edited since are skipped and reported in the result; the checkpoint then stays.
    ///
    /// # Errors
    ///
    /// `commit` is not a checkpoint of this session, or a file cannot be written.
    pub fn restore_to(
        &self,
        workspace: &Path,
        session: &str,
        commit: &str,
    ) -> Result<Restore, String> {
        self.undo_paths(workspace, session, None, false, Some(commit))
    }

    /// Marks every file that differs from the newest checkpoint of `session` as written by the agent.
    /// Call it after a turn that may have written files, including through `terminal`, so undo can
    /// restore them. Returns how many paths changed.
    ///
    /// # Errors
    ///
    /// git or the ledger fails.
    pub fn settle(&self, workspace: &Path, session: &str) -> Result<usize, String> {
        let Some(head) = self.resolve(&session_ref(workspace, session)) else {
            return Ok(0);
        };
        let base = self.tree_of(&head)?;
        let current = self.snapshot(workspace)?;
        let changes = self.changed_paths(&base, &current)?;
        let mut ledger = self.load_ledger(workspace)?;
        for (status, path) in &changes {
            if *status == 'D' {
                ledger.remove(path);
            } else if let Some(oid) = self.disk_oid(&workspace.join(path))? {
                ledger.insert(path.clone(), oid);
            }
        }
        self.save_ledger(workspace, &ledger)?;
        Ok(changes.len())
    }

    /// The change between the newest checkpoint of `session` and the workspace now, as a patch.
    ///
    /// # Errors
    ///
    /// No checkpoint exists for the session, or git fails.
    pub fn diff(&self, workspace: &Path, session: &str) -> Result<String, String> {
        let head = self
            .resolve(&session_ref(workspace, session))
            .ok_or_else(|| "tidak ada checkpoint untuk sesi ini".to_owned())?;
        let target = self.tree_of(&head)?;
        let current = self.snapshot(workspace)?;
        let patch = self.run_text(&["diff-tree", "-r", "-p", "--no-color", &target, &current])?;
        if patch.is_empty() {
            return Ok("tidak ada perubahan sejak checkpoint".to_owned());
        }
        if patch.chars().count() > DIFF_CHARS {
            let cut: String = patch.chars().take(DIFF_CHARS).collect();
            return Ok(format!("{cut}\n… (dipotong)"));
        }
        Ok(patch)
    }

    /// Records that the agent just wrote `path`. [`Shadow::settle`] covers every change of a turn, so
    /// this is only needed for a write outside a turn.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read or written.
    pub fn note_write(&self, workspace: &Path, path: &str) -> Result<(), String> {
        let mut ledger = self.load_ledger(workspace)?;
        if let Some(oid) = self.disk_oid(&workspace.join(path))? {
            ledger.insert(path.to_owned(), oid);
        }
        self.save_ledger(workspace, &ledger)
    }

    /// Applies retention to one session's stack. Checkpoints beyond the newest `max` (0 keeps all) and
    /// older than `days` (0 keeps all) are dropped. The newest checkpoint is always kept. The kept
    /// checkpoints are rewritten with their original dates, so their age is not reset. Pre-undo
    /// snapshots older than `days` are removed too. `now` is seconds since the Unix epoch.
    /// Returns how many checkpoints were dropped.
    ///
    /// # Errors
    ///
    /// git fails while reading or rewriting the stack.
    pub fn prune(
        &self,
        workspace: &Path,
        session: &str,
        days: u64,
        max: usize,
        now: u64,
    ) -> Result<usize, String> {
        let refname = session_ref(workspace, session);
        let Some(head) = self.resolve(&refname) else {
            return Ok(0);
        };
        // Newest first, one commit per line.
        let chain: Vec<String> = self
            .run_text(&["rev-list", &head])?
            .lines()
            .map(str::to_owned)
            .collect();
        let cutoff = (days > 0).then(|| now.saturating_sub(days.saturating_mul(86_400)));
        let mut keep = if max > 0 {
            chain.len().min(max)
        } else {
            chain.len()
        };
        if let Some(cut) = cutoff {
            let mut within = 0;
            for commit in &chain {
                if self.commit_time(commit)? < cut {
                    break;
                }
                within += 1;
            }
            keep = keep.min(within);
        }
        let keep = keep.max(1).min(chain.len());
        let dropped = chain.len() - keep;
        if dropped > 0 {
            // Rewrite the kept part oldest first; the oldest kept checkpoint loses its parent.
            let mut parent: Option<String> = None;
            for commit in chain[..keep].iter().rev() {
                let tree = self.tree_of(commit)?;
                let time = self.commit_time(commit)?;
                let message = self.run_text(&["log", "-1", "--format=%B", commit])?;
                let dates = [
                    ("GIT_AUTHOR_DATE", format!("{time} +0000")),
                    ("GIT_COMMITTER_DATE", format!("{time} +0000")),
                ];
                let mut args: Vec<&str> = vec!["commit-tree", &tree, "-m", &message];
                if let Some(parent) = &parent {
                    args.extend(["-p", parent.as_str()]);
                }
                parent = Some(text(&run_env(&self.git_dir, None, None, &args, &dates)?));
            }
            if let Some(newest) = parent {
                self.update_ref(&refname, &newest)?;
            }
        }
        if let Some(cut) = cutoff {
            let prefix = format!("refs/plaesy/{}/pre-undo", workspace_key(workspace));
            for name in self
                .run_text(&["for-each-ref", "--format=%(refname)", &prefix])?
                .lines()
            {
                let stamp_ms = name.rsplit('/').next().and_then(|s| s.parse::<u64>().ok());
                if stamp_ms.is_some_and(|ms| ms / 1000 < cut) {
                    self.run_text(&["update-ref", "-d", name])?;
                }
            }
        }
        Ok(dropped)
    }

    /// Applies `policy` to every session stack of `workspace`. Returns how many checkpoints were dropped.
    ///
    /// # Errors
    ///
    /// git fails while listing or rewriting a stack.
    pub fn prune_all(
        &self,
        workspace: &Path,
        policy: &CheckpointPolicy,
        now: u64,
    ) -> Result<usize, String> {
        let prefix = format!("refs/plaesy/{}/sessions/", workspace_key(workspace));
        let mut dropped = 0;
        for name in self
            .run_text(&["for-each-ref", "--format=%(refname)", &prefix])?
            .lines()
        {
            let Some(session) = name.strip_prefix(&prefix) else {
                continue;
            };
            dropped += self.prune(
                workspace,
                session,
                policy.retention_days,
                policy.max_snapshots,
                now,
            )?;
        }
        Ok(dropped)
    }

    /// Every session of `workspace` with its number of checkpoints, sorted by name.
    ///
    /// # Errors
    ///
    /// git fails while listing the stacks.
    pub fn sessions(&self, workspace: &Path) -> Result<Vec<(String, usize)>, String> {
        let prefix = format!("refs/plaesy/{}/sessions/", workspace_key(workspace));
        let mut out = Vec::new();
        for name in self
            .run_text(&["for-each-ref", "--format=%(refname)", &prefix])?
            .lines()
        {
            let Some(session) = name.strip_prefix(&prefix) else {
                continue;
            };
            let count = self
                .run_text(&["rev-list", "--count", name])?
                .parse::<usize>()
                .unwrap_or(0);
            out.push((session.to_owned(), count));
        }
        Ok(out)
    }

    /// Deletes the checkpoints of one session, or of every session when `session` is `None`. With no
    /// session it also deletes the pre-undo snapshots and the agent-write ledger of `workspace`.
    /// Returns how many session stacks were deleted. Files in the workspace are not touched.
    ///
    /// # Errors
    ///
    /// git fails while deleting a reference.
    pub fn clear(&self, workspace: &Path, session: Option<&str>) -> Result<usize, String> {
        let key = workspace_key(workspace);
        let stacks: Vec<String> = match session {
            Some(name) => vec![session_ref(workspace, name)],
            None => self
                .sessions(workspace)?
                .into_iter()
                .map(|(name, _)| session_ref(workspace, &name))
                .collect(),
        };
        for name in &stacks {
            self.run_text(&["update-ref", "-d", name])?;
        }
        if session.is_none() {
            let prefix = format!("refs/plaesy/{key}/pre-undo");
            for name in self
                .run_text(&["for-each-ref", "--format=%(refname)", &prefix])?
                .lines()
            {
                self.run_text(&["update-ref", "-d", name])?;
            }
            let ledger = self.ledger_path(workspace);
            if ledger.is_file() {
                fs::remove_file(&ledger).map_err(|e| e.to_string())?;
            }
        }
        Ok(stacks.len())
    }

    /// Moves the checkpoint stack of session `from` to session `to`, keeping its commits. This gives a
    /// session its saved id the first time it is saved. Returns `false` when `from` has no checkpoints.
    ///
    /// # Errors
    ///
    /// `to` already has checkpoints, or git fails.
    pub fn rename_session(&self, workspace: &Path, from: &str, to: &str) -> Result<bool, String> {
        let old = session_ref(workspace, from);
        let Some(head) = self.resolve(&old) else {
            return Ok(false);
        };
        let new = session_ref(workspace, to);
        if self.resolve(&new).is_some() {
            return Err("sesi tujuan sudah punya checkpoint".to_owned());
        }
        self.update_ref(&new, &head)?;
        self.run_text(&["update-ref", "-d", &old])?;
        Ok(true)
    }

    /// Committer time of a commit, in seconds since the Unix epoch.
    fn commit_time(&self, commit: &str) -> Result<u64, String> {
        self.run_text(&["log", "-1", "--format=%ct", commit])?
            .parse::<u64>()
            .map_err(|e| e.to_string())
    }

    /// Stages the whole workspace in a private index and returns the tree id.
    fn snapshot(&self, workspace: &Path) -> Result<String, String> {
        let index = self.git_dir.join("indexes").join(workspace_key(workspace));
        if let Some(parent) = index.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        run(
            &self.git_dir,
            Some(workspace),
            Some(&index),
            &["add", "-A", "--", "."],
        )?;
        Ok(text(&run(
            &self.git_dir,
            Some(workspace),
            Some(&index),
            &["write-tree"],
        )?))
    }

    fn commit_tree(&self, tree: &str, parent: Option<&str>, label: &str) -> Result<String, String> {
        let mut args = vec!["commit-tree", tree, "-m", label];
        if let Some(parent) = parent {
            args.extend(["-p", parent]);
        }
        self.run_text(&args)
    }

    fn update_ref(&self, name: &str, commit: &str) -> Result<(), String> {
        self.run_text(&["update-ref", name, commit]).map(|_| ())
    }

    fn resolve(&self, name: &str) -> Option<String> {
        self.run_text(&["rev-parse", "-q", "--verify", name])
            .ok()
            .filter(|s| !s.is_empty())
    }

    fn tree_of(&self, commit: &str) -> Result<String, String> {
        self.run_text(&["rev-parse", &format!("{commit}^{{tree}}")])
    }

    /// Files that differ between two trees, as `(status, path)` with status `A`, `M`, or `D`. The
    /// status describes going from `from` to `to`.
    fn changed_paths(&self, from: &str, to: &str) -> Result<Vec<(char, String)>, String> {
        let out = run(
            &self.git_dir,
            None,
            None,
            &["diff-tree", "-r", "-z", "--name-status", from, to],
        )?;
        let fields: Vec<String> = out
            .split(|byte| *byte == 0)
            .filter(|field| !field.is_empty())
            .map(|field| String::from_utf8_lossy(field).into_owned())
            .collect();
        Ok(fields
            .chunks(2)
            .filter(|pair| pair.len() == 2)
            .filter_map(|pair| {
                let status = pair[0].chars().next()?;
                matches!(status, 'A' | 'M' | 'D').then(|| (status, pair[1].clone()))
            })
            .collect())
    }

    fn show(&self, tree: &str, path: &str) -> Result<Vec<u8>, String> {
        run(
            &self.git_dir,
            None,
            None,
            &["show", &format!("{tree}:{path}")],
        )
    }

    fn disk_oid(&self, abs: &Path) -> Result<Option<String>, String> {
        if !abs.is_file() {
            return Ok(None);
        }
        let path = abs.to_string_lossy().into_owned();
        self.run_text(&["hash-object", &path]).map(Some)
    }

    fn run_text(&self, args: &[&str]) -> Result<String, String> {
        run(&self.git_dir, None, None, args).map(|bytes| text(&bytes))
    }

    fn ledger_path(&self, workspace: &Path) -> PathBuf {
        self.git_dir
            .join("ledger")
            .join(format!("{}.json", workspace_key(workspace)))
    }

    fn load_ledger(&self, workspace: &Path) -> Result<BTreeMap<String, String>, String> {
        let path = self.ledger_path(workspace);
        if !path.is_file() {
            return Ok(BTreeMap::new());
        }
        let bytes = fs::read(&path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    fn save_ledger(
        &self,
        workspace: &Path,
        ledger: &BTreeMap<String, String>,
    ) -> Result<(), String> {
        let path = self.ledger_path(workspace);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let bytes = serde_json::to_vec(ledger).map_err(|e| e.to_string())?;
        fs::write(&path, bytes).map_err(|e| e.to_string())
    }
}

/// One line for the chat: what was restored, and which files were left alone and why.
#[must_use]
pub fn summary(report: &Restore) -> String {
    if report.restored.is_empty() && report.skipped.is_empty() {
        return "tidak ada file yang berubah sejak checkpoint".to_owned();
    }
    let mut parts = Vec::new();
    if !report.restored.is_empty() {
        parts.push(format!("dikembalikan: {}", report.restored.join(", ")));
    }
    if !report.skipped.is_empty() {
        parts.push(format!(
            "dilewati karena diedit setelah ditulis agen: {}. Pakai /undo --force untuk menimpanya.",
            report.skipped.join(", ")
        ));
    }
    parts.join("\n")
}

/// Runs git against the shadow store. `work` and `index` are set only for snapshots.
fn run(
    git_dir: &Path,
    work: Option<&Path>,
    index: Option<&Path>,
    args: &[&str],
) -> Result<Vec<u8>, String> {
    run_env(git_dir, work, index, args, &[])
}

/// [`run`] with extra environment variables, used to keep commit dates when a chain is rewritten.
fn run_env(
    git_dir: &Path,
    work: Option<&Path>,
    index: Option<&Path>,
    args: &[&str],
    env: &[(&str, String)],
) -> Result<Vec<u8>, String> {
    let mut command = Command::new("git");
    command
        .args([
            "-c",
            "core.autocrlf=false",
            "-c",
            "core.safecrlf=false",
            "-c",
            "core.longpaths=true",
        ])
        .arg("--git-dir")
        .arg(git_dir)
        .env("GIT_AUTHOR_NAME", "plaesy")
        .env("GIT_AUTHOR_EMAIL", "checkpoint@plaesy.local")
        .env("GIT_COMMITTER_NAME", "plaesy")
        .env("GIT_COMMITTER_EMAIL", "checkpoint@plaesy.local");
    for (key, value) in env {
        command.env(key, value);
    }
    if let Some(work) = work {
        command.arg("--work-tree").arg(work);
    }
    if let Some(index) = index {
        command.env("GIT_INDEX_FILE", index);
    }
    command.args(args);
    let output = command
        .output()
        .map_err(|e| format!("git tidak bisa dijalankan: {e}"))?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim().to_owned()
}

/// A short, stable name for a workspace, so several workspaces share one store without collisions.
fn workspace_key(workspace: &Path) -> String {
    let canonical = fs::canonicalize(workspace).unwrap_or_else(|_| workspace.to_path_buf());
    let digest = Sha256::digest(canonical.to_string_lossy().as_bytes());
    digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn session_ref(workspace: &Path, session: &str) -> String {
    let safe: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let safe = if safe.is_empty() {
        "default".to_owned()
    } else {
        safe
    };
    format!("refs/plaesy/{}/sessions/{safe}", workspace_key(workspace))
}

#[cfg(test)]
#[path = "chat_checkpoint_test.rs"]
mod chat_checkpoint_test;
