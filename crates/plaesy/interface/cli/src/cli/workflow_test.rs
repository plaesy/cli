use super::*;

fn base() -> &'static Path {
    Path::new("/spec")
}

#[cfg(windows)]
fn absolute_program() -> &'static str {
    r"C:\Tools\tool.exe"
}

#[cfg(not(windows))]
fn absolute_program() -> &'static str {
    "/usr/bin/tool"
}

#[test]
fn workflow_spec_parses_stages_and_criteria() {
    let text = format!(
        r#"{{"name":"wf","stages":[{{"id":"revision","program":"{}","args":["--version"],"timeout_secs":5,"idempotent":true}}],"criteria":[{{"id":"C1","stage":"revision","field":"exit","expected":"0"}}]}}"#,
        absolute_program().replace('\\', "\\\\")
    );
    let spec = parse_spec(&text, base()).unwrap();
    assert_eq!(spec.name, "wf");
    assert_eq!(spec.stages.len(), 1);
    assert!(spec.stages[0].0.idempotent);
    assert_eq!(spec.stages[0].1.timeout, Duration::from_secs(5));
    assert_eq!(spec.criteria[0].field, Field::Exit);
}

#[test]
fn workflow_spec_defaults_to_not_idempotent_and_default_timeout() {
    let text = format!(
        r#"{{"name":"wf","stages":[{{"id":"s","program":"{}"}}]}}"#,
        absolute_program().replace('\\', "\\\\")
    );
    let spec = parse_spec(&text, base()).unwrap();
    assert!(
        !spec.stages[0].0.idempotent,
        "idempotent must be an explicit opt-in"
    );
    assert_eq!(
        spec.stages[0].1.timeout,
        Duration::from_secs(DEFAULT_TIMEOUT_SECS)
    );
    assert!(spec.criteria.is_empty());
}

#[test]
fn workflow_spec_refuses_relative_program_path() {
    let text = r#"{"name":"wf","stages":[{"id":"s","program":"git"}]}"#;
    let error = parse_spec(text, base()).unwrap_err();
    assert!(error.contains("absolute path"), "{error}");
}

#[test]
fn workflow_spec_refuses_criterion_on_unknown_stage_and_field() {
    let text = format!(
        r#"{{"name":"wf","stages":[{{"id":"s","program":"{}"}}],"criteria":[{{"id":"C","stage":"nope","field":"exit","expected":"0"}}]}}"#,
        absolute_program().replace('\\', "\\\\")
    );
    assert!(parse_spec(&text, base())
        .unwrap_err()
        .contains("unknown stage"));
    let text = format!(
        r#"{{"name":"wf","stages":[{{"id":"s","program":"{}"}}],"criteria":[{{"id":"C","stage":"s","field":"stdout_contains","expected":"x"}}]}}"#,
        absolute_program().replace('\\', "\\\\")
    );
    assert!(parse_spec(&text, base())
        .unwrap_err()
        .contains("unknown field"));
}

#[test]
fn workflow_spec_refuses_duplicate_stage_ids_and_bad_types() {
    let program = absolute_program().replace('\\', "\\\\");
    let dup = format!(
        r#"{{"name":"wf","stages":[{{"id":"s","program":"{program}"}},{{"id":"s","program":"{program}"}}]}}"#
    );
    assert!(parse_spec(&dup, base()).unwrap_err().contains("duplicate"));
    let bad = format!(
        r#"{{"name":"wf","stages":[{{"id":"s","program":"{program}","timeout_secs":0}}]}}"#
    );
    assert!(parse_spec(&bad, base())
        .unwrap_err()
        .contains("timeout_secs"));
    assert!(parse_spec("not json", base()).is_err());
}
