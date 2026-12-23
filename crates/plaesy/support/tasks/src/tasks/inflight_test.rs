//! Unit tests for `tests` split out of `inflight.rs`.
//! Kept as a separate file so they are easy to find; included via `#[path]`.

use super::*;

fn task(status: Status, name: &str) -> TaskRef {
    TaskRef {
        topic: String::new(),
        spec: "auth".into(),
        status,
        name: name.into(),
        title: "T".into(),
        phase: String::new(),
    }
}

#[test]
fn only_todo_and_doing_are_rendered() {
    let refs = [task(Status::Done, "a"), task(Status::Doing, "b")];
    assert_eq!(render_in_flight(&refs), "- [auth] b (doing): T\n");
    assert_eq!(render_in_flight(&[]), "- none\n");
}

#[test]
fn replace_keeps_the_rest_of_the_file() {
    let content = "# Ctx\n\n## In-Flight Tasks\n- old\n\n## Next\nkeep me\n";
    let out = replace_section(content, IN_FLIGHT_HEADING, "- new\n");
    assert_eq!(
        out,
        "# Ctx\n\n## In-Flight Tasks\n- new\n\n## Next\nkeep me\n"
    );
}

#[test]
fn missing_heading_is_appended() {
    let out = replace_section("# Ctx\n", IN_FLIGHT_HEADING, "- none\n");
    assert_eq!(out, "# Ctx\n\n## In-Flight Tasks\n- none\n");
}

#[test]
fn crlf_endings_are_preserved() {
    let out = replace_section(
        "# Ctx\r\n## In-Flight Tasks\r\n- old\r\n",
        IN_FLIGHT_HEADING,
        "- new\n",
    );
    assert!(out.contains("\r\n"));
    assert!(!out.replace("\r\n", "").contains('\r'));
}

#[test]
fn sync_updates_only_in_flight_section_and_is_idempotent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("context.md");
    std::fs::write(
        &path,
        "# Context\n\nManual notes stay here.\n\n## In-Flight Tasks\n- stale\n\n## Decisions\nKeep this section.\n",
    )
    .unwrap();
    let refs = [task(Status::Doing, "active-task")];

    assert!(sync_in_flight(dir.path(), &refs).unwrap());
    let updated = std::fs::read_to_string(&path).unwrap();
    assert!(updated.contains("Manual notes stay here."));
    assert!(updated.contains("- [auth] active-task (doing): T"));
    assert!(updated.contains("## Decisions\nKeep this section."));
    assert!(!sync_in_flight(dir.path(), &refs).unwrap());
    assert_eq!(std::fs::read_to_string(path).unwrap(), updated);
}

#[test]
fn sync_does_not_create_missing_context_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("context.md");

    assert!(sync_in_flight(dir.path(), &[]).is_err());
    assert!(!path.exists());
}
