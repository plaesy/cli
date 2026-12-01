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

use crate::adapter::{CancelFlag, ExecutionAdapter, Outcome};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// Environment variables copied from the parent process. Everything else is cleared.
const ENV_ALLOWLIST: &[&str] = &["PATH", "SYSTEMROOT", "TEMP", "TMP"];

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
        if cancel.is_cancelled() {
            return Outcome::Cancelled;
        }
        if !self.external_effects_enabled {
            return Outcome::Failed {
                reason: "external_effects_disabled".to_owned(),
            };
        }
        if !is_allowed(&self.allowlist, &self.program) {
            return Outcome::Failed {
                reason: "program_not_allowed".to_owned(),
            };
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
        run_bounded(command, self.timeout, cancel, self.max_output_bytes)
    }
}

/// Spawns a prepared `command` and runs it under the bounded policy: stdin is null,
/// stdout and stderr are capped at `cap` bytes each, and the child is killed when
/// `timeout` passes or `cancel` is set. A kill returns without waiting for output, so a
/// grandchild that holds the pipes cannot delay it. Shared with the containerized adapter
/// so both kill and collect the same way.
pub(super) fn run_bounded(
    mut command: Command,
    timeout: Duration,
    cancel: &CancelFlag,
    cap: usize,
) -> Outcome {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return Outcome::Failed {
                reason: format!("spawn_failed: {error}"),
            };
        }
    };

    let stdout_reader = child.stdout.take();
    let stderr_reader = child.stderr.take();
    let stdout_thread = thread::spawn(move || read_capped(stdout_reader, cap));
    let stderr_thread = thread::spawn(move || read_capped(stderr_reader, cap));

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        let cancelled = cancel.is_cancelled();
        if cancelled || Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            // Do not join the readers here. A grandchild that inherited the pipes keeps them
            // open, so a join would block past the timeout. The reader threads end on their own
            // once the pipes close, and their output is discarded.
            return if cancelled {
                Outcome::Cancelled
            } else {
                Outcome::TimedOut
            };
        }
        thread::sleep(Duration::from_millis(5));
    };

    let stdout = stdout_thread.join().unwrap_or_default();
    let _ = stderr_thread.join();
    match status {
        Some(status) if status.success() => Outcome::Succeeded {
            evidence: format!("exit=0 stdout_sha256={}", hex(&Sha256::digest(&stdout))),
        },
        Some(status) => Outcome::Failed {
            reason: format!("exit_code={}", status.code().unwrap_or(-1)),
        },
        None => Outcome::Failed {
            reason: "wait_failed".to_owned(),
        },
    }
}

#[cfg(test)]
#[path = "native_test.rs"]
mod native_test;
