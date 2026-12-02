use crate::{Link, LinkSet, PlaesyStatus, StatusMap, StatusPair};

#[test]
fn status_names_round_trip() {
    for status in PlaesyStatus::ALL {
        assert_eq!(PlaesyStatus::parse(status.as_str()), Some(status));
    }
    assert_eq!(PlaesyStatus::parse("selesai"), None);
}

#[test]
fn status_map_maps_both_ways() {
    let map = StatusMap::new(vec![StatusPair {
        plaesy: PlaesyStatus::Doing,
        external: "In Progress".to_owned(),
    }])
    .expect("peta valid");
    assert_eq!(map.external_for(PlaesyStatus::Doing), Some("In Progress"));
    assert_eq!(map.plaesy_for("In Progress"), Some(PlaesyStatus::Doing));
    assert_eq!(map.external_for(PlaesyStatus::Done), None);
    assert_eq!(map.plaesy_for("Done"), None);
}

#[test]
fn status_map_rejects_duplicates_and_blank_values() {
    let dup_plaesy = StatusMap::new(vec![
        StatusPair {
            plaesy: PlaesyStatus::Done,
            external: "a".to_owned(),
        },
        StatusPair {
            plaesy: PlaesyStatus::Done,
            external: "b".to_owned(),
        },
    ]);
    assert!(dup_plaesy.is_err());
    let dup_external = StatusMap::new(vec![
        StatusPair {
            plaesy: PlaesyStatus::Done,
            external: "a".to_owned(),
        },
        StatusPair {
            plaesy: PlaesyStatus::Doing,
            external: "a".to_owned(),
        },
    ]);
    assert!(dup_external.is_err());
    let blank = StatusMap::new(vec![StatusPair {
        plaesy: PlaesyStatus::Done,
        external: " ".to_owned(),
    }]);
    assert!(blank.is_err());
}

#[test]
fn link_set_refuses_a_task_linked_twice() {
    let link = |id: &str| Link {
        plaesy_task_id: "task-1".to_owned(),
        external_id: id.to_owned(),
    };
    assert!(LinkSet::new(vec![link("x"), link("y")]).is_err());
    let set = LinkSet::new(vec![link("x")]).expect("satu tautan valid");
    assert_eq!(set.external_for("task-1"), Some("x"));
    assert_eq!(set.external_for("task-2"), None);
}
