use super::*;

#[test]
fn adapter_conformance_success_requires_evidence() {
    assert_eq!(
        outcome_violations(&Outcome::Succeeded {
            evidence: "  ".into()
        }),
        vec!["succeeded without evidence".to_owned()]
    );
    assert!(outcome_violations(&Outcome::Succeeded {
        evidence: "sha256:abc".into()
    })
    .is_empty());
}

#[test]
fn adapter_conformance_failure_requires_reason() {
    assert_eq!(
        outcome_violations(&Outcome::Failed {
            reason: String::new()
        }),
        vec!["failed without a reason".to_owned()]
    );
}

#[test]
fn adapter_conformance_fake_adapter_conforms() {
    let mut fake = FakeAdapter::new(Script::Succeed("evidence-1".into()));
    assert!(check_conformance(&mut fake).is_empty());
}

#[test]
fn adapter_reconciliation_is_unresolved_without_a_durable_provider_record() {
    let operation = OperationIdentity::new("project-1", "run-1", 1, "request-1").unwrap();
    let mut fake = FakeAdapter::new(Script::Timeout);
    assert_eq!(
        fake.reconcile(&operation),
        ReconciliationOutcome::Unresolved {
            reason: "provider operation record unavailable".into()
        }
    );
}

#[test]
fn adapter_reconciliation_returns_durable_success() {
    let operation = OperationIdentity::new("project-1", "run-1", 1, "request-1").unwrap();
    let mut fake = FakeAdapter::new(Script::Timeout).with_reconciliation(
        operation.clone(),
        ReconciliationOutcome::ResolvedSuccess {
            evidence: "sha256:abc".into(),
        },
    );
    assert_eq!(
        fake.reconcile(&operation),
        ReconciliationOutcome::ResolvedSuccess {
            evidence: "sha256:abc".into()
        }
    );
}

#[test]
fn adapter_reconciliation_returns_durable_failure() {
    let operation = OperationIdentity::new("project-1", "run-1", 1, "request-1").unwrap();
    let mut fake = FakeAdapter::new(Script::Timeout).with_reconciliation(
        operation.clone(),
        ReconciliationOutcome::ResolvedFailure {
            reason: "provider reported exit 23".into(),
        },
    );
    assert_eq!(
        fake.reconcile(&operation),
        ReconciliationOutcome::ResolvedFailure {
            reason: "provider reported exit 23".into()
        }
    );
}

#[test]
fn adapter_reconciliation_is_idempotent_for_repeated_identity() {
    let operation = OperationIdentity::new("project-1", "run-1", 2, "request-1").unwrap();
    let mut fake = FakeAdapter::new(Script::Timeout).with_reconciliation(
        operation.clone(),
        ReconciliationOutcome::ResolvedFailure {
            reason: "durable failure".into(),
        },
    );
    let first = fake.reconcile(&operation);
    let second = fake.reconcile(&operation);
    assert_eq!(first, second);
}

#[test]
fn operation_identity_rejects_unstable_log_values() {
    assert!(OperationIdentity::new("", "run-1", 1, "request-1").is_err());
    assert!(OperationIdentity::new("project-1", "run|1", 1, "request-1").is_err());
    assert!(OperationIdentity::new("project-1", "run-1", 0, "request-1").is_err());
}
