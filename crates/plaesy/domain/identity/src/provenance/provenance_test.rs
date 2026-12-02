use super::*;

fn scope() -> Vec<String> {
    vec!["notes".to_owned()]
}

fn item(id: &str, origin: Origin, scan: Scan, declared: Option<&str>) -> Provenance {
    Provenance::ingest(
        id,
        "profile-a",
        "vault/src-1",
        "notes/a.md:1-9",
        "agent-1",
        origin,
        100,
        scan,
        declared,
        &scope(),
    )
}

fn imported() -> Origin {
    Origin::Imported {
        adapter: "skills-hub".to_owned(),
    }
}

#[test]
fn provenance_ingest_trust_depends_on_origin_and_scan_not_on_declared_trust() {
    assert_eq!(
        item("i1", Origin::Owner, Scan::Clean, None).trust,
        Trust::Owner
    );
    assert_eq!(
        item("i2", Origin::Attended, Scan::Clean, None).trust,
        Trust::Pending
    );
    assert_eq!(
        item("i3", Origin::Background, Scan::NotScanned, None).trust,
        Trust::Pending
    );
    assert_eq!(
        item("i4", imported(), Scan::Clean, None).trust,
        Trust::Pending
    );
    assert_eq!(
        item("i5", imported(), Scan::Flagged, None).trust,
        Trust::Quarantined
    );
    assert_eq!(
        item("i6", Origin::Owner, Scan::Blocked, None).trust,
        Trust::Denied
    );
}

#[test]
fn provenance_declared_high_trust_from_publisher_does_not_elevate_pending_item() {
    let publisher_claim = item("i7", imported(), Scan::Clean, Some("high"));
    assert_eq!(publisher_claim.declared_trust.as_deref(), Some("high"));
    assert_eq!(publisher_claim.trust, Trust::Pending);
    let error = publisher_claim.check_activation("profile-a").unwrap_err();
    assert_eq!(error, ActivationError::PendingReview);
}

#[test]
fn provenance_pending_accepted_and_owner_items_are_distinguished_on_activation() {
    let mut pending = item("i8", Origin::Attended, Scan::Clean, None);
    assert_eq!(
        pending.check_activation("profile-a"),
        Err(ActivationError::PendingReview)
    );
    pending.review("owner", Decision::Accept, 200).unwrap();
    assert_eq!(pending.trust, Trust::Accepted);
    assert_eq!(pending.check_activation("profile-a"), Ok(()));
    assert_eq!(
        item("i9", Origin::Owner, Scan::Clean, None).check_activation("profile-a"),
        Ok(())
    );
}

#[test]
fn provenance_blocked_scan_denies_and_cannot_be_accepted() {
    let mut blocked = item("i10", imported(), Scan::Blocked, None);
    assert_eq!(blocked.trust, Trust::Denied);
    assert_eq!(
        blocked.check_activation("profile-a"),
        Err(ActivationError::Denied)
    );
    assert_eq!(
        blocked.review("owner", Decision::Accept, 200),
        Err(LineageError::Blocked)
    );
    assert_eq!(blocked.trust, Trust::Denied);
    assert!(blocked.review.is_empty());
}

#[test]
fn provenance_flagged_item_is_quarantined_until_a_clean_rescan_then_review() {
    let mut flagged = item("i11", imported(), Scan::Flagged, None);
    assert_eq!(
        flagged.check_activation("profile-a"),
        Err(ActivationError::Quarantined)
    );
    assert_eq!(
        flagged.review("owner", Decision::Accept, 200),
        Err(LineageError::QuarantineNotCleared)
    );
    flagged.rescan(Scan::Clean);
    assert_eq!(flagged.trust, Trust::Pending);
    flagged.review("owner", Decision::Accept, 300).unwrap();
    assert_eq!(flagged.check_activation("profile-a"), Ok(()));
    assert_eq!(flagged.review.len(), 1);
}

