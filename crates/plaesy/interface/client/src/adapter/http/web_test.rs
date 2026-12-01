use super::web::{
    configured_api_base_url, decode_or_fallback, decode_validation_report, ensure_success_status,
    validation_request_url, FetchError, ValidationOutcome, ValidationReport, ValidationSource,
};
use serde_json::json;

#[test]
fn validation_http_status_accepts_success_and_rejects_server_errors() {
    assert_eq!(ensure_success_status(200), Ok(()));
    assert_eq!(ensure_success_status(299), Ok(()));
    assert_eq!(ensure_success_status(503), Err(FetchError::HttpStatus(503)));
}

#[test]
fn configured_api_base_url_is_optional_and_http_only() {
    assert_eq!(configured_api_base_url(None), None);
    assert_eq!(configured_api_base_url(Some("  ")), None);
    assert_eq!(
        configured_api_base_url(Some(" https://api.example.test/// ")),
        Some("https://api.example.test".into())
    );
    assert_eq!(
        configured_api_base_url(Some("http://localhost:8080")),
        Some("http://localhost:8080".into())
    );
    assert_eq!(
        configured_api_base_url(Some("http://[::1]:8080/")),
        Some("http://[::1]:8080".into())
    );
    assert_eq!(configured_api_base_url(Some("https://bad host")), None);
    assert_eq!(configured_api_base_url(Some("https://bad..host")), None);
    assert_eq!(configured_api_base_url(Some("https://-bad.example")), None);
    assert_eq!(configured_api_base_url(Some("https://bad-.example")), None);
    assert_eq!(
        configured_api_base_url(Some("https://bad_host.example")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test:bad")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test:65536")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test#frag")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test:65536")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test:0")),
        Some("https://api.example.test:0".into())
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test/ extra")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("ftp://api.example.test")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test/path")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test?q=x")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://user@api.example.test")),
        None
    );
    assert_eq!(
        configured_api_base_url(Some("https://api.example.test:bad")),
        None
    );
    assert_eq!(
        validation_request_url("https://api.example.test///", json!({"ok": true})).0,
        "https://api.example.test/v1/validate"
    );
}

#[test]
fn validation_http_error_status_selects_local_fallback() {
    let fallback_report = ValidationReport {
        valid: false,
        errors: vec!["local fallback".to_owned()],
    };
    let outcome = decode_or_fallback(ensure_success_status(503).map(|()| json!({})), || {
        fallback_report.clone()
    });

    assert_eq!(outcome.report, fallback_report);
    assert_eq!(outcome.source, ValidationSource::LocalFallback);
}

#[test]
fn validation_request_uses_canonical_route_and_preserves_document() {
    let document = json!({"ir": "flow-ir/1", "modules": []});
    let (url, request) = validation_request_url("http://localhost:8080/", document.clone());

    assert_eq!(url, "http://localhost:8080/v1/validate");
    assert_eq!(request.method, "POST");
    assert_eq!(request.path, "/v1/validate");
    assert_eq!(request.body, Some(document));
}

#[test]
fn validation_decodes_valid_server_report() {
    let report = decode_validation_report(&json!({
        "ir": "flow-ir/1",
        "valid": true,
        "errors": []
    }))
    .unwrap();

    assert_eq!(
        report,
        ValidationReport {
            valid: true,
            errors: vec![],
        }
    );
}

#[test]
fn validation_decodes_invalid_server_report_returned_with_success_shape() {
    let report = decode_validation_report(&json!({
        "ir": "flow-ir/1",
        "valid": false,
        "errors": ["flow invalid"]
    }))
    .unwrap();

    assert!(!report.valid);
    assert_eq!(report.errors, vec!["flow invalid"]);
}

#[test]
fn validation_falls_back_on_transport_error() {
    let fallback_report = ValidationReport {
        valid: false,
        errors: vec!["local validation error".to_owned()],
    };
    let outcome = decode_or_fallback(
        Err(FetchError::Network("server unreachable".to_owned())),
        || fallback_report.clone(),
    );

    assert_eq!(
        outcome,
        ValidationOutcome {
            report: fallback_report,
            source: ValidationSource::LocalFallback,
        }
    );
}

#[test]
fn validation_falls_back_on_malformed_server_report() {
    let fallback_report = ValidationReport {
        valid: true,
        errors: vec![],
    };
    let outcome = decode_or_fallback(Ok(json!({"valid": "yes", "errors": []})), || {
        fallback_report.clone()
    });

    assert_eq!(outcome.report, fallback_report);
    assert_eq!(outcome.source, ValidationSource::LocalFallback);
}

#[test]
fn validation_uses_server_report_without_invoking_fallback() {
    let server_report = ValidationReport {
        valid: false,
        errors: vec!["server rule failed".to_owned()],
    };
    let outcome = decode_or_fallback(
        Ok(json!({"valid": false, "errors": ["server rule failed"]})),
        || panic!("fallback must not run for a valid server report"),
    );

    assert_eq!(outcome.report, server_report);
    assert_eq!(outcome.source, ValidationSource::Server);
}

#[test]
fn validation_rejects_malformed_error_entries() {
    assert!(matches!(
        decode_validation_report(&json!({"valid": false, "errors": [7]})),
        Err(FetchError::InvalidJson(_))
    ));
}
