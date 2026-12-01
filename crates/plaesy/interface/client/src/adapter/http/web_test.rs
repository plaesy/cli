use super::web::{
    decode_or_fallback, decode_validation_report, ensure_success_status,
    tenancy_add_org_member_request, tenancy_assign_project_role_request,
    tenancy_assign_workspace_role_request, tenancy_bootstrap_request, tenancy_create_org_request,
    tenancy_create_project_request, tenancy_create_workspace_request, tenancy_define_role_request,
    validation_request_url, FetchError, ValidationOutcome, ValidationReport, ValidationSource,
};
use serde_json::json;

#[test]
fn tenancy_requests_use_real_authorized_mutation_routes() {
    let bootstrap = tenancy_bootstrap_request();
    assert_eq!(bootstrap.method, "POST");
    assert_eq!(bootstrap.path, "/v1/tenancy/bootstrap");

    let create_org = tenancy_create_org_request("org-a", "user-a");
    assert_eq!(
        create_org.body,
        Some(json!({"id": "org-a", "admin": "user-a"}))
    );

    let add_member = tenancy_add_org_member_request("org-a", "user-b", "member");
    assert_eq!(add_member.path, "/v1/tenancy/orgs/org-a/members");
    let create_workspace = tenancy_create_workspace_request("ws-a", "org-a");
    assert_eq!(create_workspace.method, "POST");
    assert_eq!(create_workspace.path, "/v1/tenancy/workspaces");
    assert_eq!(
        create_workspace.body,
        Some(json!({"id": "ws-a", "org": "org-a"}))
    );
    let create_project = tenancy_create_project_request("prj-a", "ws-a");
    assert_eq!(create_project.method, "POST");
    assert_eq!(create_project.path, "/v1/tenancy/projects");
    assert_eq!(
        create_project.body,
        Some(json!({"id": "prj-a", "workspace": "ws-a"}))
    );
    assert_eq!(
        tenancy_assign_workspace_role_request("ws/a", "u b", "editor").path,
        "/v1/tenancy/workspaces/ws%2Fa/members/u%20b"
    );
    assert_eq!(
        tenancy_define_role_request("ws-a", "editor", json!({"level":"edit"})).path,
        "/v1/tenancy/workspaces/ws-a/roles/editor"
    );
    assert_eq!(
        tenancy_assign_project_role_request("prj-a", "u-a", "editor").path,
        "/v1/tenancy/projects/prj-a/members/u-a"
    );
}

#[test]
fn validation_http_status_accepts_success_and_rejects_server_errors() {
    assert_eq!(ensure_success_status(200), Ok(()));
    assert_eq!(ensure_success_status(299), Ok(()));
    assert_eq!(ensure_success_status(503), Err(FetchError::HttpStatus(503)));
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
