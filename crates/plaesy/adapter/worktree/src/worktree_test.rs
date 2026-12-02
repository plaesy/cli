use super::*;
use std::process::Command;
use tempfile::TempDir;

/// A repository with one commit that holds `notes.txt` and `keep.txt`.
fn repo() -> TempDir {
    let dir = TempDir::new().expect("temp repo");
    let path = dir.path();
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(path)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    run(&["init", "-q"]);
    std::fs::write(path.join("notes.txt"), "base notes\n").expect("write notes");
    std::fs::write(path.join("keep.txt"), "keep\n").expect("write keep");
    run(&["add", "."]);
    run(&[
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-q",
        "-m",
        "init",
    ]);
    dir
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read file")
}

#[test]
fn create_makes_an_active_worktree_on_its_own_branch() {
    let dir = repo();
    let root = dir.path();
    let record = create(root, "alpha").expect("create");
    assert_eq!(record.branch, "plaesy/ws/alpha");
    assert_eq!(record.state().expect("state"), SessionState::Active);
    assert!(worktree_path(root, "alpha").join("notes.txt").is_file());

    let listed = list(root).expect("list");
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].missing);
}

#[test]
fn second_active_session_with_same_id_is_refused() {
    let dir = repo();
    create(dir.path(), "alpha").expect("first");
    assert!(matches!(
        create(dir.path(), "alpha"),
        Err(WorktreeError::AlreadyActive(_))
    ));
}

#[test]
fn invalid_id_is_refused_before_git_runs() {
    let dir = repo();
    assert!(matches!(
        create(dir.path(), "Bad Id"),
        Err(WorktreeError::InvalidId(_))
    ));
}

#[test]
fn changes_include_uncommitted_committed_and_new_files() {
    let dir = repo();
    let root = dir.path();
    let record = create(root, "alpha").expect("create");
    let wt = worktree_path(root, "alpha");
    std::fs::write(wt.join("notes.txt"), "edited\n").expect("edit");
    std::fs::write(wt.join("new.txt"), "new\n").expect("new");
    std::fs::remove_file(wt.join("keep.txt")).expect("delete");
    // Commit one change inside the session: it must still be seen as a change.
    let run = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&wt)
            .args(args)
            .output()
            .expect("git");
        assert!(out.status.success(), "{args:?}");
    };
    run(&["add", "new.txt"]);
    run(&[
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-q",
        "-m",
        "session work",
    ]);
    let found = changes(root, "alpha").expect("changes");
    let names: Vec<&str> = found.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(names, vec!["keep.txt", "new.txt", "notes.txt"]);
    let keep = found.iter().find(|c| c.path == "keep.txt").expect("keep");
    assert_eq!(keep.session_blob, None, "deleted file has no session blob");
    assert_eq!(record.base.len(), 40);
}

#[test]
fn integrate_applies_changes_and_is_idempotent() {
    let dir = repo();
    let root = dir.path();
    create(root, "alpha").expect("create");
    let wt = worktree_path(root, "alpha");
    std::fs::write(wt.join("notes.txt"), "session notes\n").expect("edit");
    std::fs::create_dir_all(wt.join("added")).expect("dir");
    std::fs::write(wt.join("added/new.txt"), "new file\n").expect("new");
    std::fs::remove_file(wt.join("keep.txt")).expect("delete");

    let report = integrate(root, "alpha").expect("integrate");
    assert!(report.conflicts.is_empty());
    assert!(report.integrated);
    assert_eq!(read(&root.join("notes.txt")), "session notes\n");
    assert_eq!(read(&root.join("added/new.txt")), "new file\n");
    assert!(!root.join("keep.txt").exists());

    let state = load(root).expect("load")[0].state().expect("state");
    assert_eq!(state, SessionState::Integrated);

    // A second run finds the main checkout already matching: nothing is applied twice.
    assert!(matches!(
        integrate(root, "alpha"),
        Err(WorktreeError::State(_))
    ));
}

#[test]
fn integrate_keeps_main_and_recovers_the_session_version_on_conflict() {
    let dir = repo();
    let root = dir.path();
    create(root, "alpha").expect("create");
    let wt = worktree_path(root, "alpha");
    std::fs::write(wt.join("notes.txt"), "session version\n").expect("session edit");
    // The main checkout changes the same file after the session started.
    std::fs::write(root.join("notes.txt"), "human version\n").expect("main edit");

    let report = integrate(root, "alpha").expect("integrate");
    assert_eq!(report.conflicts, vec!["notes.txt".to_owned()]);
    assert!(!report.integrated);
    assert_eq!(read(&root.join("notes.txt")), "human version\n");
    assert_eq!(
        read(&report.recovery_dir.join("notes.txt")),
        "session version\n"
    );
    let state = load(root).expect("load")[0].state().expect("state");
    assert_eq!(
        state,
        SessionState::Active,
        "conflict keeps the session active"
    );
}

#[test]
fn remove_refuses_unintegrated_session_without_force() {
    let dir = repo();
    let root = dir.path();
    create(root, "alpha").expect("create");
    assert!(matches!(
        remove(root, "alpha", false),
        Err(WorktreeError::Unsafe { .. })
    ));
    assert!(worktree_path(root, "alpha").exists());
}

#[test]
fn remove_with_force_deletes_worktree_and_branch() {
    let dir = repo();
    let root = dir.path();
    create(root, "alpha").expect("create");
    remove(root, "alpha", true).expect("forced remove");
    assert!(!worktree_path(root, "alpha").exists());
    let branch = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["branch", "--list", "plaesy/ws/alpha"])
        .output()
        .expect("git");
    assert!(String::from_utf8_lossy(&branch.stdout).trim().is_empty());
    let state = load(root).expect("load")[0].state().expect("state");
    assert_eq!(state, SessionState::Removed);
}

#[test]
fn removed_session_can_be_created_again_with_the_same_id() {
    let dir = repo();
    let root = dir.path();
    create(root, "alpha").expect("create");
    remove(root, "alpha", true).expect("remove");
    create(root, "alpha").expect("create again");
    assert_eq!(list(root).expect("list").len(), 1);
}

#[test]
fn deleted_worktree_folder_is_reported_missing_then_pruned() {
    let dir = repo();
    let root = dir.path();
    create(root, "alpha").expect("create");
    std::fs::remove_dir_all(worktree_path(root, "alpha")).expect("delete by hand");
    let missing = prune(root).expect("prune");
    assert_eq!(missing, vec!["alpha".to_owned()]);
    // The state is kept: the operator decides between recreate and remove.
    let state = load(root).expect("load")[0].state().expect("state");
    assert_eq!(state, SessionState::Active);
}

#[test]
fn unknown_session_is_reported() {
    let dir = repo();
    assert!(matches!(
        integrate(dir.path(), "ghost"),
        Err(WorktreeError::UnknownSession(_))
    ));
}
