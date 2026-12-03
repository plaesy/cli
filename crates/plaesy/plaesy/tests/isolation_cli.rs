//! Process-level tests for `plaesy files base` and `plaesy files write` (spec
//! `files-realtime-collaboration`, R8). Each write runs as a separate `plaesy` process.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir_all(dir.path().join(".plaesy")).unwrap();
    dir
}

fn plaesy(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plaesy"))
        .current_dir(root)
        .args(args)
        .output()
        .unwrap()
}

fn base_of(root: &Path, file: &str) -> String {
    let out = plaesy(root, &["files", "base", file]);
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn write_args(file: &str, base: &str, content: &Path) -> Vec<String> {
    [
        "files",
        "write",
        file,
        "--base",
        base,
        "--from",
        content.to_str().unwrap(),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

fn staged(root: &Path, name: &str, text: &str) -> PathBuf {
    let path = root.join(name);
    fs::write(&path, text).unwrap();
    path
}

#[test]
fn isolation_cli_fresh_base_writes_file() {
    let root = project();
    fs::write(root.path().join("doc.md"), "v1").unwrap();
    let base = base_of(root.path(), "doc.md");
    let content = staged(root.path(), "in.txt", "v2");
    let args = write_args("doc.md", &base, &content);
    let out = plaesy(
        root.path(),
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert!(out.status.success(), "{out:?}");
    assert_eq!(
        fs::read_to_string(root.path().join("doc.md")).unwrap(),
        "v2"
    );
}

#[test]
fn isolation_cli_out_of_band_edit_is_refused_and_proposal_kept() {
    let root = project();
    fs::write(root.path().join("doc.md"), "v1").unwrap();
    let base = base_of(root.path(), "doc.md");
    fs::write(root.path().join("doc.md"), "human").unwrap();
    let content = staged(root.path(), "in.txt", "agent");
    let args = write_args("doc.md", &base, &content);
    let out = plaesy(
        root.path(),
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("stale base"), "{stderr}");
    assert_eq!(
        fs::read_to_string(root.path().join("doc.md")).unwrap(),
        "human"
    );

    let proposals: Vec<_> = fs::read_dir(root.path().join(".plaesy/presence/proposals"))
        .unwrap()
        .map(|e| fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(proposals, vec!["agent".to_string()]);
}

#[test]
fn isolation_cli_absent_base_refuses_file_created_meanwhile() {
    let root = project();
    let base = base_of(root.path(), "new.md");
    assert_eq!(base, "absent");
    fs::write(root.path().join("new.md"), "someone else").unwrap();
    let content = staged(root.path(), "in.txt", "mine");
    let args = write_args("new.md", &base, &content);
    let out = plaesy(
        root.path(),
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    assert!(!out.status.success());
    assert_eq!(
        fs::read_to_string(root.path().join("new.md")).unwrap(),
        "someone else"
    );
}

#[test]
fn isolation_cli_parallel_processes_from_one_base_yield_one_winner() {
    const WRITERS: usize = 4;
    let root = project();
    fs::write(root.path().join("race.md"), "v0").unwrap();
    let base = base_of(root.path(), "race.md");

    let children: Vec<_> = (0..WRITERS)
        .map(|i| {
            let content = staged(root.path(), &format!("in-{i}.txt"), &format!("writer-{i}"));
            let args = write_args("race.md", &base, &content);
            Command::new(env!("CARGO_BIN_EXE_plaesy"))
                .current_dir(root.path())
                .args(&args)
                .spawn()
                .unwrap()
        })
        .collect();

    let statuses: Vec<bool> = children
        .into_iter()
        .map(|mut c| c.wait().unwrap().success())
        .collect();
    assert_eq!(
        statuses.iter().filter(|ok| **ok).count(),
        1,
        "exactly one process must win: {statuses:?}"
    );
    let final_text = fs::read_to_string(root.path().join("race.md")).unwrap();
    assert!(final_text.starts_with("writer-"), "{final_text}");
}

#[test]
fn isolation_cli_busy_lock_fails_safe_within_timeout() {
    let root = project();
    fs::write(root.path().join("busy.md"), "stable").unwrap();
    let base = base_of(root.path(), "busy.md");

    let lock_path = root.path().join(".plaesy/presence/.write.lock");
    fs::create_dir_all(lock_path.parent().unwrap()).unwrap();
    let holder = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .unwrap();
    holder.lock().unwrap();

    let content = staged(root.path(), "in.txt", "attempt");
    let mut args = write_args("busy.md", &base, &content);
    args.extend(["--lock-timeout-ms".into(), "150".into()]);
    let out = plaesy(
        root.path(),
        &args.iter().map(String::as_str).collect::<Vec<_>>(),
    );
    holder.unlock().unwrap();

    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("coordination unavailable"),
        "{out:?}"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("busy.md")).unwrap(),
        "stable"
    );
}
