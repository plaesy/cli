use crate::config::{sample, Provider};
use crate::test_support::FakeHttp;
use crate::{Link, LinkSet, PlaesyStatus, WorkAdapter, WorkError};
use plaesy_service::port::http::Method;

const LIST: &str = r#"{"total":2,"count":2,"_embedded":{"elements":[{"id":501,"subject":"Desain halaman","lockVersion":3,"_links":{"status":{"href":"/api/v3/statuses/7","title":"In progress"},"assignee":{"title":"Dewi"}}},{"id":502,"subject":"Uji regresi","lockVersion":1,"_links":{"status":{"href":"/api/v3/statuses/1","title":"New"},"assignee":{"title":null}}}]}}"#;

fn linked() -> LinkSet {
    LinkSet::new(vec![Link {
        plaesy_task_id: "task-1".to_owned(),
        external_id: "501".to_owned(),
    }])
    .expect("tautan valid")
}

#[test]
fn list_maps_status_id_from_href_and_reads_assignee() {
    let config = sample(Provider::OpenProject);
    let http = FakeHttp::with_replies(&[(200, LIST)]);
    let adapter = WorkAdapter::new(&config, &http, "key-op").expect("adapter aktif");

    let items = adapter.list().expect("daftar berhasil");

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].external_id, "501");
    assert_eq!(items[0].status_key, "7");
    assert_eq!(items[0].status_label, "In progress");
    assert_eq!(items[0].plaesy_status, Some(PlaesyStatus::Doing));
    assert_eq!(items[0].assignee.as_deref(), Some("Dewi"));
    assert_eq!(items[1].assignee, None);
    assert_eq!(items[1].plaesy_status, None);
    let seen = http.seen.borrow();
    assert_eq!(
        seen[0].url,
        "https://example.invalid/api/v3/projects/42/work_packages?pageSize=100"
    );
    drop(seen);
    let expected = format!(
        "Basic {}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, "apikey:key-op")
    );
    assert_eq!(
        http.header(0, "Authorization").as_deref(),
        Some(expected.as_str())
    );
}

#[test]
fn push_status_sends_lock_version_and_status_link() {
    let config = sample(Provider::OpenProject);
    let http = FakeHttp::with_replies(&[(200, r#"{"id":501,"lockVersion":3}"#), (200, "{}")]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");

    adapter
        .push_status(&linked(), "task-1", PlaesyStatus::Done)
        .expect("ubah status berhasil");

    let seen = http.seen.borrow();
    assert_eq!(seen[0].method, Method::Get);
    assert_eq!(seen[1].method, Method::Patch);
    assert_eq!(
        seen[1].url,
        "https://example.invalid/api/v3/work_packages/501"
    );
    let body: serde_json::Value =
        serde_json::from_str(seen[1].body.as_deref().unwrap_or("")).expect("body JSON");
    assert_eq!(body["lockVersion"], 3);
    assert_eq!(body["_links"]["status"]["href"], "/api/v3/statuses/12");
}

#[test]
fn push_status_reports_conflict_without_retry() {
    let config = sample(Provider::OpenProject);
    let http = FakeHttp::with_replies(&[
        (200, r#"{"id":501,"lockVersion":4}"#),
        (
            409,
            r#"{"errorIdentifier":"urn:openproject-org:api:v3:errors:UpdateConflict"}"#,
        ),
    ]);
    let adapter = WorkAdapter::new(&config, &http, "tok").expect("adapter aktif");

    let result = adapter.push_status(&linked(), "task-1", PlaesyStatus::Done);

    assert!(matches!(result, Err(WorkError::Remote { status: 409, .. })));
    assert_eq!(http.count(), 2, "tidak ada percobaan ulang");
}

#[test]
fn non_numeric_status_id_is_refused_at_config_time() {
    let mut config = sample(Provider::OpenProject);
    config.status_map = crate::StatusMap::new(vec![crate::StatusPair {
        plaesy: PlaesyStatus::Done,
        external: "Closed".to_owned(),
    }])
    .expect("peta valid");
    let http = FakeHttp::with_replies(&[]);
    assert!(matches!(
        WorkAdapter::new(&config, &http, "tok"),
        Err(WorkError::Config(_))
    ));
}
