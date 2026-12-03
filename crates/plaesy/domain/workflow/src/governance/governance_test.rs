use super::*;

fn handoff(key: &str, task: &str, from: &str, to: &str) -> Record {
    Record::Handoff {
        key: key.to_owned(),
        task: task.to_owned(),
        run: "run-1".to_owned(),
        from: from.to_owned(),
        to: to.to_owned(),
        summary: "reviewed the diff".to_owned(),
        artifacts: vec!["out/report.md".to_owned()],
    }
}

#[test]
fn unknown_assignee_is_blocked_with_a_reason() {
    assert_eq!(resolve_assignee(true), AssignOutcome::Assigned);
    assert_eq!(
        resolve_assignee(false),
        AssignOutcome::Blocked {
            reason: "unknown_assignee"
        }
    );
}

#[test]
fn admission_key_is_idempotent_and_returns_the_stored_run() {
    let first = plan_admission(&[], "req-7", "t-1", "run-req-7").expect("plan");
    assert_eq!(
        first,
        Admit::Created {
            run: "run-req-7".to_owned()
        }
    );
    let stored = vec![Record::Admission {
        key: "req-7".to_owned(),
        task: "t-1".to_owned(),
        run: "run-req-7".to_owned(),
        by: "op".to_owned(),
    }];
    // A retry with the same key and task admits nothing new.
    let retry = plan_admission(&stored, "req-7", "t-1", "run-other").expect("plan retry");
    assert_eq!(
        retry,
        Admit::Existing {
            run: "run-req-7".to_owned()
        }
    );
}

#[test]
fn admission_key_reused_for_another_task_is_refused() {
    let stored = vec![Record::Admission {
        key: "req-7".to_owned(),
        task: "t-1".to_owned(),
        run: "run-req-7".to_owned(),
        by: "op".to_owned(),
    }];
    assert_eq!(
        plan_admission(&stored, "req-7", "t-2", "run-x"),
        Err(GovernanceError::KeyReuse {
            key: "req-7".to_owned()
        })
    );
}

#[test]
fn keys_must_be_safe_identifiers() {
    assert!(validate_key("req.7_a-b").is_ok());
    assert_eq!(validate_key(""), Err(GovernanceError::InvalidKey));
    assert_eq!(validate_key("a|b"), Err(GovernanceError::InvalidKey));
    assert_eq!(validate_key("a b"), Err(GovernanceError::InvalidKey));
    assert_eq!(
        validate_key(&"k".repeat(MAX_KEY_LEN + 1)),
        Err(GovernanceError::InvalidKey)
    );
}

#[test]
fn handoff_is_recorded_once_per_key() {
    let record = handoff("h-1", "t-1", "alice", "bob");
    assert_eq!(plan_handoff(&[], &record), Ok(HandoffOutcome::Recorded));
    let stored = vec![record.clone()];
    assert_eq!(plan_handoff(&stored, &record), Ok(HandoffOutcome::Existing));
}

#[test]
fn handoff_key_reused_for_another_task_is_refused() {
    let stored = vec![handoff("h-1", "t-1", "alice", "bob")];
    let other = handoff("h-1", "t-2", "alice", "bob");
    assert_eq!(
        plan_handoff(&stored, &other),
        Err(GovernanceError::KeyReuse {
            key: "h-1".to_owned()
        })
    );
}

#[test]
fn handoff_shape_is_validated() {
    assert_eq!(
        validate_handoff(&handoff("h-1", "t-1", "alice", "alice")),
        Err(GovernanceError::SelfHandoff)
    );
    let mut empty_summary = handoff("h-1", "t-1", "alice", "bob");
    if let Record::Handoff { summary, .. } = &mut empty_summary {
        summary.clear();
    }
    assert_eq!(
        validate_handoff(&empty_summary),
        Err(GovernanceError::EmptyField("summary"))
    );
    for bad in ["/etc/passwd", "../secret", "a/../../b", "C:\\x", ""] {
        let mut record = handoff("h-1", "t-1", "alice", "bob");
        if let Record::Handoff { artifacts, .. } = &mut record {
            *artifacts = vec![bad.to_owned()];
        }
        assert!(
            matches!(
                validate_handoff(&record),
                Err(GovernanceError::UnsafeArtifact { .. })
            ),
            "artifact {bad:?} must be refused"
        );
    }
}

#[test]
fn same_card_review_needs_no_second_task() {
    assert_eq!(validate_review("t-1", &ReviewShape::SameCard, &[]), Ok(()));
}

#[test]
fn downstream_review_must_depend_on_the_work_task() {
    let shape = ReviewShape::Downstream {
        review_task: "t-1-review".to_owned(),
    };
    assert_eq!(validate_review("t-1", &shape, &["t-1".to_owned()]), Ok(()));
    assert_eq!(
        validate_review("t-1", &shape, &["t-9".to_owned()]),
        Err(GovernanceError::ReviewMissingDependency {
            work_task: "t-1".to_owned()
        })
    );
    let itself = ReviewShape::Downstream {
        review_task: "t-1".to_owned(),
    };
    assert_eq!(
        validate_review("t-1", &itself, &["t-1".to_owned()]),
        Err(GovernanceError::ReviewIsWorkTask)
    );
}

#[test]
fn records_round_trip_as_single_line_json() {
    let record = Record::Handoff {
        key: "h-1".to_owned(),
        task: "t-1".to_owned(),
        run: "run-1".to_owned(),
        from: "alice".to_owned(),
        to: "bob".to_owned(),
        summary: "line one\nline two | with a pipe".to_owned(),
        artifacts: vec![],
    };
    let payload = encode(&record);
    assert!(!payload.contains('\n'));
    assert_eq!(decode(&payload), Ok(record));
    assert!(matches!(
        decode("not json"),
        Err(GovernanceError::Decode { .. })
    ));
}
