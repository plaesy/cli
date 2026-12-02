use crate::config::{sample, Provider};
use crate::test_support::FakeHttp;
use crate::{LinkSet, PlaesyStatus, WorkAdapter, WorkError};

#[test]
fn disabled_adapter_refuses_before_any_request() {
    let mut config = sample(Provider::ClickUp);
    config.enabled = false;
    let http = FakeHttp::with_replies(&[]);
    let result = WorkAdapter::new(&config, &http, "secret-token");
    assert!(matches!(result, Err(WorkError::Disabled)));
    assert_eq!(http.count(), 0);
}

#[test]
fn empty_token_is_refused() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[]);
    assert!(matches!(
        WorkAdapter::new(&config, &http, "  "),
        Err(WorkError::Config(_))
    ));
}

#[test]
fn unlinked_task_is_refused_without_request() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");
    let links = LinkSet::default();
    let result = adapter.push_status(&links, "task-1", PlaesyStatus::Done);
    assert_eq!(result, Err(WorkError::NotLinked("task-1".to_owned())));
    assert_eq!(http.count(), 0);
}

#[test]
fn unmapped_status_is_refused_without_request() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");
    let links = crate::LinkSet::new(vec![crate::Link {
        plaesy_task_id: "task-1".to_owned(),
        external_id: "abc123".to_owned(),
    }])
    .expect("tautan valid");
    let result = adapter.push_status(&links, "task-1", PlaesyStatus::Review);
    assert_eq!(result, Err(WorkError::UnmappedStatus(PlaesyStatus::Review)));
    assert_eq!(http.count(), 0);
}

#[test]
fn remote_error_never_echoes_the_token() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[(401, "invalid token secret-token")]);
    let adapter = WorkAdapter::new(&config, &http, "secret-token").expect("adapter aktif");
    let error = adapter.list().expect_err("balasan 401 harus galat");
    let text = error.to_string();
    assert!(!text.contains("secret-token"), "token bocor: {text}");
    assert!(matches!(error, WorkError::Remote { status: 401, .. }));
}

#[test]
fn jira_requires_email() {
    let mut config = sample(Provider::Jira);
    config.email = None;
    let http = FakeHttp::with_replies(&[]);
    assert!(matches!(
        WorkAdapter::new(&config, &http, "tok"),
        Err(WorkError::Config(_))
    ));
}
