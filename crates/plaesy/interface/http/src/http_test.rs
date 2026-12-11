use super::*;
use axum::body::{to_bytes, Body};
use axum::http::Request;
use futures_util::stream;
use plaesy_adapter_sqlite::SqliteStore;
use tower::ServiceExt;

fn app() -> (tempfile::TempDir, Router) {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteStore::open(dir.path().join("docs.sqlite")).unwrap();
    let shared: SharedStore = Arc::new(store);
    (dir, router(shared))
}

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(match body {
            Some(value) => Body::from(value.to_string()),
            None => Body::empty(),
        })
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let json = if bytes.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&bytes).unwrap()
    };
    (status, json)
}

#[tokio::test]
async fn http_cors_allows_only_configured_origin_and_json_post_preflight() {
    let dir = tempfile::tempdir().unwrap();
    let store = SqliteStore::open(dir.path().join("docs.sqlite")).unwrap();
    let shared: SharedStore = Arc::new(store);
    let origins = vec!["https://ui.example.test".to_owned()];
    let app = router_with_cors(shared, &origins);

    let preflight = Request::builder()
        .method("OPTIONS")
        .uri("/v1/validate")
        .header("origin", "https://ui.example.test")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "content-type")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(preflight).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["access-control-allow-origin"],
        "https://ui.example.test"
    );
    assert!(response.headers()["access-control-allow-methods"]
        .to_str()
        .unwrap()
        .contains("POST"));
    assert!(response.headers()["access-control-allow-headers"]
        .to_str()
        .unwrap()
        .to_ascii_lowercase()
        .contains("content-type"));

    let document_preflight = Request::builder()
        .method("OPTIONS")
        .uri("/v1/documents/flow-ir%2F1/checkout")
        .header("origin", "https://ui.example.test")
        .header("access-control-request-method", "PUT")
        .header("access-control-request-headers", "content-type")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(document_preflight).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers()["access-control-allow-methods"]
        .to_str()
        .unwrap()
        .contains("PUT"));

    let denied = Request::builder()
        .method("OPTIONS")
        .uri("/v1/validate")
        .header("origin", "https://evil.example.test")
        .header("access-control-request-method", "POST")
        .header("access-control-request-headers", "content-type")
        .body(Body::empty())
        .unwrap();
    let response = app.oneshot(denied).await.unwrap();
    assert!(!response
        .headers()
        .contains_key("access-control-allow-origin"));
}

#[tokio::test]
async fn http_health_is_ok() {
    let (_dir, app) = app();
    let (status, body) = send(&app, "GET", "/v1/health", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "ok": true }));
}

