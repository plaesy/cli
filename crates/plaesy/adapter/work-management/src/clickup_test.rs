use crate::config::{sample, Provider};
use crate::test_support::FakeHttp;
use crate::{Link, LinkSet, PlaesyStatus, WorkAdapter, WorkError};

const PAGE_ONE: &str = r#"{"tasks":[{"id":"abc123","name":"Tulis laporan","status":{"status":"in progress"},"assignees":[{"username":"budi"}]}],"last_page":false}"#;
const PAGE_TWO: &str = r#"{"tasks":[{"id":"def456","name":"Rapat","status":{"status":"to do"},"assignees":[]}],"last_page":true}"#;

#[test]
fn list_reads_every_page_and_maps_status() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[(200, PAGE_ONE), (200, PAGE_TWO)]);
    let adapter = WorkAdapter::new(&config, &http, "tok-clickup").expect("adapter aktif");

    let items = adapter.list().expect("daftar berhasil");

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].external_id, "abc123");
    assert_eq!(items[0].title, "Tulis laporan");
    assert_eq!(items[0].plaesy_status, Some(PlaesyStatus::Doing));
    assert_eq!(items[0].assignee.as_deref(), Some("budi"));
    assert_eq!(items[1].plaesy_status, None);
    assert_eq!(items[1].assignee, None);
    let seen = http.seen.borrow();
    assert_eq!(
        seen[0].url,
        "https://example.invalid/api/v2/list/900100/task?page=0&include_closed=true"
    );
    assert_eq!(
        seen[1].url,
        "https://example.invalid/api/v2/list/900100/task?page=1&include_closed=true"
    );
    drop(seen);
    assert_eq!(
        http.header(0, "Authorization").as_deref(),
        Some("tok-clickup")
    );
}

#[test]
fn push_status_sends_mapped_status_name_to_linked_task() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[(200, "{}")]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");
    let links = LinkSet::new(vec![Link {
        plaesy_task_id: "task-1".to_owned(),
        external_id: "abc123".to_owned(),
    }])
    .expect("tautan valid");

    adapter
        .push_status(&links, "task-1", PlaesyStatus::Done)
        .expect("dorong status berhasil");

    let seen = http.seen.borrow();
    assert_eq!(seen[0].method, plaesy_service::port::http::Method::Put);
    assert_eq!(seen[0].url, "https://example.invalid/api/v2/task/abc123");
    assert_eq!(seen[0].body.as_deref(), Some(r#"{"status":"complete"}"#));
}

#[test]
fn push_status_surfaces_remote_refusal() {
    let config = sample(Provider::ClickUp);
    let http = FakeHttp::with_replies(&[(404, "task not found")]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");
    let links = LinkSet::new(vec![Link {
        plaesy_task_id: "task-1".to_owned(),
        external_id: "abc123".to_owned(),
    }])
    .expect("tautan valid");

    let result = adapter.push_status(&links, "task-1", PlaesyStatus::Done);
    assert!(matches!(result, Err(WorkError::Remote { status: 404, .. })));
}
