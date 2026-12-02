//! End-to-end: `plaesy worktree` against a disposable git repository.

use std::path::Path;
use std::process::{Command, Output};
use tempfile::TempDir;

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// A git repository with one commit and an initialized Plaesy project.
fn project() -> TempDir {
    let dir = TempDir::new().expect("temp project");
    let path = dir.path();
    git(path, &["init", "-q"]);
    std::fs::write(path.join("notes.txt"), "base notes\n").expect("write notes");
    std::fs::write(path.join("keep.txt"), "keep\n").expect("write keep");
    git(path, &["add", "."]);
    git(
        path,
        &[
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.invalid",
            "commit",
            "-q",
            "-m",
            "init",
        ],
    );
    let out = plaesy(path, &["init"]);
    assert!(out.status.success(), "init: {}", text(&out));
    dir
}

fn plaesy(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plaesy"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run plaesy")
}

fn text(out: &Output) -> String {
    format!(
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn parallel_session_is_checked_then_integrated_safely() {
    let dir = project();
    let root = dir.path();

    let created = plaesy(root, &["worktree", "create", "alpha"]);
    assert!(created.status.success(), "create: {}", text(&created));
    assert!(root
        .join(".plaesy/workspace/worktrees/alpha/notes.txt")
        .is_file());

    // The session edits a file and adds another.
    let wt = root.join(".plaesy/workspace/worktrees/alpha");
    std::fs::write(wt.join("notes.txt"), "session notes\n").expect("session edit");
    std::fs::write(wt.join("added.txt"), "new\n").expect("session add");

    let listed = plaesy(root, &["worktree", "changes", "alpha"]);
    let shown = String::from_utf8_lossy(&listed.stdout).into_owned();
    assert!(shown.contains("write notes.txt"), "{}", text(&listed));
    assert!(shown.contains("write added.txt"), "{}", text(&listed));

    // The budget refuses more paths than allowed and passes at the limit.
    let over = plaesy(root, &["worktree", "changes", "alpha", "--max-paths", "1"]);
    assert!(
        !over.status.success(),
        "budget must refuse: {}",
        text(&over)
    );
    let at = plaesy(root, &["worktree", "changes", "alpha", "--max-paths", "2"]);
    assert!(at.status.success(), "budget at limit: {}", text(&at));

    // The main checkout changes the same file after the session started: a conflict.
    std::fs::write(root.join("notes.txt"), "human notes\n").expect("main edit");
    let conflicted = plaesy(root, &["worktree", "integrate", "alpha"]);
    assert!(
        !conflicted.status.success(),
        "conflict must fail: {}",
        text(&conflicted)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("notes.txt")).expect("read notes"),
        "human notes\n",
        "main content must survive a conflict"
    );
    assert!(
        root.join(".plaesy/workspace/recovery/alpha/notes.txt")
            .is_file(),
        "session version must be kept for recovery"
    );
    // A file without a conflict is applied even when another file conflicts.
    assert_eq!(
        std::fs::read_to_string(root.join("added.txt")).expect("read added after conflict"),
        "new\n"
    );

    let listing = plaesy(root, &["worktree", "list"]);
    assert!(
        String::from_utf8_lossy(&listing.stdout).contains("alpha active"),
        "{}",
        text(&listing)
    );

    // The operator restores the file in the main checkout; integration then succeeds.
    std::fs::write(root.join("notes.txt"), "base notes\n").expect("restore main");
    let integrated = plaesy(root, &["worktree", "integrate", "alpha"]);
    assert!(
        integrated.status.success(),
        "integrate: {}",
        text(&integrated)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("notes.txt")).expect("read notes"),
        "session notes\n"
    );
    assert_eq!(
        std::fs::read_to_string(root.join("added.txt")).expect("read added"),
        "new\n"
    );

    // Unintegrated work is not removed silently; integrated and clean-or-forced is.
    let removed = plaesy(root, &["worktree", "remove", "alpha"]);
    assert!(
        !removed.status.success(),
        "dirty session needs --force: {}",
        text(&removed)
    );
    let forced = plaesy(root, &["worktree", "remove", "alpha", "--force"]);
    assert!(forced.status.success(), "forced remove: {}", text(&forced));
    assert!(!wt.exists());
    let after = plaesy(root, &["worktree", "list"]);
    assert!(
        String::from_utf8_lossy(&after.stdout).contains("alpha removed"),
        "{}",
        text(&after)
    );
}

#[test]
fn unknown_session_and_duplicate_create_fail_with_a_reason() {
    let dir = project();
    let root = dir.path();
    let ghost = plaesy(root, &["worktree", "integrate", "ghost"]);
    assert!(!ghost.status.success());
    assert!(String::from_utf8_lossy(&ghost.stderr).contains("no session named ghost"));

    assert!(plaesy(root, &["worktree", "create", "beta"])
        .status
        .success());
    let again = plaesy(root, &["worktree", "create", "beta"]);
    assert!(!again.status.success());
    assert!(String::from_utf8_lossy(&again.stderr).contains("already active"));
}

#[test]
fn a_folder_deleted_by_hand_is_reported_by_prune() {
    let dir = project();
    let root = dir.path();
    assert!(plaesy(root, &["worktree", "create", "gamma"])
        .status
        .success());
    std::fs::remove_dir_all(root.join(".plaesy/workspace/worktrees/gamma")).expect("delete");
    let listing = plaesy(root, &["worktree", "list"]);
    assert!(String::from_utf8_lossy(&listing.stdout).contains("gamma missing"));
    let pruned = plaesy(root, &["worktree", "prune"]);
    assert!(
        String::from_utf8_lossy(&pruned.stdout).contains("missing gamma"),
        "{}",
        text(&pruned)
    );
}
