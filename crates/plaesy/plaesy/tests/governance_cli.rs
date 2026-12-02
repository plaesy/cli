//! End-to-end: `plaesy governance` in a disposable Plaesy project.

use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn project() -> TempDir {
    let dir = TempDir::new().expect("temp project");
    // `.git` marks the project boundary, as in the other CLI tests.
    std::fs::create_dir(dir.path().join(".git")).expect("mark project root");
    let out = plaesy(dir.path(), None, &["init"]);
    assert!(out.status.success(), "init: {}", text(&out));
    let added = plaesy(
        dir.path(),
        None,
        &[
            "principal",
            "add",
            "alice",
            "--role",
            "owner",
            "--principal",
            "alice",
        ],
    );
    assert!(added.status.success(), "bootstrap owner: {}", text(&added));
    let bob = plaesy(
        dir.path(),
        Some("alice"),
        &["principal", "add", "bob", "--role", "operator"],
    );
    assert!(bob.status.success(), "add bob: {}", text(&bob));
    dir
}

fn plaesy(dir: &Path, principal: Option<&str>, args: &[&str]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_plaesy"));
    cmd.args(args)
        .current_dir(dir)
        .env_remove("PLAESY_PRINCIPAL");
    if let Some(p) = principal {
        cmd.env("PLAESY_PRINCIPAL", p);
    }
    cmd.output().expect("run plaesy")
}

fn text(out: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn governance_log(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(".plaesy").join("governance.log")).unwrap_or_default()
}

#[test]
fn unknown_assignee_is_blocked_with_an_audit_record_and_no_fallback() {
    let dir = project();
    let root = dir.path();
    let out = plaesy(
        root,
        Some("alice"),
        &[
            "governance",
            "assign",
            "--task",
            "t-1",
            "--assignee",
            "ghost",
        ],
    );
    assert!(
        !out.status.success(),
        "blocked must exit non-zero: {}",
        text(&out)
    );
    assert!(String::from_utf8_lossy(&out.stderr).contains("reason=unknown_assignee"));
    let log = governance_log(root);
    assert!(log.contains("\"kind\":\"blocked\""), "{log}");
    assert!(
        !log.contains("\"kind\":\"assign\""),
        "no assignment may be recorded: {log}"
    );

    let ok = plaesy(
        root,
        Some("alice"),
        &["governance", "assign", "--task", "t-1", "--assignee", "bob"],
    );
    assert!(ok.status.success(), "assign: {}", text(&ok));
    assert!(governance_log(root).contains("\"kind\":\"assign\""));
}

#[test]
fn assignment_needs_an_owner_or_operator_caller() {
    let dir = project();
    let root = dir.path();
    let none = plaesy(
        root,
        None,
        &[
            "principal",
            "add",
            "carol",
            "--role",
            "none",
            "--principal",
            "alice",
        ],
    );
    assert!(none.status.success(), "{}", text(&none));
    let denied = plaesy(
        root,
        Some("carol"),
        &["governance", "assign", "--task", "t-1", "--assignee", "bob"],
    );
    assert!(!denied.status.success(), "{}", text(&denied));
    assert!(String::from_utf8_lossy(&denied.stderr).contains("needs the owner or operator role"));
}

