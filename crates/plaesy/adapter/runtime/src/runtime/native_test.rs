use super::*;

fn cargo() -> PathBuf {
    PathBuf::from(env!("CARGO"))
}

#[test]
fn bounded_runtime_native_reconciliation_never_infers_success() {
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = NativeProcessAdapter::new(
        cargo(),
        vec!["--version".into()],
        dir.path(),
        Duration::from_secs(60),
        vec![cargo()],
    );
    let operation = OperationIdentity::new("project-1", "run-1", 1, "request-1").unwrap();
    assert!(matches!(
        adapter.reconcile(&operation),
        ReconciliationOutcome::Unresolved { .. }
    ));
}
#[test]
fn bounded_runtime_native_allowed_program_reports_evidence() {
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = NativeProcessAdapter::new(
        cargo(),
        vec!["--version".into()],
        dir.path(),
        Duration::from_secs(60),
        vec![cargo()],
    )
    .with_external_effects(true);
    match adapter.execute("task-1", &CancelFlag::new()) {
        Outcome::Succeeded { evidence } => {
            assert!(evidence.starts_with("exit=0 stdout_sha256="))
        }
        other => panic!("expected success, got {other:?}"),
    }
}

/// A shell that runs `sleep` in the background. The sleep inherits stdout and stderr, so
/// killing the shell leaves a grandchild holding the pipes open.
#[cfg(unix)]
fn grandchild_holding_pipes() -> (PathBuf, Vec<String>) {
    (
        PathBuf::from("sh"),
        vec!["-c".into(), "sleep 30 & wait".into()],
    )
}

#[cfg(windows)]
fn grandchild_holding_pipes() -> (PathBuf, Vec<String>) {
    let system_root = std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".into());
    (
        PathBuf::from(system_root).join("System32").join("cmd.exe"),
        vec!["/C".into(), "ping -n 30 127.0.0.1".into()],
    )
}

#[test]
fn bounded_runtime_native_timeout_returns_when_grandchild_holds_stdout() {
    let (program, args) = grandchild_holding_pipes();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut command = Command::new(program);
        command.args(args);
        let outcome = run_bounded(
            command,
            Duration::from_millis(300),
            &CancelFlag::new(),
            64 * 1024,
        );
        let _ = done_tx.send(outcome);
    });
    // The guard turns a hang into a failure. Without it the test would never finish.
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("run_bounded must return near its timeout, not wait for the grandchild");
    assert_eq!(outcome, Outcome::TimedOut);
}

/// A child that exits at once but leaves a background process holding the pipes.
#[cfg(unix)]
fn background_grandchild_then_exit() -> (PathBuf, Vec<String>) {
    (PathBuf::from("sh"), vec!["-c".into(), "sleep 30 &".into()])
}

#[cfg(windows)]
fn background_grandchild_then_exit() -> (PathBuf, Vec<String>) {
    let system_root = std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".into());
    (
        PathBuf::from(system_root).join("System32").join("cmd.exe"),
        vec!["/C".into(), "start /B ping -n 30 127.0.0.1".into()],
    )
}

#[test]
fn bounded_runtime_native_pipes_open_at_deadline_is_timed_out() {
    let (program, args) = background_grandchild_then_exit();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut command = Command::new(program);
        command.args(args);
        let outcome = run_bounded(
            command,
            Duration::from_millis(300),
            &CancelFlag::new(),
            64 * 1024,
        );
        let _ = done_tx.send(outcome);
    });
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(20))
        .expect("run_bounded must return near its timeout");
    assert_eq!(outcome, Outcome::TimedOut);
}

#[test]
fn bounded_runtime_native_cancel_stops_run_with_grandchild_holding_pipes() {
    let (program, args) = grandchild_holding_pipes();
    let cancel = CancelFlag::new();
    let canceller = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        canceller.cancel();
    });
    let mut command = Command::new(program);
    command.args(args);
    let started = Instant::now();
    let outcome = run_bounded(command, Duration::from_secs(60), &cancel, 64 * 1024);
    assert_eq!(outcome, Outcome::Cancelled);
    assert!(
        started.elapsed() < Duration::from_secs(20),
        "cancel must return promptly, took {:?}",
        started.elapsed()
    );
}

/// A run's child that starts a grandchild. The grandchild writes its pid to `pid_file` and
/// sleeps. The child waits for it, so killing only the child leaves the grandchild running.
#[cfg(unix)]
fn grandchild_writing_pid(pid_file: &Path) -> (PathBuf, Vec<String>) {
    (
        PathBuf::from("sh"),
        vec![
            "-c".into(),
            format!("sleep 30 & echo $! > '{}'; wait", pid_file.display()),
        ],
    )
}

