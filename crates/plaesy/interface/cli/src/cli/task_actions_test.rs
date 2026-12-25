use super::*;
use axum::{extract::State, http::header};

const ORIGIN: &str = "http://127.0.0.1:8802";

#[test]
fn only_the_four_decisions_are_accepted() {
    assert_eq!(parse_action("approve"), Some(Action::Approve));
    assert_eq!(
        parse_action("request_changes"),
        Some(Action::RequestChanges)
    );
    assert_eq!(parse_action("block"), Some(Action::Block));
    assert_eq!(parse_action("unblock"), Some(Action::Unblock));
    assert_eq!(parse_action("delete"), None);
    assert_eq!(parse_action(""), None);
}

#[test]
fn task_names_stay_inside_the_tasks_folder() {
    assert!(valid_task_name("001_feat-login"));
    assert!(valid_task_name("a.b_c-1"));
    assert!(!valid_task_name(""));
    assert!(!valid_task_name("../secret"));
    assert!(!valid_task_name("a/b"));
    assert!(!valid_task_name("a\\b"));
    assert!(!valid_task_name("ada spasi"));
    assert!(!valid_task_name(&"a".repeat(MAX_NAME_CHARS + 1)));
}

#[test]
fn block_reason_is_trimmed_and_required() {
    assert_eq!(
        clean_reason("  tunggu API  "),
        Some("tunggu API".to_owned())
    );
    assert_eq!(clean_reason("   "), None);
    assert_eq!(clean_reason(&"x".repeat(MAX_REASON_CHARS + 1)), None);
}

#[test]
fn each_action_expects_one_status() {
    assert_eq!(expected_status(Action::Approve), "review");
    assert_eq!(expected_status(Action::RequestChanges), "review");
    assert_eq!(expected_status(Action::Block), "doing");
    assert_eq!(expected_status(Action::Unblock), "blocked");
}

async fn post(origin: Option<&str>, name: &str, body: &str) -> StatusCode {
    let api = TaskActionApi {
        origins: vec![ORIGIN.to_owned()].into(),
    };
    let mut headers = axum::http::HeaderMap::new();
    if let Some(origin) = origin {
        headers.insert(header::ORIGIN, origin.parse().expect("origin"));
    }
    let body: ActionBody = serde_json::from_str(body).expect("body");
    apply_action(State(api), Path(name.to_owned()), headers, Json(body))
        .await
        .status()
}

#[tokio::test]
async fn a_write_from_another_origin_is_refused_before_anything_runs() {
    assert_eq!(
        post(Some("https://evil.example"), "x", r#"{"action":"approve"}"#).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        post(None, "x", r#"{"action":"approve"}"#).await,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn bad_names_and_unknown_actions_are_refused_from_the_local_origin() {
    assert_eq!(
        post(Some(ORIGIN), "../x", r#"{"action":"approve"}"#).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(Some(ORIGIN), "001_ok", r#"{"action":"delete"}"#).await,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        post(Some(ORIGIN), "001_ok", r#"{"action":"block","reason":" "}"#).await,
        StatusCode::BAD_REQUEST
    );
}

#[test]
fn request_changes_needs_a_note_like_block_needs_a_reason() {
    assert_eq!(
        clean_note("  perbaiki tes  "),
        Some("perbaiki tes".to_owned())
    );
    assert_eq!(clean_note("   "), None);
    assert_eq!(clean_note(&"x".repeat(MAX_NOTE_CHARS + 1)), None);
}

#[tokio::test]
async fn request_changes_without_a_note_is_refused_before_touching_the_vault() {
    assert_eq!(
        post(
            Some(ORIGIN),
            "001_ok",
            r#"{"action":"request_changes","reason":" "}"#
        )
        .await,
        StatusCode::BAD_REQUEST
    );
}
