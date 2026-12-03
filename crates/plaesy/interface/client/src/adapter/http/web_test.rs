use super::web::{
    configured_api_base_url, decode_member_list, decode_or_fallback, decode_org_list,
    decode_validation_report, ensure_success_status, tenancy_add_org_member_request,
    tenancy_assign_project_role_request, tenancy_assign_workspace_role_request,
    tenancy_bootstrap_request, tenancy_create_org_request, tenancy_create_project_request,
    tenancy_create_workspace_request, tenancy_define_role_request, tenancy_list_org_members_path,
    tenancy_list_org_workspaces_path, tenancy_list_orgs_path, tenancy_list_workspace_projects_path,
    validation_request_url, FetchError, OrgMember, OrgSummary, ValidationOutcome, ValidationReport,
    ValidationSource,
};
use serde_json::json;

#[test]
fn member_workspace_and_project_paths_encode_each_segment() {
    assert_eq!(
        tenancy_list_org_members_path("org/a"),
        "/v1/tenancy/orgs/org%2Fa/members"
    );
    assert_eq!(
        tenancy_list_org_workspaces_path("org-a"),
        "/v1/tenancy/orgs/org-a/workspaces"
    );
    assert_eq!(
        tenancy_list_workspace_projects_path("ws a"),
        "/v1/tenancy/workspaces/ws%20a/projects"
    );
}

#[test]
fn member_list_decodes_users_and_roles_strictly() {
    assert_eq!(
        decode_member_list(&json!([
            {"user": "alice", "role": "admin"},
            {"user": "carol", "role": "member"}
        ])),
        Ok(vec![
            OrgMember {
                user: "alice".to_owned(),
                role: "admin".to_owned(),
            },
            OrgMember {
                user: "carol".to_owned(),
                role: "member".to_owned(),
            },
        ])
    );
    for bad in [
        json!({"user": "alice", "role": "admin"}),
        json!([{"role": "admin"}]),
        json!([{"user": "", "role": "admin"}]),
        json!([{"user": "alice", "role": "owner"}]),
        json!([{"user": "alice"}]),
        json!([{"user": "alice", "role": "admin"}, {"user": 7, "role": "member"}]),
    ] {
        assert!(
            matches!(decode_member_list(&bad), Err(FetchError::InvalidJson(_))),
            "accepted malformed member list: {bad}"
        );
    }
}

#[test]
fn org_list_uses_the_read_route() {
    assert_eq!(tenancy_list_orgs_path(), "/v1/tenancy/orgs");
}

#[test]
fn org_list_decodes_roles_and_feature_statuses_from_server_shape() {
    let value = json!([
        {"id": "org-a", "your_role": "admin", "features": {"tasks": "active", "reports": "maintenance"}},
        {"id": "org-b", "your_role": null, "features": {}}
    ]);
    assert_eq!(
        decode_org_list(&value),
        Ok(vec![
            OrgSummary {
                id: "org-a".to_owned(),
                your_role: Some("admin".to_owned()),
                features: vec![
                    ("reports".to_owned(), "maintenance".to_owned()),
                    ("tasks".to_owned(), "active".to_owned()),
                ],
            },
            OrgSummary {
                id: "org-b".to_owned(),
                your_role: None,
                features: vec![],
            },
        ])
    );
    assert_eq!(decode_org_list(&json!([])), Ok(vec![]));
}

#[test]
fn org_list_rejects_any_unexpected_shape_instead_of_partial_data() {
    let bad = [
        json!({"id": "org-a"}),
        json!([{"your_role": "admin", "features": {}}]),
        json!([{"id": "", "your_role": null, "features": {}}]),
        json!([{"id": "org-a", "your_role": "owner", "features": {}}]),
        json!([{"id": "org-a", "features": {}}]),
        json!([{"id": "org-a", "your_role": null, "features": {"tasks": "disabled"}}]),
        json!([{"id": "org-a", "your_role": null, "features": ["tasks"]}]),
        json!([{"id": "org-a", "your_role": null, "features": {}}, {"id": 7, "your_role": null, "features": {}}]),
    ];
    for value in bad {
        assert!(
            matches!(decode_org_list(&value), Err(FetchError::InvalidJson(_))),
            "accepted malformed org list: {value}"
        );
    }
}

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
    assert_eq!(ensure_success_status(200, "{}"), Ok(()));
    assert_eq!(ensure_success_status(299, "{}"), Ok(()));
    assert_eq!(
        ensure_success_status(503, ""),
        Err(FetchError::HttpStatus {
            status: 503,
            reason: None,
        })
    );
}

#[test]
fn gap_ux_admin_004_server_reason_is_kept_in_the_error() {
    let error = ensure_success_status(400, r#"{"error":"tugas pemblokir ditutup"}"#).unwrap_err();
    assert_eq!(
        error,
        FetchError::HttpStatus {
            status: 400,
            reason: Some("tugas pemblokir ditutup".to_owned()),
        }
    );
    assert_eq!(
        error.to_string(),
        "HTTP status: 400: tugas pemblokir ditutup"
    );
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
    let outcome = decode_or_fallback(ensure_success_status(503, "").map(|()| json!({})), || {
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

#[test]
fn bff_session_body_gives_user_and_csrf_and_rejects_missing_fields() {
    let ok = super::web::decode_session(&json!({"user": "alice", "csrf": "tok"})).unwrap();
    assert_eq!(ok.user, "alice");
    assert_eq!(ok.csrf, "tok");
    assert!(matches!(
        super::web::decode_session(&json!({"user": "alice"})),
        Err(FetchError::InvalidJson(_))
    ));
}

#[test]
fn bff_uses_the_csrf_header_name_from_the_server_contract() {
    assert_eq!(super::web::CSRF_HEADER, "x-plaesy-csrf");
    assert_eq!(super::web::BFF_API_PREFIX, "/bff/api");
}
