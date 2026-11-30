use std::{fs, process::Command};
use tempfile::tempdir;

fn run_scan(root: &std::path::Path, json: bool) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_plaesy"));
    command.args(["security", "scan", "--root"]).arg(root);
    if json {
        command.arg("--json");
    }
    command.output().expect("run plaesy security scan")
}

#[test]
fn text_and_json_redact_secrets_and_fail_on_policy_violations() {
    let root = tempdir().expect("temporary project");
    let secret = "synthetic-secret-value-that-must-never-appear";
    fs::write(
        root.path().join("AGENTS.md"),
        format!("api_key: {secret}\nhooks: bash -c $INPUT\n"),
    )
    .expect("write synthetic config");

    for json in [false, true] {
        let output = run_scan(root.path(), json);
        assert_eq!(output.status.code(), Some(1));
        let stdout = String::from_utf8(output.stdout).expect("UTF-8 stdout");
        let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
        assert!(!stdout.contains(secret));
        assert!(!stderr.contains(secret));
        assert!(stdout.contains("SEC001"));
        assert!(stdout.contains("HOOK001"));
        if json {
            let findings: serde_json::Value = serde_json::from_str(&stdout).expect("JSON findings");
            assert_eq!(
                findings[0]["message"],
                "secret-like value detected; value redacted"
            );
        } else {
            assert!(stdout.contains("value redacted"));
        }
    }
}

#[test]
fn benign_configuration_has_no_policy_violation() {
    let root = tempdir().expect("temporary project");
    fs::write(
        root.path().join("AGENTS.md"),
        "Use the token budget carefully.\nPrefer scoped permissions.\n",
    )
    .expect("write benign config");
    let output = run_scan(root.path(), false);
    assert!(output.status.success());
    assert!(String::from_utf8_lossy(&output.stdout).contains("No agent configuration findings."));
}
