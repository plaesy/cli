//! End-to-end checks for `plaesy os-automation run` (task
//! `high_feature-deliver-selected-approved-os-automation-workflow`).
//!
//! Each test runs the real binary in a temporary project with its own `.plaesy` state and a
//! disposable sandbox folder. The platform is the one the test runs on, and the pin names it.

use serde_json::json;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use tempfile::tempdir;

const PROGRAM: &str = env!("CARGO_BIN_EXE_plaesy");
/// Synthetic secret. It must never reach the audit log or the refusal text.
const SECRET: &str = "synthetic-secret-OSAUTO-7f3a";

fn platform_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    }
}

fn plaesy(root: &Path, args: &[&str], external_effects: bool) -> Output {
    let mut command = Command::new(PROGRAM);
    command.args(args).current_dir(root);
    command.env_remove("PLAESY_EXTERNAL_EFFECTS");
    if external_effects {
        command.env("PLAESY_EXTERNAL_EFFECTS", "1");
    }
    command.output().expect("run plaesy")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("UTF-8 output")
}

/// A project with a pin that allows `actions` on this platform, sandbox at `sandbox`.
fn project_with_pin(actions: &[&str], sandbox: &Path) -> tempfile::TempDir {
    let project = tempdir().expect("project");
    let state = project.path().join(".plaesy");
    fs::create_dir(&state).expect("state dir");
    let pin = json!({
        "platform": platform_name(),
        "actions": actions,
        "sandbox_root": sandbox.to_str().expect("utf-8 sandbox path"),
    });
    fs::write(state.join("os-automation.json"), pin.to_string()).expect("write pin");
    project
}

fn approve(root: &Path, grant: &str) {
    let output = plaesy(root, &["approvals", "approve", grant], false);
    assert!(output.status.success(), "approve {grant}: {output:?}");
}

#[test]
fn os_automation_without_pin_refuses_every_action() {
    let project = tempdir().expect("project");
    fs::create_dir(project.path().join(".plaesy")).expect("state dir");
    let sandbox = tempdir().expect("sandbox");
    approve(project.path(), "os.list_dir");

    let output = plaesy(
        project.path(),
        &[
            "os-automation",
            "run",
            "--action",
            "list_dir",
            "--path",
            ".",
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("refused (no_pin)"), "{stderr}");
    drop(sandbox);
}

#[test]
fn os_automation_refusal_order_is_external_then_grant() {
    let sandbox = tempdir().expect("sandbox");
    let project = project_with_pin(&["write_file"], sandbox.path());
    let content = project.path().join("content.txt");
    fs::write(&content, "hello").expect("content");
    let content_arg = content.to_str().expect("utf-8 content path").to_owned();
    let command: Vec<&str> = vec![
        "os-automation",
        "run",
        "--action",
        "write_file",
        "--path",
        "note.txt",
        "--content-file",
        content_arg.as_str(),
    ];

    // External effects are off by default, so that is the first refusal.
    let off = plaesy(project.path(), &command, false);
    assert_eq!(off.status.code(), Some(1));
    assert!(text(&off.stderr).contains("refused (external_effects_disabled)"));

    // Effects on, no grant: the grant is the next refusal.
    let no_grant = plaesy(project.path(), &command, true);
    assert_eq!(no_grant.status.code(), Some(1));
    assert!(text(&no_grant.stderr).contains("refused (approval_required)"));
    assert!(
        !sandbox.path().join("note.txt").exists(),
        "a refused write changes nothing"
    );
}

#[test]
fn os_automation_granted_actions_run_inside_sandbox_and_secrets_stay_out_of_audit() {
    let sandbox = tempdir().expect("sandbox");
    // `.` and `""` are not valid relative paths (see `relative_path_ok`), so the test lists a
    // subfolder rather than the sandbox root.
    fs::create_dir(sandbox.path().join("box")).expect("sandbox subfolder");
    let project = project_with_pin(&["write_file", "read_file", "list_dir"], sandbox.path());
    for grant in ["os.write_file", "os.read_file", "os.list_dir"] {
        approve(project.path(), grant);
    }
    let secret_file = project.path().join("secret.txt");
    fs::write(&secret_file, SECRET).expect("secret content");
    let secret_arg = secret_file.to_str().expect("utf-8 path");

    let write = plaesy(
        project.path(),
        &[
            "os-automation",
            "run",
            "--action",
            "write_file",
            "--path",
            "box/vault.txt",
            "--content-file",
            secret_arg,
        ],
        true,
    );
    assert!(write.status.success(), "write: {write:?}");
    assert!(
        !text(&write.stdout).contains(SECRET),
        "the write reports a hash, not the content"
    );
    assert_eq!(
        fs::read_to_string(sandbox.path().join("box/vault.txt")).expect("written file"),
        SECRET
    );

    let read = plaesy(
        project.path(),
        &[
            "os-automation",
            "run",
            "--action",
            "read_file",
            "--path",
            "box/vault.txt",
        ],
        true,
    );
    assert!(read.status.success());
    assert_eq!(text(&read.stdout), SECRET);

    let list = plaesy(
        project.path(),
        &[
            "os-automation",
            "run",
            "--action",
            "list_dir",
            "--path",
            "box",
        ],
        true,
    );
    assert!(list.status.success(), "list: {list:?}");
    assert!(text(&list.stdout).contains("vault.txt"));

    let audit = fs::read_to_string(project.path().join(".plaesy/audit.log")).expect("audit log");
    assert!(
        audit.contains("os:write_file") && audit.contains("os:read_file"),
        "{audit}"
    );
    assert!(
        !audit.contains(SECRET),
        "audit must not hold file content: {audit}"
    );
    assert!(
        !audit.contains("vault.txt"),
        "audit must not hold paths either: {audit}"
    );
}

#[test]
fn os_automation_path_outside_sandbox_is_refused_and_writes_nothing() {
    let parent = tempdir().expect("parent");
    let sandbox = parent.path().join("sandbox");
    fs::create_dir(&sandbox).expect("sandbox");
    let project = project_with_pin(&["write_file"], &sandbox);
    approve(project.path(), "os.write_file");
    let content = project.path().join("content.txt");
    fs::write(&content, "x").expect("content");

    for relative in ["../escape.txt", "/escape.txt"] {
        let output = plaesy(
            project.path(),
            &[
                "os-automation",
                "run",
                "--action",
                "write_file",
                "--path",
                relative,
                "--content-file",
                content.to_str().expect("utf-8 content path"),
            ],
            true,
        );
        assert_eq!(output.status.code(), Some(1), "{relative}");
        assert!(
            text(&output.stderr).contains("refused (path_outside_sandbox)"),
            "{relative}"
        );
    }
    assert!(!parent.path().join("escape.txt").exists());
}

#[test]
fn os_automation_action_not_in_pin_is_refused_even_when_granted() {
    let sandbox = tempdir().expect("sandbox");
    let project = project_with_pin(&["list_dir"], sandbox.path());
    approve(project.path(), "os.read_file");
    fs::write(sandbox.path().join("a.txt"), "a").expect("file");
    let output = plaesy(
        project.path(),
        &[
            "os-automation",
            "run",
            "--action",
            "read_file",
            "--path",
            "a.txt",
        ],
        true,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("refused (action_not_pinned)"));
}
