use super::*;

fn hook(
    event: &str,
    command: &str,
    args: &[&str],
    on_failure: OnFailure,
    scope: Scope,
) -> HookSpec {
    HookSpec {
        event: event.to_owned(),
        command: command.to_owned(),
        args: args.iter().map(|a| (*a).to_owned()).collect(),
        timeout: Duration::from_secs(5),
        on_failure,
        scope,
    }
}

/// A command that succeeds, and one that fails, without a shell in the hook itself.
#[cfg(windows)]
fn ok_cmd() -> (&'static str, Vec<&'static str>) {
    ("cmd", vec!["/C", "exit", "0"])
}
#[cfg(windows)]
fn fail_cmd() -> (&'static str, Vec<&'static str>) {
    ("cmd", vec!["/C", "exit", "3"])
}
#[cfg(windows)]
fn slow_cmd() -> (&'static str, Vec<&'static str>) {
    ("cmd", vec!["/C", "ping", "-n", "6", "127.0.0.1"])
}
#[cfg(not(windows))]
fn ok_cmd() -> (&'static str, Vec<&'static str>) {
    ("sh", vec!["-c", "exit 0"])
}
#[cfg(not(windows))]
fn fail_cmd() -> (&'static str, Vec<&'static str>) {
    ("sh", vec!["-c", "exit 3"])
}
#[cfg(not(windows))]
fn slow_cmd() -> (&'static str, Vec<&'static str>) {
    ("sh", vec!["-c", "sleep 6"])
}

#[test]
fn parse_accepts_a_valid_hook_and_defaults_to_warn() {
    let value = serde_json::json!({
        "hooks": [{ "event": "decision.saved", "command": "notify", "args": ["{id}"], "timeout": "5s" }]
    });
    let hooks = parse_hooks(&value, Scope::User).expect("valid");
    assert_eq!(hooks.len(), 1);
    assert_eq!(hooks[0].on_failure, OnFailure::Warn);
    assert_eq!(hooks[0].timeout, Duration::from_secs(5));
}

#[test]
fn session_lifecycle_hooks_are_accepted_and_cannot_block() {
    for event in ["session.reset", "session.finalize"] {
        let hook = serde_json::json!({"hooks": [{"event": event, "command": "notify"}]});
        assert_eq!(
            parse_hooks(&hook, Scope::User).expect("valid")[0].event,
            event
        );
        let blocking = serde_json::json!({"hooks": [{"event": event, "command": "notify", "on_failure": "block"}]});
        assert!(parse_hooks(&blocking, Scope::User).is_err());
    }
}

#[test]
fn parse_rejects_unknown_events_bad_timeouts_and_misplaced_block() {
    let unknown = serde_json::json!({"hooks": [{"event": "nope", "command": "x"}]});
    assert!(parse_hooks(&unknown, Scope::User).is_err());

    let bad_timeout = serde_json::json!({"hooks": [{"event": "session.start", "command": "x", "timeout": "soon"}]});
    assert!(parse_hooks(&bad_timeout, Scope::User).is_err());

    let misplaced_block = serde_json::json!({"hooks": [{"event": "decision.saved", "command": "x", "on_failure": "block"}]});
    assert!(parse_hooks(&misplaced_block, Scope::User).is_err());

    let block_before_send = serde_json::json!({"hooks": [{"event": "message.before_send", "command": "x", "on_failure": "block"}]});
    assert_eq!(
        parse_hooks(&block_before_send, Scope::User).expect("ok")[0].on_failure,
        OnFailure::Block
    );
}

#[test]
fn missing_settings_have_no_hooks() {
    assert!(parse_hooks(&serde_json::Value::Null, Scope::Repo)
        .expect("ok")
        .is_empty());
    let dir = tempfile::tempdir().expect("tempdir");
    assert_eq!(
        read_settings(&dir.path().join("absent.json")),
        serde_json::Value::Null
    );
}

#[test]
fn fingerprint_changes_when_the_hook_changes() {
    let base = hook(
        "decision.saved",
        "notify",
        &["{id}"],
        OnFailure::Warn,
        Scope::Repo,
    );
    let same = base.clone();
    assert_eq!(fingerprint(&base), fingerprint(&same));

    let other_arg = hook(
        "decision.saved",
        "notify",
        &["{title}"],
        OnFailure::Warn,
        Scope::Repo,
    );
    assert_ne!(fingerprint(&base), fingerprint(&other_arg));

    let other_mode = hook(
        "decision.saved",
        "notify",
        &["{id}"],
        OnFailure::Block,
        Scope::Repo,
    );
    assert_ne!(fingerprint(&base), fingerprint(&other_mode));
}

#[test]
fn repo_hooks_need_approval_and_user_hooks_do_not() {
    let repo = hook("session.start", "notify", &[], OnFailure::Warn, Scope::Repo);
    let user = hook("session.start", "notify", &[], OnFailure::Warn, Scope::User);
    assert!(!is_trusted(&repo, &[]));
    assert!(is_trusted(&repo, &[fingerprint(&repo)]));
    assert!(is_trusted(&user, &[]));
}

#[test]
fn expand_replaces_placeholders_in_one_pass() {
    let mut data = BTreeMap::new();
    data.insert("id".to_owned(), "{title}".to_owned());
    data.insert("title".to_owned(), "x".to_owned());
    let out = expand_args(
        &[
            "id={id}".to_owned(),
            "{unknown}".to_owned(),
            "tanpa".to_owned(),
        ],
        &data,
    );
    assert_eq!(
        out,
        vec!["id={title}", "{unknown}", "tanpa"],
        "a value is not expanded again"
    );
}