#[test]
fn provenance_reject_denies_and_survives_a_clean_rescan() {
    let mut pending = item("i12", imported(), Scan::Clean, None);
    pending.review("owner", Decision::Reject, 200).unwrap();
    assert_eq!(pending.trust, Trust::Denied);
    pending.rescan(Scan::Clean);
    assert_eq!(pending.trust, Trust::Denied);
    assert_eq!(
        pending.check_activation("profile-a"),
        Err(ActivationError::Denied)
    );
}

#[test]
fn provenance_cross_profile_request_fails_closed() {
    let accepted = item("i13", Origin::Owner, Scan::Clean, None);
    let error = accepted.check_activation("profile-b").unwrap_err();
    assert_eq!(
        error,
        ActivationError::CrossProfile {
            item: "i13".to_owned(),
            profile: "profile-b".to_owned(),
        }
    );
}

#[test]
fn provenance_derived_item_links_inputs_and_never_widens_trust_or_scope() {
    let mut parent = item("parent", Origin::Owner, Scan::Clean, None);
    parent.access_scope = vec!["notes".to_owned()];
    let child = parent.derive("child", "summarizer", 400);
    assert_eq!(child.inputs, vec!["parent".to_owned()]);
    assert_eq!(child.trust, Trust::Owner);
    assert_eq!(child.access_scope, vec!["notes".to_owned()]);
    assert_eq!(child.source_id, parent.source_id);
    assert_eq!(child.declared_trust, None);

    let grandchild = child.derive("grandchild", "summarizer", 500);
    assert_eq!(
        grandchild.inputs,
        vec!["child".to_owned(), "parent".to_owned()]
    );

    let low_input = item("low", imported(), Scan::Flagged, None);
    let derived = low_input.derive("from-low", "summarizer", 600);
    assert_eq!(derived.trust, Trust::Quarantined);
    assert!(derived.trust <= low_input.trust);
}

#[test]
fn provenance_dedup_keeps_aliases_and_takes_the_lower_trust() {
    let mut kept = item("keep", Origin::Owner, Scan::Clean, None);
    let mut duplicate = item("dup", Origin::Background, Scan::Clean, None);
    duplicate.source_id = "other-source".to_owned();
    duplicate.source_location = "imports/b.md:4-8".to_owned();
    kept.absorb_duplicate(&duplicate);
    assert_eq!(kept.trust, Trust::Pending);
    assert_eq!(
        kept.aliases,
        vec!["other-source@imports/b.md:4-8".to_owned()]
    );
    assert_eq!(kept.source_id, "vault/src-1");
}

#[test]
fn provenance_export_restore_roundtrip_keeps_every_lineage_field() {
    let mut original = item("i14", Origin::Attended, Scan::Clean, Some("medium"));
    original.revision = Some("abc123".to_owned());
    original.review("owner", Decision::Accept, 250).unwrap();
    let derived = original.derive("i15", "summarizer", 260);

    let restored = Provenance::restore(derived.export()).unwrap();
    assert_eq!(restored, derived);
    assert_eq!(restored.inputs, vec!["i14".to_owned()]);
    let restored_original = Provenance::restore(original.export()).unwrap();
    assert_eq!(restored_original.review, original.review);
    assert_eq!(restored_original.revision.as_deref(), Some("abc123"));
}

#[test]
fn provenance_redaction_requires_an_approved_disposition() {
    let mut original = item("i16", Origin::Owner, Scan::Clean, None);
    original.revision = Some("abc123".to_owned());
    assert_eq!(original.redacted(false), Err(LineageError::LossNotApproved));
    let redacted = original.redacted(true).unwrap();
    assert_eq!(redacted.revision, None);
    assert_eq!(redacted.source_location, "redacted");
    assert_eq!(redacted.trust, original.trust);
}

#[test]
fn provenance_legacy_declared_trust_cannot_elevate_a_migrated_item() {
    let migrated = Provenance::from_legacy("old-1", "profile-a", "vault/old", Some("high"));
    assert_eq!(migrated.trust, Trust::Pending);
    assert_eq!(migrated.declared_trust.as_deref(), Some("high"));
    assert_eq!(migrated.ingested_by, "migration");
    assert_eq!(
        migrated.check_activation("profile-a"),
        Err(ActivationError::PendingReview)
    );
}
