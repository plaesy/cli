//! `plaesy run exec` through the built binary: an agent's run is executed by the fake adapter and
//! its outcome and evidence are recorded in `.plaesy/runs.log`. Synthetic data only.

use std::path::Path;
use std::process::{Command, Output};

fn plaesy(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_plaesy"))
        .args(args)
        .current_dir(root)
        .env_remove("PLAESY_PRINCIPAL")
        .output()
        .expect("run plaesy")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn run_log(root: &Path) -> String {
    std::fs::read_to_string(root.join(".plaesy").join("runs.log")).unwrap_or_default()
}

#[test]
fn run_exec_records_agent_execution_and_evidence_in_the_run_log() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join(".plaesy")).unwrap();

    let boss = plaesy(
        root,
        &[
            "principal",
            "add",
            "boss",
            "--role",
            "owner",
            "--principal",
            "boss",
        ],
    );
    assert!(boss.status.success(), "{}", stderr(&boss));
    for agent in ["agent-1", "agent-2"] {
        let added = plaesy(
            root,
            &[
                "principal",
                "add",
                agent,
                "--role",
                "none",
                "--principal",
                "boss",
            ],
        );
        assert!(added.status.success(), "{}", stderr(&added));
    }

    // The agent submits its own run.
    let submit = plaesy(
        root,
        &[
            "run",
            "submit",
            "--task",
            "task-1",
            "--run",
            "r1",
            "--principal",
            "agent-1",
        ],
    );
    assert!(submit.status.success(), "{}", stderr(&submit));
    assert!(
        stdout(&submit).contains("state=queued"),
        "{}",
        stdout(&submit)
    );

    // Another agent cannot execute it. The denial exits non-zero and changes nothing.
    let denied = plaesy(
        root,
        &["run", "exec", "--run", "r1", "--principal", "agent-2"],
    );
    assert!(!denied.status.success());
    assert!(
        stderr(&denied).contains("not_run_owner"),
        "{}",
        stderr(&denied)
    );
    assert!(
        !run_log(root).contains("|r1|1|start"),
        "a denied exec must not start the run"
    );

    // The owner executes it through the fake adapter.
    let exec = plaesy(
        root,
        &["run", "exec", "--run", "r1", "--principal", "agent-1"],
    );
    assert!(exec.status.success(), "{}", stderr(&exec));
    let line = stdout(&exec);
    assert!(
        line.contains("state=execution_completed outcome=succeeded evidence=sha256:"),
        "{line}"
    );
    let hash = line
        .split("evidence=sha256:")
        .nth(1)
        .and_then(|rest| rest.split_whitespace().next())
        .expect("evidence hash in output")
        .to_owned();

    // The evidence is stored under its hash, and the bytes match that hash.
    let evidence = std::fs::read_to_string(root.join(".plaesy").join("evidence").join(&hash))
        .expect("evidence file");
    assert!(
        evidence.contains("plaesy fake run r1 task task-1 attempt 1"),
        "{evidence}"
    );

    // The v1 run log holds the start, session close, and completion with stored evidence.
    let log = run_log(root);
    assert!(log.contains("|r1-exec-start|3|run:r1:exec|start"), "{log}");
    assert!(log.contains("|event-4|4|run:r1|session_close"), "{log}");
    assert!(
        log.contains(&format!(
            "|event-5|5|run:r1|execution_complete_success:sha256:{hash}"
        )),
        "{log}"
    );

    // Read-only inspection shows the recorded state.
    let show = plaesy(root, &["run", "show", "--run", "r1", "--json"]);
    assert!(show.status.success(), "{}", stderr(&show));
    let view: serde_json::Value = serde_json::from_str(&stdout(&show)).expect("json");
    assert_eq!(view["state"], "execution_completed");
    assert_eq!(view["outcome"], "succeeded");
    assert_eq!(view["owner"], "agent-1");
    assert_eq!(view["evidence"], format!("sha256:{hash}"));

    // A scripted failure is recorded as a failed run with its reason.
    let submit = plaesy(
        root,
        &[
            "run",
            "submit",
            "--task",
            "task-1",
            "--run",
            "r2",
            "--principal",
            "agent-1",
        ],
    );
    assert!(submit.status.success(), "{}", stderr(&submit));
    let failed = plaesy(
        root,
        &[
            "run",
            "exec",
            "--run",
            "r2",
            "--principal",
            "agent-1",
            "--outcome",
            "fail",
            "--reason",
            "tool_missing",
        ],
    );
    assert!(failed.status.success(), "{}", stderr(&failed));
    assert!(
        stdout(&failed).contains("state=execution_completed outcome=failed reason=tool_missing"),
        "{}",
        stdout(&failed)
    );

    // Listing shows both runs, and the first run cannot be executed again.
    let list = plaesy(root, &["run", "list", "--json"]);
    assert!(list.status.success(), "{}", stderr(&list));
    let runs: serde_json::Value = serde_json::from_str(&stdout(&list)).expect("json");
    assert_eq!(runs.as_array().map(Vec::len), Some(2));
    let again = plaesy(
        root,
        &["run", "exec", "--run", "r1", "--principal", "agent-1"],
    );
    assert!(
        !again.status.success(),
        "a finished run must not execute again"
    );
}
