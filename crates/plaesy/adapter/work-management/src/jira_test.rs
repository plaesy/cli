use crate::config::{sample, Provider};
use crate::test_support::FakeHttp;
use crate::{Link, LinkSet, PlaesyStatus, WorkAdapter, WorkError};
use plaesy_service::port::http::Method;

const SEARCH: &str = r#"{"issues":[{"key":"OPS-7","fields":{"summary":"Perbarui server","status":{"name":"In Progress"},"assignee":{"displayName":"Sari"}}},{"key":"OPS-8","fields":{"summary":"Catat biaya","status":{"name":"Backlog"},"assignee":null}}]}"#;
const TRANSITIONS: &str = r#"{"transitions":[{"id":"21","name":"Start","to":{"name":"In Progress"}},{"id":"31","name":"Finish","to":{"name":"Done"}}]}"#;

fn linked(issue: &str) -> LinkSet {
    LinkSet::new(vec![Link {
        plaesy_task_id: "task-1".to_owned(),
        external_id: issue.to_owned(),
    }])
    .expect("tautan valid")
}

#[test]
fn list_uses_jql_on_search_endpoint_with_basic_auth() {
    let config = sample(Provider::Jira);
    let http = FakeHttp::with_replies(&[(200, SEARCH)]);
    let adapter = WorkAdapter::new(&config, &http, "api-token").expect("adapter aktif");

    let items = adapter.list().expect("daftar berhasil");

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].external_id, "OPS-7");
    assert_eq!(items[0].plaesy_status, Some(PlaesyStatus::Doing));
    assert_eq!(items[0].assignee.as_deref(), Some("Sari"));
    assert_eq!(items[1].assignee, None);
    let seen = http.seen.borrow();
    assert_eq!(seen[0].method, Method::Post);
    assert_eq!(seen[0].url, "https://example.invalid/rest/api/3/search/jql");
    let body: serde_json::Value =
        serde_json::from_str(seen[0].body.as_deref().unwrap_or("")).expect("body JSON");
    assert_eq!(body["jql"], "project = \"OPS\" ORDER BY updated DESC");
    drop(seen);
    let expected = format!(
        "Basic {}",
        base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            "bot@example.invalid:api-token"
        )
    );
    assert_eq!(
        http.header(0, "Authorization").as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn push_status_picks_transition_whose_target_matches() {
    let config = sample(Provider::Jira);
    let http = FakeHttp::with_replies(&[(200, TRANSITIONS), (204, "")]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");

    adapter
        .push_status(&linked("OPS-7"), "task-1", PlaesyStatus::Done)
        .expect("transisi berhasil");

    let seen = http.seen.borrow();
    assert_eq!(seen[0].method, Method::Get);
    assert_eq!(seen[1].method, Method::Post);
    assert_eq!(
        seen[1].url,
        "https://example.invalid/rest/api/3/issue/OPS-7/transitions"
    );
    assert_eq!(
        seen[1].body.as_deref(),
        Some(r#"{"transition":{"id":"31"}}"#)
    );
}

#[test]
fn push_status_without_matching_transition_sends_nothing() {
    let config = sample(Provider::Jira);
    let http = FakeHttp::with_replies(&[(200, r#"{"transitions":[]}"#)]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");

    let result = adapter.push_status(&linked("OPS-7"), "task-1", PlaesyStatus::Done);

    assert_eq!(result, Err(WorkError::NoTransition("Done".to_owned())));
    assert_eq!(http.count(), 1, "hanya GET transisi, tanpa POST");
}

#[test]
fn list_refuses_truncated_result() {
    let config = sample(Provider::Jira);
    let http = FakeHttp::with_replies(&[(200, r#"{"issues":[],"nextPageToken":"abc"}"#)]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");
    assert!(matches!(adapter.list(), Err(WorkError::Parse(_))));
}
