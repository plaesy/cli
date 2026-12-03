use super::*;
use std::fs;

fn sandbox() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("sandbox");
    fs::create_dir(&root).unwrap();
    (dir, root)
}

#[test]
fn os_automation_write_then_read_round_trip_inside_sandbox() {
    let (_guard, root) = sandbox();
    let cancel = CancelFlag::new();
    let wrote = perform(&root, Action::WriteFile, "notes/a.txt", b"hello", &cancel);
    assert!(
        wrote.is_err(),
        "the parent folder must exist before a write"
    );
    fs::create_dir(root.join("notes")).unwrap();
    assert_eq!(
        perform(&root, Action::WriteFile, "notes/a.txt", b"hello", &cancel),
        Ok(Done::Wrote(5))
    );
    assert_eq!(
        perform(&root, Action::ReadFile, "notes/a.txt", &[], &cancel),
        Ok(Done::Read(b"hello".to_vec()))
    );
    assert_eq!(
        perform(&root, Action::ListDir, "notes", &[], &cancel),
        Ok(Done::Listed(vec!["a.txt".to_owned()]))
    );
}

#[test]
fn os_automation_refuses_parent_traversal_and_absolute_paths() {
    let (guard, root) = sandbox();
    let cancel = CancelFlag::new();
    for relative in ["../escape.txt", "a/../../escape.txt", "/etc/passwd"] {
        let result = perform(&root, Action::WriteFile, relative, b"x", &cancel);
        assert!(
            matches!(result, Err(Stopped::Confined(_))),
            "{relative}: {result:?}"
        );
    }
    assert!(!guard.path().join("escape.txt").exists());
}

#[test]
fn os_automation_cancel_before_write_leaves_no_file() {
    let (_guard, root) = sandbox();
    let cancel = CancelFlag::new();
    cancel.cancel();
    assert_eq!(
        perform(&root, Action::WriteFile, "a.txt", b"x", &cancel),
        Err(Stopped::Cancelled)
    );
    assert!(!root.join("a.txt").exists());
}

#[test]
fn os_automation_missing_file_is_a_failure_not_a_write() {
    let (_guard, root) = sandbox();
    let result = perform(
        &root,
        Action::ReadFile,
        "missing.txt",
        &[],
        &CancelFlag::new(),
    );
    assert!(matches!(result, Err(Stopped::Failed(_))), "{result:?}");
}

#[cfg(unix)]
#[test]
fn os_automation_symlink_out_of_sandbox_is_refused() {
    let (guard, root) = sandbox();
    let outside = guard.path().join("outside.txt");
    fs::write(&outside, "keep").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link.txt")).unwrap();
    let cancel = CancelFlag::new();
    let write = perform(&root, Action::WriteFile, "link.txt", b"changed", &cancel);
    assert!(matches!(write, Err(Stopped::Confined(_))), "{write:?}");
    let read = perform(&root, Action::ReadFile, "link.txt", &[], &cancel);
    assert!(matches!(read, Err(Stopped::Confined(_))), "{read:?}");
    assert_eq!(fs::read_to_string(&outside).unwrap(), "keep");
}

#[cfg(unix)]
#[test]
fn os_automation_dangling_symlink_is_refused_not_followed() {
    let (guard, root) = sandbox();
    let outside = guard.path().join("created-by-link.txt");
    std::os::unix::fs::symlink(&outside, root.join("dangling.txt")).unwrap();
    let write = perform(
        &root,
        Action::WriteFile,
        "dangling.txt",
        b"x",
        &CancelFlag::new(),
    );
    assert!(matches!(write, Err(Stopped::Confined(_))), "{write:?}");
    assert!(
        !outside.exists(),
        "a dangling link must not create a file outside"
    );
}
