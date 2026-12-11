//! Bounded native process adapter (spec R4, R9; best-practice default for the native runtime).
//!
//! Runs one allowlisted program per task with:
//! - a fixed working directory and a cleared environment (only a short allowlist is copied),
//! - no stdin, and stdout and stderr capped at `max_output_bytes`,
//! - a wall-clock timeout and cooperative cancellation, both of which kill the process,
//! - external effects off unless the deployment enables them.
//!
//! This is a host process with host permissions. Container or VM isolation is still
//! required before real tools run. The adapter is the bounded boundary, not a sandbox.

use super::tree::{self, ProcessTree};
use crate::adapter::{CancelFlag, ExecutionAdapter, OperationIdentity, Outcome};
use plaesy_domain_workflow::task_run::ReconciliationOutcome;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// Environment variables copied from the parent process. Everything else is cleared.
pub const ENV_ALLOWLIST: &[&str] = &["PATH", "SYSTEMROOT", "TEMP", "TMP"];

/// What a bounded run produced. `exit_code` is `None` when the process ended without one,
/// and a run that was stopped by its deadline or by cancel has no exit code to report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Captured {
    /// Exit code of the direct child, when it has one.
    pub exit_code: Option<i32>,
    /// True when the child exited with status 0.
    pub success: bool,
    /// Standard output, capped at the run's output limit.
    pub stdout: Vec<u8>,
    /// True when the deadline passed before the run finished.
    pub timed_out: bool,
    /// True when cancel was requested before the run finished.
    pub cancelled: bool,
}

impl Captured {
    fn stopped(timed_out: bool, cancelled: bool) -> Self {
        Self {
            exit_code: None,
            success: false,
            stdout: Vec::new(),
            timed_out,
            cancelled,
        }
    }

    /// Maps the captured run to the adapter outcome.
    #[must_use]
    pub fn into_outcome(self) -> Outcome {
        if self.cancelled {
            return Outcome::Cancelled;
        }
        if self.timed_out {
            return Outcome::TimedOut;
        }
        if self.success {
            return Outcome::Succeeded {
                evidence: format!(
                    "exit=0 stdout_sha256={}",
                    hex(&Sha256::digest(&self.stdout))
                ),
            };
        }
        Outcome::Failed {
            reason: format!("exit_code={}", self.exit_code.unwrap_or(-1)),
        }
    }
}

/// Runs one allowlisted program as a bounded child process.
#[derive(Debug, Clone)]
pub struct NativeProcessAdapter {
    program: PathBuf,
    args: Vec<String>,
    work_dir: PathBuf,
    timeout: Duration,
    max_output_bytes: usize,
    allowlist: Vec<PathBuf>,
    external_effects_enabled: bool,
}

impl NativeProcessAdapter {
    /// Creates an adapter for `program`. External effects are off until enabled.
    #[must_use]
    pub fn new(
        program: impl Into<PathBuf>,
        args: Vec<String>,
        work_dir: impl Into<PathBuf>,
        timeout: Duration,
        allowlist: Vec<PathBuf>,
    ) -> Self {
        Self {
            program: program.into(),
            args,
            work_dir: work_dir.into(),
            timeout,
            max_output_bytes: 64 * 1024,
            allowlist,
            external_effects_enabled: false,
        }
    }

    /// Turns external effects on or off for this deployment.
    #[must_use]
    pub fn with_external_effects(mut self, enabled: bool) -> Self {
        self.external_effects_enabled = enabled;
        self
    }

    /// Sets the per-stream output cap in bytes.
    #[must_use]
    pub fn with_max_output_bytes(mut self, max: usize) -> Self {
        self.max_output_bytes = max;
        self
    }

    /// Runs the program under the same gates as [`ExecutionAdapter::execute`] and returns the
    /// exit code and captured stdout, so a caller can compare the output.
    ///
    /// # Errors
    ///
    /// Returns the refusal reason (`external_effects_disabled`, `program_not_allowed`) or a
    /// spawn, process-tree, or wait failure. Nothing is started when the error is a refusal.
    pub fn run_captured(&self, cancel: &CancelFlag) -> Result<Captured, String> {
        if cancel.is_cancelled() {
            return Ok(Captured::stopped(false, true));
        }
        if !self.external_effects_enabled {
            return Err("external_effects_disabled".to_owned());
        }
        if !is_allowed(&self.allowlist, &self.program) {
            return Err("program_not_allowed".to_owned());
        }

        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .current_dir(&self.work_dir)
            .env_clear();
        for name in ENV_ALLOWLIST {
            if let Ok(value) = std::env::var(name) {
                command.env(name, value);
            }
        }
        run_bounded_captured(command, self.timeout, cancel, self.max_output_bytes)
    }
}

