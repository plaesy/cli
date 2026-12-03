use super::*;
use std::path::Path;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

/// A child that starts a grandchild, which writes its own pid to `pid_file` and then sleeps.
/// The direct child waits for it, so killing only the direct child would leave it running.
#[cfg(unix)]
fn command_with_grandchild(pid_file: &Path) -> Command {
    let mut command = Command::new("sh");
    command.args([
        "-c",
        &format!("sleep 30 & echo $! > '{}'; wait", pid_file.display()),
    ]);
    command
}

#[cfg(windows)]
fn command_with_grandchild(pid_file: &Path) -> Command {
    let system_root = std::env::var("SYSTEMROOT").unwrap_or_else(|_| "C:\\Windows".into());
    let mut command = Command::new(
        std::path::PathBuf::from(system_root)
            .join("System32")
            .join("cmd.exe"),
    );
    command.args([
        "/C",
        "powershell",
        "-NoProfile",
        "-Command",
        &format!(
            "Set-Content -LiteralPath '{}' -Value $PID; Start-Sleep -Seconds 30",
            pid_file.display()
        ),
    ]);
    command
}

fn read_grandchild_pid(pid_file: &Path) -> Option<u32> {
    std::fs::read_to_string(pid_file).ok()?.trim().parse().ok()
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

fn wait_until(limit: Duration, mut condition: impl FnMut() -> bool) -> bool {
    let started = Instant::now();
    while started.elapsed() < limit {
        if condition() {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    condition()
}

#[test]
fn tree_kill_ends_grandchild_started_by_child() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("grandchild.pid");
    let mut command = command_with_grandchild(&pid_file);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    configure(&mut command);
    let mut child = command.spawn().unwrap();
    let tree = ProcessTree::attach(&mut child).unwrap();

    wait_until(Duration::from_secs(20), || {
        read_grandchild_pid(&pid_file).is_some()
    });
    let pid = read_grandchild_pid(&pid_file).expect("the grandchild should have written its pid");
    assert!(process_alive(pid), "grandchild {pid} should be running");

    tree.kill(&mut child);

    assert!(
        wait_until(Duration::from_secs(20), || !process_alive(pid)),
        "grandchild {pid} must not survive the tree kill"
    );
}
