use super::*;

#[test]
fn session_lifecycle_allows_integrate_then_remove() {
    let integrated = transition(SessionState::Active, SessionEvent::Integrate).expect("integrate");
    assert_eq!(integrated, SessionState::Integrated);
    assert_eq!(
        transition(integrated, SessionEvent::Remove).expect("remove"),
        SessionState::Removed
    );
}

#[test]
fn removed_session_refuses_every_event() {
    assert!(transition(SessionState::Removed, SessionEvent::Integrate).is_err());
    assert!(transition(SessionState::Removed, SessionEvent::Remove).is_err());
}

#[test]
fn integrated_session_refuses_a_second_integrate() {
    assert!(transition(SessionState::Integrated, SessionEvent::Integrate).is_err());
}

#[test]
fn state_labels_round_trip() {
    for state in [
        SessionState::Active,
        SessionState::Integrated,
        SessionState::Removed,
    ] {
        assert_eq!(SessionState::parse(state.label()), Some(state));
    }
    assert_eq!(SessionState::parse("bogus"), None);
}

#[test]
fn session_id_rules() {
    assert!(validate_session_id("fix-login-2").is_ok());
    assert!(validate_session_id("").is_err());
    assert!(validate_session_id("Upper").is_err());
    assert!(validate_session_id("has space").is_err());
    assert!(validate_session_id("-lead").is_err());
    assert!(validate_session_id("trail-").is_err());
    assert!(validate_session_id(&"a".repeat(41)).is_err());
    assert!(validate_session_id(&"a".repeat(40)).is_ok());
}

#[test]
fn decide_applies_when_main_still_matches_base() {
    assert_eq!(decide(Some("b1"), Some("b1"), Some("s1")), Decision::Apply);
}

#[test]
fn decide_is_unchanged_when_main_already_has_session_version() {
    // Second integrate run after success: idempotent.
    assert_eq!(
        decide(Some("b1"), Some("s1"), Some("s1")),
        Decision::Unchanged
    );
    // Deleted in both places.
    assert_eq!(decide(Some("b1"), None, None), Decision::Unchanged);
}

#[test]
fn decide_conflicts_when_main_moved_away_from_base() {
    assert_eq!(
        decide(Some("b1"), Some("m2"), Some("s1")),
        Decision::Conflict
    );
    // Main edited a file the session deleted.
    assert_eq!(decide(Some("b1"), Some("m2"), None), Decision::Conflict);
}

#[test]
fn decide_applies_new_file_when_absent_in_main_and_base() {
    assert_eq!(decide(None, None, Some("s1")), Decision::Apply);
}

#[test]
fn decide_conflicts_when_main_created_same_path_meanwhile() {
    assert_eq!(decide(None, Some("m1"), Some("s1")), Decision::Conflict);
}

#[test]
fn change_budget_is_inclusive() {
    assert!(check_change_budget(3, 3).is_ok());
    assert_eq!(check_change_budget(4, 3), Err((4, 3)));
}
