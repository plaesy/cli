use super::*;

fn cargo() -> PathBuf {
    PathBuf::from(env!("CARGO"))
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
