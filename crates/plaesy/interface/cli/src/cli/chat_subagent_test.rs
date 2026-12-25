//! Unit tests for `chat_subagent.rs`, included via `#[path]`.

use std::fs;
use std::process::Command;

use super::*;
use crate::delegate::{DelegateError, Provider, ProviderReply, Request};

struct CompletedProvider;

impl Provider for CompletedProvider {
    fn name(&self) -> &str {
        "subagent-test"
    }

    fn complete(&self, _req: &Request) -> Result<ProviderReply, DelegateError> {
        Ok(ProviderReply {
            text: "task done".to_owned(),
            input_tokens: None,
            output_tokens: None,
        })
    }
}

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?}");
}

#[test]
fn a_worktree_holds_the_committed_files_and_leaves_the_main_checkout_alone() {
    let repo = tempfile::tempdir().expect("tempdir");
    git(repo.path(), &["init", "-q"]);
    fs::write(repo.path().join("a.txt"), "isi").expect("write");
    git(repo.path(), &["add", "a.txt"]);
    git(
        repo.path(),
        &[
            "-c",
            "user.name=tes",
            "-c",
            "user.email=tes@example.invalid",
            "commit",
            "-q",
            "-m",
            "awal",
        ],
    );
    let dest = dir(repo.path()).join("sub-tes");
    create_worktree(repo.path(), &dest).expect("worktree");
    assert_eq!(fs::read_to_string(dest.join("a.txt")).expect("read"), "isi");
    fs::write(dest.join("b.txt"), "baru").expect("write");
    assert!(!repo.path().join("b.txt").exists());
}

#[test]
fn waiting_for_missing_result_times_out_with_inspection_command_without_mutating_worker_files() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-still-running";

    let error = wait_for_result(repo.path(), name, Duration::ZERO).expect_err("missing result");

    assert!(error.contains(name), "{error}");
    assert!(
        error.contains("plaesy subagent log --name sub-still-running --follow"),
        "{error}"
    );
    assert!(!run_dir(repo.path(), name).exists());
}

#[test]
fn generated_subagent_names_are_unique_across_threads() {
    let names: Vec<_> = (0..8)
        .map(|_| std::thread::spawn(|| (0..32).map(|_| new_name()).collect::<Vec<_>>()))
        .flat_map(|worker| worker.join().expect("name worker"))
        .collect();
    let unique: std::collections::HashSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len());
    assert!(names.iter().all(|name| name.starts_with("sub-")));
}

#[test]
fn resume_candidates_use_latest_status_and_optional_name_filter() {
    let record = |name: &str, status: &str| serde_json::json!({"name": name, "status": status});
    let records = vec![
        record("sub-a", "queued"),
        record("sub-b", "running"),
        record("sub-a", "completed"),
    ];

    let all = resumable_runs(records.clone(), None);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0]["name"], "sub-b");
    assert_eq!(resumable_runs(records.clone(), Some("sub-b")).len(), 1);
    assert_eq!(resumable_runs(records, Some("sub-a")).len(), 0);

    let interrupted_resume = vec![record("sub-c", "resuming")];
    assert_eq!(resumable_runs(interrupted_resume, None).len(), 1);
}

#[test]
fn execute_with_provider_records_success_result_event_and_ledger() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-run-success";
    let worktree = dir(repo.path()).join(name);
    fs::create_dir_all(&worktree).expect("worktree dir");
    let request = RunRequest {
        repo: repo.path().to_owned(),
        name: name.to_owned(),
        task: "complete test task".to_owned(),
        provider: "subagent-test".to_owned(),
        timeout_ms: 1_000,
        max_tokens: 16,
        allow_writes: false,
        require_approval: false,
        web: false,
    };
    update_status(repo.path(), name, &request.task, &worktree, "running").expect("running");
    append_event(repo.path(), name, "started", &request.task).expect("started event");

    execute_with_provider(repo.path(), name, &request, &CompletedProvider).expect("execute");

    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result file"))
            .expect("result json");
    assert_eq!(result["status"], "completed");
    assert_eq!(result["text"], "task done");
    assert_eq!(
        list(repo.path()).expect("ledger").last().expect("record")["status"],
        "completed"
    );
    let events = fs::read_to_string(events_path(repo.path(), name)).expect("events");
    let events: Vec<serde_json::Value> = events
        .lines()
        .map(|line| serde_json::from_str(line).expect("event json"))
        .collect();
    assert_eq!(events[0]["event"], "started");
    assert_eq!(events[1]["event"], "completed");
}