#[tokio::test]
async fn http_put_get_list_delete_roundtrip_with_slash_in_kind() {
    let (_dir, app) = app();
    let doc = json!({ "ir": "flow-ir/1", "name": "checkout" });
    let (status, _) = send(
        &app,
        "PUT",
        "/v1/documents/flow-ir%2F1/checkout",
        Some(doc.clone()),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, body) = send(&app, "GET", "/v1/documents/flow-ir%2F1/checkout", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, doc);

    let (status, body) = send(&app, "GET", "/v1/documents/flow-ir%2F1", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "kind": "flow-ir/1", "ids": ["checkout"] }));

    let (status, body) = send(&app, "DELETE", "/v1/documents/flow-ir%2F1/checkout", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "deleted": true }));

    let (status, _) = send(&app, "GET", "/v1/documents/flow-ir%2F1/checkout", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn http_control_character_in_id_is_bad_request() {
    let (_dir, app) = app();
    // %0A adalah newline: karakter kontrol ditolak oleh validasi kunci.
    let (status, body) = send(
        &app,
        "PUT",
        "/v1/documents/flow-ir%2F1/a%0Ab",
        Some(json!({})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"]
        .as_str()
        .unwrap()
        .contains("kunci tidak valid"));
}

fn example(folder: &str, name: &str) -> Value {
    // Salinan contoh ADR milik crate ini. Sumber aslinya ada di vault `.plaesy`.
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src/testdata/examples")
        .join(folder)
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

#[tokio::test]
async fn http_validate_reports_valid_and_errors() {
    let (_dir, app) = app();
    let doc = example("data-ir-1", "crm.json");
    let (status, body) = send(&app, "POST", "/v1/validate", Some(doc.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["ir"], "data-ir/1");
    assert_eq!(body["valid"], true);

    let mut broken = doc;
    broken["tables"][0]["primary_key"] = json!(["tidak_ada"]);
    let (status, body) = send(&app, "POST", "/v1/validate", Some(broken)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["valid"], false);
    assert!(!body["errors"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn http_openapi_returns_spec_or_422() {
    let (_dir, app) = app();
    let (status, body) = send(
        &app,
        "POST",
        "/v1/openapi",
        Some(example("api-ir-1", "orders.json")),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["openapi"], "3.1.0");

    let mut broken = example("api-ir-1", "orders.json");
    broken["endpoints"][0]["path_params"] = json!({});
    let (status, body) = send(&app, "POST", "/v1/openapi", Some(broken)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert!(body["errors"].is_array());
}

#[tokio::test]
async fn http_codegen_flow_js_and_go_return_source_and_report() {
    let (_dir, app) = app();
    let flow = example("flow-ir-1", "kirim-faktur.json");
    let (status, body) = send(&app, "POST", "/v1/codegen/flow/js", Some(flow.clone())).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["source"]
        .as_str()
        .unwrap()
        .contains("export async function"));
    assert!(body["report"]["mapped"].is_array());

    let (status, body) = send(&app, "POST", "/v1/codegen/flow/go", Some(flow)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["source"].as_str().unwrap().contains("package flows"));
}

#[tokio::test]
async fn http_codegen_flow_invalid_or_unknown_language_is_refused() {
    let (_dir, app) = app();
    let mut flow = example("flow-ir-1", "kirim-faktur.json");
    flow["modules"] = json!([]);
    let (status, _) = send(&app, "POST", "/v1/codegen/flow/js", Some(flow)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);

    let (status, _) = send(
        &app,
        "POST",
        "/v1/codegen/flow/rust",
        Some(example("flow-ir-1", "kirim-faktur.json")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn http_ready_is_ok() {
    let (_dir, app) = app();
    let (status, body) = send(&app, "GET", "/v1/ready", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "ok": true }));
}

#[tokio::test]
async fn http_request_id_echoed_in_response() {
    let (_dir, app) = app();
    let request = Request::builder()
        .method("GET")
        .uri("/v1/health")
        .header("content-type", "application/json")
        .header("x-request-id", "test-request-123")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers();
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers.get("x-request-id").unwrap().to_str().unwrap(),
        "test-request-123"
    );
}

#[tokio::test]
async fn http_request_id_generated_when_missing() {
    let (_dir, app) = app();
    let request = Request::builder()
        .method("GET")
        .uri("/v1/health")
        .header("content-type", "application/json")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    let headers = response.headers();
    let request_id = headers.get("x-request-id").unwrap().to_str().unwrap();
    assert!(!request_id.is_empty());
    // UUID v4 format: 8-4-4-4-12 hex chars with dashes
    assert_eq!(request_id.chars().filter(|c| *c == '-').count(), 4);
}

#[tokio::test]
async fn http_body_too_large_is_413() {
    let (_dir, app) = app();
    // Content-Length melebihi 64 KiB meski bodynya kosong; middleware menolak berdasarkan header.
    let request = Request::builder()
        .method("PUT")
        .uri("/v1/documents/test-kind/test-id")
        .header("content-type", "application/json")
        .header("content-length", (MAX_BODY_BYTES + 1).to_string())
        .header("x-request-id", "too-large-request")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    assert!(response.headers().contains_key("x-request-id"));
}

#[tokio::test]
async fn http_body_without_content_length_is_still_limited() {
    let (_dir, app) = app();
    let chunks = stream::iter(vec![
        Ok::<_, std::convert::Infallible>(vec![b'x'; MAX_BODY_BYTES as usize]),
        Ok(vec![b'y']),
    ]);
    let request = Request::builder()
        .method("POST")
        .uri("/v1/validate")
        .header("content-type", "application/json")
        .body(Body::from_stream(chunks))
        .unwrap();
    assert!(request.headers().get("content-length").is_none());

    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

/// Permintaan tanpa header Content-Length (misalnya chunked): panjang body tidak diketahui
/// dari header, sehingga batas harus dihitung dari byte yang benar-benar dibaca.
fn request_without_content_length(method: &str, uri: &str, body: String) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap()
}

/// BUG-HTTP-001: body tanpa Content-Length yang melebihi batas harus ditolak dengan 413.
#[tokio::test]
async fn http_body_without_content_length_over_limit_is_rejected() {
    let (_dir, app) = app();
    let body = json!({ "blob": "x".repeat(MAX_BODY_BYTES as usize) }).to_string();
    let response = app
        .clone()
        .oneshot(request_without_content_length(
            "PUT",
            "/v1/documents/flow-ir%2F1/besar",
            body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
}

#[tokio::test]
async fn http_body_without_content_length_under_limit_is_accepted() {
    let (_dir, app) = app();
    let body = json!({ "name": "kecil" }).to_string();
    let response = app
        .clone()
        .oneshot(request_without_content_length(
            "PUT",
            "/v1/documents/flow-ir%2F1/kecil",
            body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
}

/// Regresi BUG-HTTP-001: body tanpa `Content-Length` yang melebihi `MAX_BODY_BYTES` ditolak
/// dengan 413, dan handler tidak menyimpan dokumen tersebut.
#[tokio::test]
async fn gap_bug_http_001() {
    let (_dir, app) = app();
    let body = json!({ "blob": "x".repeat(MAX_BODY_BYTES as usize + 1) }).to_string();
    let response = app
        .clone()
        .oneshot(request_without_content_length(
            "PUT",
            "/v1/documents/flow-ir%2F1/gap",
            body,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
    let (status, _) = send(&app, "GET", "/v1/documents/flow-ir%2F1/gap", None).await;
    assert_ne!(
        status,
        StatusCode::OK,
        "dokumen yang ditolak tidak boleh tersimpan"
    );
}