#[cfg(windows)]
fn grandchild_writing_pid(pid_file: &Path) -> (PathBuf, Vec<String>) {
    let system_root = std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".into());
    (
        PathBuf::from(system_root).join("System32").join("cmd.exe"),
        vec![
            "/C".into(),
            "powershell".into(),
            "-NoProfile".into(),
            "-Command".into(),
            format!(
                "Set-Content -LiteralPath '{}' -Value $PID; Start-Sleep -Seconds 30",
                pid_file.display()
            ),
        ],
    )
}

/// Waits for the grandchild to write its pid, then returns it.
fn wait_for_grandchild_pid(pid_file: &Path) -> u32 {
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(20) {
        if let Some(pid) = std::fs::read_to_string(pid_file)
            .ok()
            .and_then(|text| text.trim().parse().ok())
        {
            return pid;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("the grandchild never wrote its pid");
}

#[cfg(unix)]
fn process_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/NH"])
        .output()
        .is_ok_and(|output| String::from_utf8_lossy(&output.stdout).contains(&pid.to_string()))
}

fn assert_killed_within(pid: u32, limit: Duration) {
    let started = Instant::now();
    while started.elapsed() < limit {
        if !process_alive(pid) {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    panic!("grandchild {pid} is still running after the run stopped");
}

#[test]
fn bounded_runtime_native_timeout_kills_grandchild() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("grandchild.pid");
    let (program, args) = grandchild_writing_pid(&pid_file);
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut command = Command::new(program);
        command.args(args);
        let outcome = run_bounded(
            command,
            Duration::from_secs(15),
            &CancelFlag::new(),
            64 * 1024,
        );
        let _ = done_tx.send(outcome);
    });
    let pid = wait_for_grandchild_pid(&pid_file);
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("run_bounded must return at its timeout");
    assert_eq!(outcome, Outcome::TimedOut);
    // The grandchild sleeps 30 seconds, so it is still alive at the timeout. A check that
    // waited longer could pass only because it exited on its own.
    assert_killed_within(pid, Duration::from_secs(5));
}

#[test]
fn bounded_runtime_native_cancel_kills_grandchild() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("grandchild.pid");
    let (program, args) = grandchild_writing_pid(&pid_file);
    let cancel = CancelFlag::new();
    let run_cancel = cancel.clone();
    let (done_tx, done_rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut command = Command::new(program);
        command.args(args);
        let outcome = run_bounded(command, Duration::from_secs(60), &run_cancel, 64 * 1024);
        let _ = done_tx.send(outcome);
    });
    let pid = wait_for_grandchild_pid(&pid_file);
    cancel.cancel();
    let outcome = done_rx
        .recv_timeout(Duration::from_secs(30))
        .expect("run_bounded must return promptly after cancel");
    assert_eq!(outcome, Outcome::Cancelled);
    assert_killed_within(pid, Duration::from_secs(5));
}

#[test]
fn bounded_runtime_native_program_outside_allowlist_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = NativeProcessAdapter::new(
        cargo(),
        vec!["--version".into()],
        dir.path(),
        Duration::from_secs(60),
        Vec::new(),
    )
    .with_external_effects(true);
    assert_eq!(
        adapter.execute("task-1", &CancelFlag::new()),
        Outcome::Failed {
            reason: "program_not_allowed".into()
        }
    );
}

#[test]
fn bounded_runtime_native_disabled_by_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = NativeProcessAdapter::new(
        cargo(),
        vec!["--version".into()],
        dir.path(),
        Duration::from_secs(60),
        vec![cargo()],
    );
    assert_eq!(
        adapter.execute("task-1", &CancelFlag::new()),
        Outcome::Failed {
            reason: "external_effects_disabled".into()
        }
    );
}

#[test]
fn bounded_runtime_native_timeout_kills_process() {
    let dir = tempfile::tempdir().unwrap();
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut adapter = NativeProcessAdapter::new(
        cargo(),
        vec!["metadata".into(), "--format-version".into(), "1".into()],
        manifest_dir,
        Duration::from_millis(1),
        vec![cargo()],
    )
    .with_external_effects(true);
    let _ = dir;
    assert_eq!(
        adapter.execute("task-1", &CancelFlag::new()),
        Outcome::TimedOut
    );
}

#[test]
fn bounded_runtime_native_cancel_before_start_spawns_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let mut adapter = NativeProcessAdapter::new(
        cargo(),
        vec!["--version".into()],
        dir.path(),
        Duration::from_secs(60),
        vec![cargo()],
    )
    .with_external_effects(true);
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(adapter.execute("task-1", &cancel), Outcome::Cancelled);
}