#[test]
fn terminal_event_write_failure_does_not_skip_result_or_ledger_status() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-terminal-event-failure";
    let worktree = dir(repo.path()).join(name);
    fs::create_dir_all(&worktree).expect("worktree dir");
    fs::create_dir_all(events_path(repo.path(), name)).expect("event path directory");
    let request = RunRequest {
        repo: repo.path().to_owned(),
        name: name.to_owned(),
        task: "complete test task".to_owned(),
        provider: "subagent-test".to_owned(),
        timeout_ms: 1_000,
        max_tokens: 16,
        allow_writes: false,
        require_approval: false,
        web: false,
    };
    update_status(repo.path(), name, &request.task, &worktree, "running").expect("running");

    let error = execute_with_provider(repo.path(), name, &request, &CompletedProvider)
        .expect_err("event persistence failure is reported");
    assert!(error.to_string().contains("event gagal"));
    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result"))
            .expect("result json");
    assert_eq!(result["status"], "completed");
    assert_eq!(
        list(repo.path()).expect("ledger").last().expect("record")["status"],
        "completed"
    );
}

#[test]
fn run_records_missing_and_malformed_request_as_failed() {
    let repo = tempfile::tempdir().expect("repo");
    for (name, request) in [
        ("sub-missing-request", None),
        ("sub-malformed-request", Some("not json")),
    ] {
        let worktree = dir(repo.path()).join(name);
        fs::create_dir_all(&worktree).expect("worktree dir");
        update_status(repo.path(), name, "queued task", &worktree, "queued").expect("queued");
        if let Some(contents) = request {
            fs::write(request_path(repo.path(), name), contents).expect("bad request");
        }

        assert!(execute(repo.path(), name).is_err());
        let result: serde_json::Value =
            serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result"))
                .expect("result json");
        assert_eq!(result["status"], "failed", "{name}");
        let events = fs::read_to_string(events_path(repo.path(), name)).expect("events");
        assert!(events.contains("\"event\":\"failed\""), "{name}");
        assert_eq!(
            list(repo.path()).expect("ledger").last().expect("record")["status"],
            "failed",
            "{name}"
        );
    }
}

#[test]
fn run_records_failure_when_project_config_cannot_be_loaded() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-run-failure";
    let worktree = dir(repo.path()).join(name);
    fs::create_dir_all(&worktree).expect("worktree dir");
    fs::write(
        request_path(repo.path(), name),
        serde_json::to_vec(&RunRequest {
            repo: repo.path().to_owned(),
            name: name.to_owned(),
            task: "test task".to_owned(),
            provider: "unused".to_owned(),
            timeout_ms: 1_000,
            max_tokens: 16,
            allow_writes: false,
            require_approval: false,
            web: false,
        })
        .expect("request json"),
    )
    .expect("request");
    fs::create_dir_all(repo.path().join(".plaesy")).expect("settings dir");
    fs::write(repo.path().join(".plaesy/settings.json"), "not json").expect("bad settings");

    assert!(execute(repo.path(), name).is_err());
    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result file"))
            .expect("result json");
    assert_eq!(result["status"], "failed");
    let records = list(repo.path()).expect("ledger");
    assert_eq!(records.last().expect("failed record")["status"], "failed");
    let events = fs::read_to_string(events_path(repo.path(), name)).expect("events");
    assert!(events.contains("\"event\":\"started\""));
    assert!(events.contains("\"event\":\"failed\""));
}