#[test]
fn admission_retry_returns_the_same_run_and_creates_no_second_run() {
    let dir = project();
    let root = dir.path();
    let first = plaesy(
        root,
        Some("alice"),
        &["governance", "admit", "--task", "t-1", "--key", "req-1"],
    );
    assert!(first.status.success(), "admit: {}", text(&first));
    assert!(String::from_utf8_lossy(&first.stdout).contains("run=adm-req-1"));

    let retry = plaesy(
        root,
        Some("alice"),
        &["governance", "admit", "--task", "t-1", "--key", "req-1"],
    );
    assert!(retry.status.success(), "retry: {}", text(&retry));
    assert!(String::from_utf8_lossy(&retry.stdout).contains("(existing)"));
    assert_eq!(
        governance_log(root)
            .matches("\"kind\":\"admission\"")
            .count(),
        1
    );

    // The admitted run exists and is the one `plaesy run` can start.
    let started = plaesy(root, Some("alice"), &["run", "start", "--run", "adm-req-1"]);
    assert!(
        started.status.success(),
        "start admitted run: {}",
        text(&started)
    );
    let runs = std::fs::read_to_string(root.join(".plaesy").join("runs.log")).expect("runs");
    // Each record kind for this run is written exactly once: the retry added none.
    for kind in ["|owner:alice", "|start", "|at:"] {
        let count = runs
            .lines()
            .filter(|line| line.contains("|adm-req-1|") && line.contains(kind))
            .count();
        assert_eq!(count, 1, "{kind} written once: {runs}");
    }
}

#[test]
fn key_reused_for_another_task_is_refused() {
    let dir = project();
    let root = dir.path();
    assert!(plaesy(
        root,
        Some("alice"),
        &["governance", "admit", "--task", "t-1", "--key", "k-9"]
    )
    .status
    .success());
    let clash = plaesy(
        root,
        Some("alice"),
        &["governance", "admit", "--task", "t-2", "--key", "k-9"],
    );
    assert!(!clash.status.success());
    assert!(String::from_utf8_lossy(&clash.stderr).contains("already used for another task"));
}

#[test]
fn handoff_is_recorded_once_and_unknown_receiver_is_blocked() {
    let dir = project();
    let root = dir.path();
    let args = [
        "governance",
        "handoff",
        "--task",
        "t-1",
        "--run",
        "adm-req-1",
        "--to",
        "bob",
        "--key",
        "h-1",
        "--summary",
        "tests pass | see notes",
        "--artifact",
        "out/report.md",
    ];
    let first = plaesy(root, Some("alice"), &args);
    assert!(first.status.success(), "handoff: {}", text(&first));
    let retry = plaesy(root, Some("alice"), &args);
    assert!(retry.status.success(), "retry: {}", text(&retry));
    assert!(String::from_utf8_lossy(&retry.stdout).contains("already recorded"));
    assert_eq!(
        governance_log(root).matches("\"kind\":\"handoff\"").count(),
        1
    );

    let ghost = plaesy(
        root,
        Some("alice"),
        &[
            "governance",
            "handoff",
            "--task",
            "t-1",
            "--run",
            "adm-req-1",
            "--to",
            "ghost",
            "--key",
            "h-2",
            "--summary",
            "x",
        ],
    );
    assert!(!ghost.status.success());
    assert!(String::from_utf8_lossy(&ghost.stderr).contains("reason=unknown_receiver"));
}

#[test]
fn review_shapes_are_checked_and_logged() {
    let dir = project();
    let root = dir.path();
    let same = plaesy(
        root,
        Some("alice"),
        &[
            "governance",
            "review",
            "--task",
            "t-1",
            "--shape",
            "same-card",
        ],
    );
    assert!(same.status.success(), "{}", text(&same));

    let missing_dep = plaesy(
        root,
        Some("alice"),
        &[
            "governance",
            "review",
            "--task",
            "t-1",
            "--shape",
            "downstream",
            "--review-task",
            "t-1-review",
            "--review-depends-on",
            "t-9",
        ],
    );
    assert!(!missing_dep.status.success());

    let downstream = plaesy(
        root,
        Some("alice"),
        &[
            "governance",
            "review",
            "--task",
            "t-1",
            "--shape",
            "downstream",
            "--review-task",
            "t-1-review",
            "--review-depends-on",
            "t-9,t-1",
        ],
    );
    assert!(downstream.status.success(), "{}", text(&downstream));

    let listed = plaesy(root, Some("alice"), &["governance", "log", "--task", "t-1"]);
    let out = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(
        out.contains("same-card") && out.contains("t-1-review"),
        "{out}"
    );
}
