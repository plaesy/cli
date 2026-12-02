use super::*;

fn pin(platform: Platform, actions: Vec<Action>) -> Pin {
    Pin {
        platform,
        actions,
        sandbox_root: "/sandbox".to_owned(),
    }
}

#[test]
fn os_automation_without_pin_refuses_everything() {
    for action in [Action::ReadFile, Action::WriteFile, Action::ListDir] {
        assert_eq!(
            decide(None, Platform::current(), action, true, true),
            Err(Refusal::NoPin)
        );
    }
}

#[test]
fn os_automation_refuses_other_platform_before_action_check() {
    let pinned = pin(Platform::Windows, vec![Action::ReadFile]);
    assert_eq!(
        decide(
            Some(&pinned),
            Some(Platform::Linux),
            Action::ReadFile,
            true,
            true
        ),
        Err(Refusal::PlatformNotPinned)
    );
    assert_eq!(
        decide(Some(&pinned), None, Action::ReadFile, true, true),
        Err(Refusal::PlatformNotPinned)
    );
}

#[test]
fn os_automation_refuses_action_not_in_pin() {
    let pinned = pin(Platform::Linux, vec![Action::ReadFile]);
    assert_eq!(
        decide(
            Some(&pinned),
            Some(Platform::Linux),
            Action::WriteFile,
            true,
            true
        ),
        Err(Refusal::ActionNotPinned)
    );
}

#[test]
fn os_automation_needs_external_effects_and_a_grant() {
    let pinned = pin(Platform::Linux, vec![Action::WriteFile]);
    assert_eq!(
        decide(
            Some(&pinned),
            Some(Platform::Linux),
            Action::WriteFile,
            true,
            false
        ),
        Err(Refusal::ExternalEffectsDisabled)
    );
    assert_eq!(
        decide(
            Some(&pinned),
            Some(Platform::Linux),
            Action::WriteFile,
            false,
            true
        ),
        Err(Refusal::GrantRequired)
    );
    assert_eq!(
        decide(
            Some(&pinned),
            Some(Platform::Linux),
            Action::WriteFile,
            true,
            true
        ),
        Ok(())
    );
}

#[test]
fn os_automation_grant_for_one_action_does_not_cover_another() {
    // A grant is only consulted after the pin check, and only for the action it names.
    let pinned = pin(Platform::Linux, vec![Action::ReadFile, Action::ListDir]);
    assert_eq!(
        decide(
            Some(&pinned),
            Some(Platform::Linux),
            Action::ListDir,
            false,
            true
        ),
        Err(Refusal::GrantRequired)
    );
    assert_eq!(Action::ListDir.grant_id(), "os.list_dir");
    assert_ne!(Action::ReadFile.grant_id(), Action::ListDir.grant_id());
}

#[test]
fn os_automation_parse_pin_accepts_a_full_pin() {
    // `sandbox_root` must be absolute on the host OS, so build it from the temp dir
    // (`/srv/...` is only absolute on Unix; on Windows it has no drive prefix).
    let root = std::env::temp_dir().join("srv-sandbox");
    let root_text = root.to_str().expect("utf-8 temp path");
    let text = serde_json::json!({
        "platform": "linux",
        "actions": ["read_file", "list_dir", "read_file"],
        "sandbox_root": root_text,
    })
    .to_string();
    let parsed = parse_pin(&text).unwrap();
    assert_eq!(parsed.platform, Platform::Linux);
    assert_eq!(parsed.actions, vec![Action::ReadFile, Action::ListDir]);
    assert_eq!(parsed.sandbox_root, root_text);
}

#[test]
fn os_automation_parse_pin_rejects_bad_fields() {
    assert!(parse_pin("not json").is_err());
    assert!(parse_pin(r#"{"actions":[],"sandbox_root":"/x"}"#).is_err());
    assert!(parse_pin(r#"{"platform":"beos","actions":[],"sandbox_root":"/x"}"#).is_err());
    assert!(parse_pin(r#"{"platform":"linux","actions":["rm_rf"],"sandbox_root":"/x"}"#).is_err());
    assert!(
        parse_pin(r#"{"platform":"linux","actions":"read_file","sandbox_root":"/x"}"#).is_err()
    );
    assert!(parse_pin(r#"{"platform":"linux","actions":[],"sandbox_root":"relative"}"#).is_err());
}

#[test]
fn os_automation_relative_paths_must_stay_below_the_root() {
    assert!(relative_path_ok("notes.txt"));
    assert!(relative_path_ok("dir/notes.txt"));
    assert!(!relative_path_ok(""));
    assert!(!relative_path_ok("../escape.txt"));
    assert!(!relative_path_ok("dir/../../escape.txt"));
    assert!(!relative_path_ok("./notes.txt"));
    assert!(!relative_path_ok("/etc/passwd"));
}
