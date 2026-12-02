use super::*;

#[test]
fn role_matrix_matches_the_rules() {
    assert!(!Role::Viewer.allows(Action::Edit));
    assert!(!Role::Viewer.allows(Action::ChangeStatus));
    assert!(!Role::Viewer.allows(Action::LogTime));
    assert!(!Role::Viewer.allows(Action::ManageProject));
    assert!(Role::Member.allows(Action::Edit));
    assert!(Role::Member.allows(Action::ChangeStatus));
    assert!(Role::Member.allows(Action::LogTime));
    assert!(!Role::Member.allows(Action::ManageProject));
    assert!(Role::Manager.allows(Action::ManageProject));
}

#[test]
fn require_reports_the_denied_role_and_action() {
    assert_eq!(
        Role::Viewer.require(Action::LogTime),
        Err(PortfolioError::Forbidden {
            role: Role::Viewer,
            action: Action::LogTime,
        })
    );
}

#[test]
fn allowed_transitions_are_exactly_the_documented_ones() {
    let all = [
        Status::Todo,
        Status::InProgress,
        Status::Done,
        Status::Cancelled,
    ];
    let allowed = [
        (Status::Todo, Status::InProgress),
        (Status::Todo, Status::Cancelled),
        (Status::InProgress, Status::Done),
        (Status::InProgress, Status::Todo),
        (Status::InProgress, Status::Cancelled),
        (Status::Done, Status::InProgress),
        (Status::Cancelled, Status::Todo),
    ];
    for from in all {
        for to in all {
            let expected = allowed.contains(&(from, to));
            assert_eq!(from.transition(to).is_ok(), expected, "{from} -> {to}");
        }
    }
}

#[test]
fn labels_round_trip_and_unknown_names_are_none() {
    for status in [
        Status::Todo,
        Status::InProgress,
        Status::Done,
        Status::Cancelled,
    ] {
        assert_eq!(Status::parse(status.label()), Some(status));
    }
    assert_eq!(Status::parse("selesai"), None);
    assert_eq!(Role::parse("manager"), Some(Role::Manager));
    assert_eq!(Role::parse("admin"), None);
}