#[test]
fn run_succeeds_and_reports_failure_and_timeout() {
    let (cmd, args) = ok_cmd();
    assert!(run(
        &hook("session.start", cmd, &args, OnFailure::Warn, Scope::User),
        &BTreeMap::new()
    )
    .is_ok());

    let (cmd, args) = fail_cmd();
    assert!(run(
        &hook("session.start", cmd, &args, OnFailure::Warn, Scope::User),
        &BTreeMap::new()
    )
    .is_err());

    let (cmd, args) = slow_cmd();
    let mut slow = hook("session.start", cmd, &args, OnFailure::Warn, Scope::User);
    slow.timeout = Duration::from_millis(300);
    let err = run(&slow, &BTreeMap::new()).expect_err("must time out");
    assert!(err.contains("timed out"), "error was: {err}");
}

#[test]
#[cfg(not(windows))]
fn transform_hook_rejects_output_over_one_megabyte() {
    let transform = hook(
        "transform_llm_output",
        "sh",
        &["-c", "head -c 1000001 /dev/zero"],
        OnFailure::Warn,
        Scope::User,
    );
    let error = run_capture(&transform, &BTreeMap::new()).expect_err("oversized output rejected");
    assert!(error.contains("output exceeds 1MB"), "error was: {error}");
}

#[test]
#[cfg(not(windows))]
fn transform_hook_timeout_is_enforced_when_descendant_keeps_pipes_open() {
    let mut transform = hook(
        "transform_llm_output",
        "sh",
        &["-c", "sleep 6 & exit 0"],
        OnFailure::Warn,
        Scope::User,
    );
    transform.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let error = run_capture(&transform, &BTreeMap::new()).expect_err("descendant holds pipes");
    assert!(error.contains("timed out"), "error was: {error}");
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
#[cfg(unix)]
fn transform_hook_timeout_kills_descendants_that_keep_pipes_open() {
    let dir = tempfile::tempdir().expect("tempdir");
    let pid_file = dir.path().join("descendant.pid");
    let script = format!(
        "sleep 30 & child=$!; printf '%s' \"$child\" > {}; wait \"$child\"",
        pid_file.display()
    );
    let mut transform = hook(
        "transform_llm_output",
        "sh",
        &["-c", &script],
        OnFailure::Warn,
        Scope::User,
    );
    transform.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let error = run_capture(&transform, &BTreeMap::new()).expect_err("hook must time out");
    assert!(error.contains("timed out"), "error was: {error}");
    assert!(started.elapsed() < Duration::from_secs(2));

    let pid = std::fs::read_to_string(pid_file)
        .expect("descendant pid file")
        .parse::<libc::pid_t>()
        .expect("descendant pid");
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        let status = unsafe { libc::kill(pid, 0) };
        if status != 0 {
            assert_eq!(
                std::io::Error::last_os_error().raw_os_error(),
                Some(libc::ESRCH)
            );
            break;
        }
        let proc_stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))
            .expect("live descendant proc stat");
        if proc_stat.contains(") Z ") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "descendant {pid} still runs: {proc_stat}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
#[cfg(not(windows))]
fn transform_hook_timeout_is_enforced_when_child_does_not_read_stdin() {
    let mut transform = hook(
        "transform_llm_output",
        "sh",
        &["-c", "sleep 6"],
        OnFailure::Warn,
        Scope::User,
    );
    transform.timeout = Duration::from_millis(300);
    let started = Instant::now();
    let error = run_capture(&transform, &BTreeMap::new()).expect_err("hook must time out");
    assert!(error.contains("timed out"), "error was: {error}");
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[test]
fn block_transform_failure_is_returned_without_replacing_original_text() {
    let (cmd, args) = fail_cmd();
    let block = hook(
        "transform_tool_result",
        cmd,
        &args,
        OnFailure::Block,
        Scope::User,
    );
    let original = "trusted tool result";
    let result = transform_text_with_block(
        std::slice::from_ref(&block),
        &[],
        "transform_tool_result",
        &BTreeMap::new(),
        original,
    );
    let Err((warning, warnings)) = result else {
        panic!("block hook failure must be returned");
    };
    assert!(warning.contains("exited"));
    assert!(warnings.is_empty());
}

#[test]
fn warn_hook_failure_is_a_warning_and_block_hook_stops_the_send() {
    let (cmd, args) = fail_cmd();
    let warn = hook(
        "message.before_send",
        cmd,
        &args,
        OnFailure::Warn,
        Scope::User,
    );
    let out = fire(
        std::slice::from_ref(&warn),
        &[],
        "message.before_send",
        &BTreeMap::new(),
    );
    assert_eq!(out.warnings.len(), 1);
    assert!(out.blocked.is_none());

    let block = hook(
        "message.before_send",
        cmd,
        &args,
        OnFailure::Block,
        Scope::User,
    );
    let out = fire(
        std::slice::from_ref(&block),
        &[],
        "message.before_send",
        &BTreeMap::new(),
    );
    assert!(out.blocked.is_some());
}

#[test]
fn untrusted_repo_hook_is_skipped_and_its_fingerprint_is_reported() {
    let (cmd, args) = ok_cmd();
    let repo = hook("session.start", cmd, &args, OnFailure::Warn, Scope::Repo);
    let out = fire(
        std::slice::from_ref(&repo),
        &[],
        "session.start",
        &BTreeMap::new(),
    );
    assert_eq!(out.warnings.len(), 1);
    assert!(out.warnings[0].contains(&fingerprint(&repo)));
}

#[test]
fn fire_only_runs_hooks_of_the_named_event() {
    let (cmd, args) = fail_cmd();
    let other = hook("session.end", cmd, &args, OnFailure::Block, Scope::User);
    let out = fire(
        std::slice::from_ref(&other),
        &[],
        "session.start",
        &BTreeMap::new(),
    );
    assert_eq!(out, Outcome::default());
}