fn read_capped(reader: Option<impl Read>, cap: usize) -> Vec<u8> {
    let mut kept = Vec::new();
    let Some(mut reader) = reader else {
        return kept;
    };
    let mut chunk = [0u8; 4096];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => {
                let room = cap.saturating_sub(kept.len());
                kept.extend_from_slice(&chunk[..read.min(room)]);
            }
        }
    }
    kept
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn is_allowed(allowlist: &[PathBuf], program: &Path) -> bool {
    allowlist.iter().any(|allowed| allowed == program)
}

impl ExecutionAdapter for NativeProcessAdapter {
    fn name(&self) -> &str {
        "native-process"
    }

    fn execute(&mut self, _task_id: &str, cancel: &CancelFlag) -> Outcome {
        match self.run_captured(cancel) {
            Ok(captured) => captured.into_outcome(),
            Err(reason) => Outcome::Failed { reason },
        }
    }

    fn reconcile(&mut self, _operation: &OperationIdentity) -> ReconciliationOutcome {
        ReconciliationOutcome::Unresolved {
            reason: "native-process: provider operation record unavailable".to_owned(),
        }
    }
}

/// Spawns a prepared `command` and runs it under the bounded policy: stdin is null, and
/// stdout and stderr are capped at `cap` bytes each. The run owns the whole process tree.
/// It ends when the direct child has exited and both output streams have closed.
/// It is stopped, and the tree is killed, when `timeout` passes or `cancel` is set.
/// A run whose pipes are still open at the deadline is `TimedOut`, even if the direct child
/// has already exited. Output is not waited for past the deadline, so a grandchild that
/// holds the pipes cannot delay the return. Shared with the containerized adapter so both
/// kill and collect the same way.
pub(super) fn run_bounded(
    command: Command,
    timeout: Duration,
    cancel: &CancelFlag,
    cap: usize,
) -> Outcome {
    match run_bounded_captured(command, timeout, cancel, cap) {
        Ok(captured) => captured.into_outcome(),
        Err(reason) => Outcome::Failed { reason },
    }
}

/// The same bounded run as [`run_bounded`], returning the captured result instead of an
/// outcome.
///
/// # Errors
///
/// Returns a spawn, process-tree, or wait failure as the reason. A stopped run is `Ok`.
pub(super) fn run_bounded_captured(
    mut command: Command,
    timeout: Duration,
    cancel: &CancelFlag,
    cap: usize,
) -> Result<Captured, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    tree::configure(&mut command);
    let mut child = command
        .spawn()
        .map_err(|error| format!("spawn_failed: {error}"))?;
    let process_tree = match ProcessTree::attach(&mut child) {
        Ok(process_tree) => process_tree,
        Err(error) => return Err(format!("tree_failed: {error}")),
    };

    let (stdout_tx, stdout_rx) = mpsc::channel();
    let (stderr_tx, stderr_rx) = mpsc::channel();
    let stdout_reader = child.stdout.take();
    let stderr_reader = child.stderr.take();
    // The readers are never joined. A process that escaped the tree can keep a pipe open,
    // so their threads may outlive the run. Their results are read only through the channels.
    thread::spawn(move || {
        let _ = stdout_tx.send(read_capped(stdout_reader, cap));
    });
    thread::spawn(move || {
        let _ = stderr_tx.send(read_capped(stderr_reader, cap));
    });

    let deadline = Instant::now() + timeout;
    let mut exit = None;
    let mut stdout = None;
    let mut stderr_done = false;
    loop {
        if exit.is_none() {
            match child.try_wait() {
                Ok(Some(status)) => exit = Some(status),
                Ok(None) => {}
                Err(_) => {
                    process_tree.kill(&mut child);
                    return Err("wait_failed".to_owned());
                }
            }
        }
        if stdout.is_none() {
            stdout = ready(&stdout_rx);
        }
        if !stderr_done {
            stderr_done = ready(&stderr_rx).is_some();
        }
        if exit.is_some() && stdout.is_some() && stderr_done {
            break;
        }
        if cancel.is_cancelled() {
            process_tree.kill(&mut child);
            return Ok(Captured::stopped(false, true));
        }
        if Instant::now() >= deadline {
            process_tree.kill(&mut child);
            return Ok(Captured::stopped(true, false));
        }
        thread::sleep(Duration::from_millis(5));
    }

    let stdout = stdout.unwrap_or_default();
    match exit {
        Some(status) => Ok(Captured {
            exit_code: status.code(),
            success: status.success(),
            stdout,
            timed_out: false,
            cancelled: false,
        }),
        None => Err("wait_failed".to_owned()),
    }
}

/// Returns the bytes a reader has sent, or `None` while it is still reading. A reader that
/// ended without sending counts as empty.
fn ready(receiver: &mpsc::Receiver<Vec<u8>>) -> Option<Vec<u8>> {
    match receiver.try_recv() {
        Ok(bytes) => Some(bytes),
        Err(TryRecvError::Empty) => None,
        Err(TryRecvError::Disconnected) => Some(Vec::new()),
    }
}

#[cfg(test)]
#[path = "native_test.rs"]
mod native_test;
