//! Unit tests for `tests` split out of `memory.rs`.
//! Kept as a separate file so they are easy to find; included via `#[path]`.

use super::*;

#[test]
fn flags_external_paths_and_passes_self_contained_notes() {
    let dir = tempfile::tempdir().unwrap();
    let memory = dir.path().join(".plaesy/memory");
    fs::create_dir_all(memory.join("sub")).unwrap();
    fs::write(memory.join("bad.md"), "ok\nsee ~/.claude/plans/x\n").unwrap();
    fs::write(memory.join("sub/good.md"), "see docs/x.md\n").unwrap();

    let report = validate(dir.path()).unwrap();
    assert_eq!(report.files_checked, 2);
    assert_eq!(report.issues.len(), 1);
    let issue = &report.issues[0];
    assert!(issue.file.ends_with("bad.md"));
    let patterns: Vec<_> = issue.matches.iter().map(|(p, _)| *p).collect();
    assert_eq!(patterns, ["~/.claude", "~/.claude/plans"]);
}

#[test]
fn missing_memory_folder_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(validate(dir.path()).is_err());
}

/// Number of issues for a memory note that holds exactly one line of text.
fn issues_for_line(line: &str) -> usize {
    let dir = tempfile::tempdir().unwrap();
    let memory = dir.path().join(".plaesy/memory");
    fs::create_dir_all(&memory).unwrap();
    fs::write(memory.join("note.md"), format!("{line}\n")).unwrap();
    validate(dir.path()).unwrap().issues.len()
}

#[test]
fn user_home_paths_are_rejected_on_every_supported_os() {
    for line in [
        "see ~/notes/plan.md",
        "see /Users/alice/proj/x.md",
        "see /home/bob/proj/x.md",
        "see /root/x.md",
        r"see C:\Users\carol\proj\x.md",
        r"see d:\home\dave\x.md",
    ] {
        assert_eq!(
            issues_for_line(line),
            1,
            "expected a home-path issue for {line:?}"
        );
    }
}

#[test]
fn existing_external_patterns_stay_rejected() {
    for line in [
        "see /tmp/scratch.md",
        "run with CLAUDE_CODE_DIR set",
        r"see C:\Users\erin\.claude\x",
        "see /Users/frank/.claude/x",
    ] {
        assert_eq!(issues_for_line(line), 1, "expected an issue for {line:?}");
    }
}

#[test]
fn portable_references_and_system_paths_are_accepted() {
    for line in [
        "see docs/commands/tasks.md",
        "set $HOME/bin before running",
        r"use %USERPROFILE%\bin here",
        "install to /usr/bin/git",
        "see /opt/tool/readme.md",
        "the usage of ~ alone is not a path",
    ] {
        assert_eq!(issues_for_line(line), 0, "expected no issue for {line:?}");
    }
}
