//! Unit tests for `tests` split out of `tasks_validate.rs`.
//! Kept as a separate file so they are easy to find; included via `#[path]`.

use super::*;

#[test]
fn build_and_doc_items_are_exempt_from_the_behaviour_rule() {
    let mut item = crate::checklist::Item {
        id: "x".into(),
        check: String::new(),
        run: "cargo test".into(),
        expected: "pass".into(),
        status: crate::checklist::Status::Pending,
        histories: Vec::new(),
        receipt: None,
        evidence: None,
    };
    assert!(!is_exempt(&item));
    item.evidence = Some("build".into());
    assert!(is_exempt(&item));
    item.evidence = Some("doc".into());
    assert!(is_exempt(&item));
    item.evidence = Some("other".into());
    assert!(!is_exempt(&item));
}

#[test]
fn a_plaesy_segment_counts_as_behaviour_evidence() {
    assert!(invokes_plaesy("cargo build && plaesy status"));
    assert!(invokes_plaesy("\"plaesy.exe\" validate"));
    assert!(!invokes_plaesy("go test ./..."));
}

#[test]
fn invokes_plaesy_accepts_cargo_test_runs() {
    assert!(invokes_plaesy("export PATH=\"$HOME/.cargo/bin:$PATH\" && cargo test --locked identity_policy 2>&1 | grep x"));
    assert!(!invokes_plaesy("cargo build --locked"));
    assert!(!invokes_plaesy("test -s docs/platform/audits/x.md"));
}

fn item(id: &str, run: &str, evidence: &str) -> crate::checklist::Item {
    crate::checklist::Item {
        id: id.into(),
        check: "check".into(),
        run: run.into(),
        expected: "pass".into(),
        status: crate::checklist::Status::Passed,
        histories: Vec::new(),
        receipt: None,
        evidence: Some(evidence.into()),
    }
}

fn list_of(items: Vec<crate::checklist::Item>) -> crate::checklist::Checklist {
    crate::checklist::Checklist {
        id: "t".into(),
        checklist: items,
    }
}

#[test]
fn doc_only_checklist_has_no_behaviour_evidence_and_cannot_reach_review() {
    let list = list_of(vec![item("c1", "test -s task.md", "doc")]);
    let gaps = behaviour_gaps(&list);
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(gaps[0].contains("no item invokes the plaesy binary"));
}

#[test]
fn build_only_checklist_without_plaesy_or_cargo_test_is_a_gap() {
    let list = list_of(vec![item("c1", "grep -q x file.rs", "build")]);
    assert!(!behaviour_gaps(&list).is_empty());
}

#[test]
fn one_plaesy_invocation_is_enough_next_to_doc_items() {
    let list = list_of(vec![
        item("c1", "test -s task.md", "doc"),
        item("c2", "plaesy tasks show x", "doc"),
    ]);
    assert!(behaviour_gaps(&list).is_empty());
}

#[test]
fn cargo_test_counts_as_behaviour_evidence_for_a_doc_item_set() {
    let list = list_of(vec![item("c1", "cargo test --locked x", "test")]);
    assert!(behaviour_gaps(&list).is_empty());
}

#[test]
fn a_non_exempt_item_without_plaesy_is_still_a_gap() {
    let list = list_of(vec![
        item("c1", "plaesy tasks show x", "doc"),
        item("c2", "grep -q x file.rs", "test"),
    ]);
    let gaps = behaviour_gaps(&list);
    assert_eq!(gaps.len(), 1, "{gaps:?}");
    assert!(gaps[0].contains("item c2 lacks behaviour-level evidence"));
}

#[test]
fn format_check_is_the_default_and_moves_nothing() {
    let temp = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    let tasks_dir = temp.path().join("tasks");
    let folder = tasks_dir.join("backlog").join("high_chore-a");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("task.md"),
        "---\nspec: demo\ntopic: a\ntitle: a\nstatus: backlog\n---\n\n# a\n",
    )
    .unwrap();
    std::fs::write(
        folder.join("issue.json"),
        r#"{"id":"high_chore-a","type":"task"}"#,
    )
    .unwrap();
    // The run command would create a file if the checklist were executed.
    let contracts = r#"{"id":"high_chore-a","checklist":[{"id":"c1","check":"ran","run":"echo ran > ran.txt","expected":"pass","status":"pending","evidence":"doc"}]}"#;
    std::fs::write(folder.join("contracts.json"), contracts).unwrap();

    let args = Args {
        task: None,
        run: false,
    };
    assert!(check_formats(&args, "", &tasks_dir).is_ok());
    assert!(folder.is_dir(), "task must stay in backlog");
    assert!(!tasks_dir.join("review").exists());
    assert!(
        !folder.join("ran.txt").exists(),
        "no checklist command may run"
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("contracts.json")).unwrap(),
        contracts,
        "contracts.json must not be rewritten"
    );
}

#[test]
fn format_check_fails_on_an_incomplete_task_without_moving_it() {
    let temp = tempfile::tempdir_in(std::fs::canonicalize(std::env::temp_dir()).unwrap()).unwrap();
    let tasks_dir = temp.path().join("tasks");
    let folder = tasks_dir.join("backlog").join("high_chore-b");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("task.md"),
        "---\nspec: demo\ntopic: b\ntitle: b\nstatus: backlog\n---\n\n# b\n",
    )
    .unwrap();
    // No issue.json and an empty checklist.
    std::fs::write(
        folder.join("contracts.json"),
        r#"{"id":"high_chore-b","checklist":[]}"#,
    )
    .unwrap();

    let args = Args {
        task: None,
        run: false,
    };
    assert!(check_formats(&args, "", &tasks_dir).is_err());
    assert!(folder.is_dir());
    assert!(!tasks_dir.join("review").exists());
}