#[test]
fn background_launch_setup_failure_persists_failed_run_artifacts() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-launch-failure";
    let worktree = dir(repo.path()).join(name);
    fs::create_dir_all(&worktree).expect("worktree dir");

    let error = launch_background(
        repo.path(),
        name,
        "test task",
        &worktree,
        0,
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "executable unavailable",
        )),
    )
    .expect_err("launch setup must fail");
    assert!(error.contains("executable unavailable"));

    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result"))
            .expect("result json");
    assert_eq!(result["status"], "failed");
    assert_eq!(
        list(repo.path()).expect("ledger").last().expect("record")["status"],
        "failed"
    );
    let events: Vec<serde_json::Value> = fs::read_to_string(events_path(repo.path(), name))
        .expect("events")
        .lines()
        .map(|line| serde_json::from_str(line).expect("event json"))
        .collect();
    assert_eq!(events[0]["event"], "failed");
}

#[test]
fn failed_run_writes_result_event_and_ledger_status() {
    let repo = tempfile::tempdir().expect("repo");
    let worktree = dir(repo.path()).join("sub-spawn-failure");
    fs::create_dir_all(&worktree).expect("run dir");

    fail_run(
        repo.path(),
        "sub-spawn-failure",
        "test task",
        &worktree,
        "spawn denied",
    )
    .expect("failure artifacts");

    let result: serde_json::Value = serde_json::from_slice(
        &fs::read(result_path(repo.path(), "sub-spawn-failure")).expect("result"),
    )
    .expect("result json");
    assert_eq!(result["status"], "failed");
    assert_eq!(result["text"], "spawn denied");
    assert!(
        fs::read_to_string(events_path(repo.path(), "sub-spawn-failure"))
            .expect("events")
            .contains("\"event\":\"failed\"")
    );
    assert_eq!(
        list(repo.path()).expect("ledger").last().expect("record")["status"],
        "failed"
    );
}

#[test]
fn resume_executable_lookup_failure_writes_failed_result_event_and_ledger() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-resume-lookup-failure";
    let worktree = dir(repo.path()).join(name);
    fs::create_dir_all(&worktree).expect("run dir");
    update_status(repo.path(), name, "task", &worktree, "queued").expect("queued");

    assert!(resume_one(
        repo.path(),
        name,
        "task",
        &worktree,
        Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "executable unavailable",
        )),
    )
    .is_err());

    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result"))
            .expect("result json");
    assert_eq!(result["status"], "failed");
    assert!(fs::read_to_string(events_path(repo.path(), name))
        .expect("events")
        .contains("\"event\":\"failed\""));
    assert_eq!(
        list(repo.path()).expect("ledger").last().expect("record")["status"],
        "failed"
    );
}

#[test]
fn wait_for_result_returns_terminal_results_and_times_out_without_cancelling() {
    use std::time::Duration;

    let temp = tempfile::tempdir().expect("tempdir");
    let run = "sub-test";
    fs::create_dir_all(run_dir(temp.path(), run)).expect("run dir");

    fs::write(
        result_path(temp.path(), run),
        serde_json::to_vec(&RunResult {
            status: "completed".to_owned(),
            text: "worker output".to_owned(),
        })
        .expect("serialize result"),
    )
    .expect("write result");
    let result = wait_for_result(temp.path(), run, Duration::from_millis(10)).expect("completed");
    assert_eq!(result.text, "worker output");

    fs::remove_file(result_path(temp.path(), run)).expect("remove result");
    let error = wait_for_result(temp.path(), run, Duration::from_millis(10))
        .expect_err("missing result must time out");
    assert!(error.contains(run), "{error}");
    assert!(!result_path(temp.path(), run).exists());
}

#[test]
fn resumed_child_appends_stdout_and_stderr_to_live_log() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-resume-log";
    fs::create_dir_all(run_dir(repo.path(), name)).expect("run dir");
    fs::write(log_path(repo.path(), name), "previous\\n").expect("previous log");

    let executable = dir(repo.path()).join("resume-child");
    fs::write(
        &executable,
        "#!/bin/sh\nprintf 'resumed-out\\n'; printf 'resumed-err\\n' >&2\n",
    )
    .expect("child script");
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&executable, fs::Permissions::from_mode(0o700)).expect("executable");

    let mut child = spawn_resume(&executable, repo.path(), name).expect("spawn shell fixture");
    assert!(child.wait().expect("child exit").success());
    let log = fs::read_to_string(log_path(repo.path(), name)).expect("log");
    assert!(log.starts_with("previous\\n"));
    assert!(log.contains("resumed-out"));
    assert!(log.contains("resumed-err"));
}

#[test]
fn resume_spawn_failure_writes_failed_result_event_and_ledger() {
    let repo = tempfile::tempdir().expect("repo");
    let name = "sub-resume-failure";
    let worktree = dir(repo.path()).join(name);
    fs::create_dir_all(&worktree).expect("run dir");
    update_status(repo.path(), name, "task", &worktree, "queued").expect("queued");
    let executable = repo.path().join("missing-child-executable");

    assert!(resume_one(repo.path(), name, "task", &worktree, Ok(executable)).is_err());

    let result: serde_json::Value =
        serde_json::from_slice(&fs::read(result_path(repo.path(), name)).expect("result"))
            .expect("result json");
    assert_eq!(result["status"], "failed");
    assert!(result["text"]
        .as_str()
        .unwrap_or_default()
        .contains("melanjutkan subagent"));
    let events = fs::read_to_string(events_path(repo.path(), name)).expect("events");
    assert!(events.contains("\"event\":\"failed\""));
    assert_eq!(
        list(repo.path()).expect("ledger").last().expect("record")["status"],
        "failed"
    );
}

#[test]
fn resume_spawn_failure_is_returned_without_starting_child() {
    let repo = tempfile::tempdir().expect("repo");
    let executable = repo.path().join("missing-child-executable");
    let error = spawn_resume(&executable, repo.path(), "sub-1").expect_err("spawn must fail");
    assert_eq!(error.kind(), std::io::ErrorKind::NotFound);
}

#[test]
fn live_log_reader_distinguishes_missing_file_from_read_error() {
    let repo = tempfile::tempdir().expect("repo");
    let missing = repo.path().join("missing.log");
    assert_eq!(read_live_log(&missing).expect("missing log is empty"), "");
    let directory = repo.path().join("directory.log");
    fs::create_dir(&directory).expect("log directory");
    assert!(read_live_log(&directory).is_err());
}

#[test]
fn appended_log_text_handles_new_text_and_truncated_log() {
    assert_eq!(appended_log_text("beforeafter", 6), ("after", 11));
    assert_eq!(appended_log_text("short", 10), ("short", 5));
}

#[test]
fn progress_events_are_persisted_as_jsonl() {
    let repo = tempfile::tempdir().expect("repo");
    fs::create_dir_all(dir(repo.path()).join("sub-1")).expect("run dir");
    append_event(repo.path(), "sub-1", "progress", "step 1").expect("event");
    let text = fs::read_to_string(events_path(repo.path(), "sub-1")).expect("events");
    let event: serde_json::Value = serde_json::from_str(text.trim()).expect("json event");
    assert_eq!(event["event"], "progress");
    assert_eq!(event["detail"], "step 1");
}

#[test]
fn list_returns_non_not_found_ledger_read_errors() {
    let repo = tempfile::tempdir().expect("repo");
    fs::create_dir_all(super::dir(repo.path()).join("runs.jsonl")).expect("ledger directory");
    assert!(super::list(repo.path()).is_err());
}

#[test]
fn lifecycle_records_are_appended_to_the_subagent_ledger() {
    let repo = tempfile::tempdir().expect("repo");
    let worktree = repo.path().join(".plaesy/subagents/sub-1");
    record(
        repo.path(),
        RunRecord {
            name: "sub-1".to_owned(),
            task: "uji".to_owned(),
            status: "running".to_owned(),
            worktree: worktree.clone(),
        },
    )
    .expect("record");
    let text = fs::read_to_string(dir(repo.path()).join("runs.jsonl")).expect("ledger");
    let value: serde_json::Value = serde_json::from_str(text.trim()).expect("json");
    assert_eq!(value["status"], "running");
    assert_eq!(value["name"], "sub-1");
}
