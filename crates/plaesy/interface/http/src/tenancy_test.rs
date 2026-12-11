use super::*;
use crate::auth::Verifier;
use axum::body::{to_bytes, Body};
use axum::http::Request;
use jsonwebtoken::{encode, Algorithm, DecodingKey, EncodingKey, Header};
use tower::ServiceExt;

// Kunci uji (lihat testdata/auth/README.txt). Bukan rahasia produksi.
const PRIVATE_PEM: &[u8] = include_bytes!("testdata/auth/private.pem");
const PUBLIC_PEM: &[u8] = include_bytes!("testdata/auth/public.pem");
const ISSUER: &str = "https://auth.example.test/realms/plaesy";
const AUDIENCE: &str = "plaesy-api";

/// Penyimpanan di memori untuk test: menyimpan salinan snapshot.
struct MemStore {
    snapshot: plaesy_domain_identity::tenancy::Snapshot,
}

impl TenancyStorage for MemStore {
    fn load(&mut self) -> Result<Tenancy, String> {
        Ok(Tenancy::from_snapshot(self.snapshot.clone()))
    }

    fn save(&mut self, tenancy: &Tenancy) -> Result<(), String> {
        self.snapshot = tenancy.snapshot();
        Ok(())
    }
}

fn app_with_store() -> (Router, Arc<Mutex<MemStore>>) {
    let key = DecodingKey::from_rsa_pem(PUBLIC_PEM).unwrap();
    let verifier = Verifier::new(
        ISSUER,
        AUDIENCE,
        [("kid-1".to_owned(), Algorithm::RS256, key)],
    );
    let store = Arc::new(Mutex::new(MemStore {
        snapshot: Tenancy::new().snapshot(),
    }));
    let shared: SharedTenancy = store.clone();
    let router = tenancy_router(TenancyApp {
        store: shared,
        verifier: Arc::new(verifier),
        bff: crate::bff::BffSetup::Disabled(Vec::new()),
    });
    (router, store)
}

fn app() -> Router {
    app_with_store().0
}

/// Access token uji untuk `sub` tertentu, ditandatangani kunci uji.
fn token_for(sub: &str) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let claims = serde_json::json!({
        "iss": ISSUER,
        "aud": AUDIENCE,
        "sub": sub,
        "exp": now + 300,
        "iat": now,
    });
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("kid-1".to_owned());
    let key = EncodingKey::from_rsa_pem(PRIVATE_PEM).unwrap();
    encode(&header, &claims, &key).unwrap()
}

async fn send(
    app: &Router,
    method: &str,
    uri: &str,
    actor: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json");
    if let Some(actor) = actor {
        builder = builder.header("authorization", format!("Bearer {}", token_for(actor)));
    }
    let request = builder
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

/// Super admin `root` (lewat bootstrap berbasis token), tenant `org-a` (admin alice),
/// workspace `w1`, proyek `p1`, carol anggota dengan peran member.
async fn seeded() -> Router {
    let app = app();
    let (s, body) = send(&app, "POST", "/v1/tenancy/bootstrap", Some("root"), None).await;
    assert_eq!(s, StatusCode::CREATED);
    assert_eq!(body, json!({"super_admin": "root"}));
    let (s, _) = send(
        &app,
        "POST",
        "/v1/tenancy/orgs",
        Some("root"),
        Some(json!({"id": "org-a", "admin": "alice"})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    for feature in ["tasks", "reports"] {
        let (s, _) = send(
            &app,
            "PUT",
            &format!("/v1/tenancy/orgs/org-a/features/{feature}"),
            Some("root"),
            Some(json!({"status": "active"})),
        )
        .await;
        assert_eq!(s, StatusCode::OK);
    }
    let (s, _) = send(
        &app,
        "POST",
        "/v1/tenancy/orgs/org-a/members",
        Some("root"),
        Some(json!({"user": "carol", "role": "member"})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, _) = send(
        &app,
        "POST",
        "/v1/tenancy/workspaces",
        Some("alice"),
        Some(json!({"id": "w1", "org": "org-a"})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, _) = send(
        &app,
        "POST",
        "/v1/tenancy/projects",
        Some("alice"),
        Some(json!({"id": "p1", "workspace": "w1"})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, _) = send(
        &app,
        "PUT",
        "/v1/tenancy/workspaces/w1/members/carol",
        Some("alice"),
        Some(json!({"role": "member"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    app
}

/// Seeded tenancy plus a second tenant `org-b` (admin bob), so isolation is actually exercised.
async fn seeded_with_org_b() -> Router {
    let app = seeded().await;
    let (s, _) = send(
        &app,
        "POST",
        "/v1/tenancy/orgs",
        Some("root"),
        Some(json!({"id": "org-b", "admin": "bob"})),
    )
    .await;
    assert_eq!(s, StatusCode::CREATED);
    app
}

#[tokio::test]
async fn organization_list_scopes_each_caller_to_their_tenants() {
    let app = seeded_with_org_b().await;

    // Super admin sees every tenant, with no membership role in either.
    let (status, body) = send(&app, "GET", "/v1/tenancy/orgs", Some("root"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([
            {"id": "org-a", "your_role": null, "features": {"reports": "active", "tasks": "active"}},
            {"id": "org-b", "your_role": null, "features": {}}
        ])
    );

    // Tenant admin sees only their own tenant.
    let (status, body) = send(&app, "GET", "/v1/tenancy/orgs", Some("alice"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([{"id": "org-a", "your_role": "admin", "features": {"reports": "active", "tasks": "active"}}])
    );

    // Plain member sees only their tenant, with the member role.
    let (status, body) = send(&app, "GET", "/v1/tenancy/orgs", Some("carol"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([{"id": "org-a", "your_role": "member", "features": {"reports": "active", "tasks": "active"}}])
    );

    // Validly signed user with no membership gets an empty list, not an error.
    let (status, body) = send(&app, "GET", "/v1/tenancy/orgs", Some("outsider"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));

    // The list never includes member lists or other members' user ids.
    let (_, alice_body) = send(&app, "GET", "/v1/tenancy/orgs", Some("alice"), None).await;
    assert!(!alice_body.to_string().contains("members"));
    assert!(!alice_body.to_string().contains("carol"));
    let (_, root_body) = send(&app, "GET", "/v1/tenancy/orgs", Some("root"), None).await;
    assert!(!root_body.to_string().contains("carol"));
}

#[tokio::test]
async fn organization_list_rejects_missing_or_forged_token() {
    let app = app();
    let (status, body) = send(&app, "GET", "/v1/tenancy/orgs", None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "unauthorized"}));

    let request = Request::builder()
        .method("GET")
        .uri("/v1/tenancy/orgs")
        .header("authorization", "Bearer abc.def.ghi")
        .body(Body::empty())
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("www-authenticate").unwrap(),
        "Bearer"
    );
}

#[tokio::test]
async fn missing_token_is_unauthorized_with_challenge() {
    let app = app();
    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/orgs",
        None,
        Some(json!({"id": "org-a", "admin": "alice"})),
    )
    .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(body, json!({"error": "unauthorized"}));
}

#[tokio::test]
async fn forged_token_is_unauthorized() {
    let app = app();
    let request = Request::builder()
        .method("POST")
        .uri("/v1/tenancy/orgs")
        .header("content-type", "application/json")
        .header("authorization", "Bearer abc.def.ghi")
        .body(Body::from(
            json!({"id": "org-a", "admin": "alice"}).to_string(),
        ))
        .unwrap();
    let response = app.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        response.headers().get("www-authenticate").unwrap(),
        "Bearer"
    );
}

#[tokio::test]
async fn bootstrap_uses_token_identity_and_runs_once() {
    let app = app();
    let (s, _) = send(&app, "POST", "/v1/tenancy/bootstrap", Some("root"), None).await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, body) = send(&app, "POST", "/v1/tenancy/bootstrap", Some("mallory"), None).await;
    assert_eq!(s, StatusCode::CONFLICT);
    assert_eq!(body, json!({"error": "already_exists"}));
}

#[tokio::test]
async fn only_super_admin_creates_tenant() {
    let app = app();
    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/orgs",
        Some("alice"),
        Some(json!({"id": "org-a", "admin": "alice"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "not_super_admin"}));
}

#[tokio::test]
async fn member_with_edit_level_is_authorized_and_reports_denial_reasons() {
    let app = seeded().await;
    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/authorize",
        Some("carol"),
        Some(json!({"project": "p1", "feature": "tasks", "level": "edit"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"allowed": true}));

    // The built-in member role is uniform Edit, so a Full request is refused with a reason.
    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/authorize",
        Some("carol"),
        Some(json!({"project": "p1", "feature": "tasks", "level": "full"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "insufficient_level"}));
}

#[tokio::test]
async fn maintenance_refuses_writes_with_reason() {
    let app = seeded().await;
    let (s, _) = send(
        &app,
        "PUT",
        "/v1/tenancy/orgs/org-a/features/reports",
        Some("root"),
        Some(json!({"status": "maintenance"})),
    )
    .await;
    assert_eq!(s, StatusCode::OK);
    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/authorize",
        Some("carol"),
        Some(json!({"project": "p1", "feature": "reports", "level": "edit"})),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, json!({"error": "feature_in_maintenance"}));
}

#[tokio::test]
async fn unknown_role_and_bad_level_are_bad_requests() {
    let app = seeded().await;
    let (status, _) = send(
        &app,
        "PUT",
        "/v1/tenancy/workspaces/w1/members/carol",
        Some("alice"),
        Some(json!({"role": "ghost"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = send(
        &app,
        "PUT",
        "/v1/tenancy/workspaces/w1/roles/analyst",
        Some("alice"),
        Some(json!({"default": "everything"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

/// Permintaan ke rute tenancy dengan body `len` byte. `content_length` mengirim header
/// Content-Length bila `Some`; `None` membuat permintaan tanpa header itu (chunked).
async fn post_body_of_len(app: &Router, len: usize, content_length: Option<usize>) -> StatusCode {
    let body = json!({ "id": "org-a", "admin": "alice", "pad": "x".repeat(len) }).to_string();
    let mut builder = Request::builder()
        .method("POST")
        .uri("/v1/tenancy/orgs")
        .header("content-type", "application/json");
    if let Some(length) = content_length {
        builder = builder.header("content-length", length.to_string());
    }
    let request = builder.body(Body::from(body)).unwrap();
    app.clone().oneshot(request).await.unwrap().status()
}

/// BUG (gap tenancy): body di atas `MAX_BODY_BYTES` ditolak 413 sebelum autentikasi, dengan
/// atau tanpa Content-Length.
#[tokio::test]
async fn tenancy_body_over_limit_is_413_with_or_without_content_length() {
    let app = app();
    let over = crate::MAX_BODY_BYTES as usize;
    assert_eq!(
        post_body_of_len(&app, over, None).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let declared = over + 64;
    assert_eq!(
        post_body_of_len(&app, declared, Some(declared)).await,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

/// Body di bawah batas lolos ke handler, dengan atau tanpa Content-Length. Tanpa token,
/// jawabannya 401 dari handler, bukan 413.
#[tokio::test]
async fn tenancy_body_under_limit_reaches_handler() {
    let app = app();
    let under = 1024;
    assert_eq!(
        post_body_of_len(&app, under, None).await,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        post_body_of_len(&app, under, Some(under + 40)).await,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn member_roster_is_full_for_every_org_member_and_super_admin() {
    let app = seeded_with_org_b().await;
    let (status, body) = send(
        &app,
        "GET",
        "/v1/tenancy/orgs/org-a/members",
        Some("alice"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([{"user": "alice", "role": "admin"}, {"user": "carol", "role": "member"}])
    );

    let (status, body) = send(
        &app,
        "GET",
        "/v1/tenancy/orgs/org-a/members",
        Some("root"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body.as_array().map(Vec::len), Some(2));

    // Owner decision: an ordinary member of the organization also sees the full list.
    let (status, body) = send(
        &app,
        "GET",
        "/v1/tenancy/orgs/org-a/members",
        Some("carol"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!([{"user": "alice", "role": "admin"}, {"user": "carol", "role": "member"}])
    );
}

#[tokio::test]
async fn outsiders_and_missing_scopes_get_the_same_not_found() {
    let app = seeded_with_org_b().await;
    // bob administers org-b, not org-a; outsider belongs to nothing.
    for (path, actor) in [
        ("/v1/tenancy/orgs/org-a/members", "bob"),
        ("/v1/tenancy/orgs/org-a/members", "outsider"),
        ("/v1/tenancy/orgs/org-a/workspaces", "bob"),
        ("/v1/tenancy/orgs/org-a/workspaces", "outsider"),
        ("/v1/tenancy/workspaces/w1/projects", "bob"),
        ("/v1/tenancy/workspaces/w1/projects", "outsider"),
        ("/v1/tenancy/orgs/org-x/members", "alice"),
        ("/v1/tenancy/orgs/org-x/workspaces", "alice"),
        ("/v1/tenancy/workspaces/w9/projects", "alice"),
    ] {
        let (status, body) = send(&app, "GET", path, Some(actor), None).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{actor} on {path}");
        assert_eq!(body, json!({"error": "unknown_scope"}), "{actor} on {path}");
    }
}

#[tokio::test]
async fn workspaces_and_projects_are_listed_for_tenant_members_only() {
    let app = seeded_with_org_b().await;
    let (status, body) = send(
        &app,
        "GET",
        "/v1/tenancy/orgs/org-a/workspaces",
        Some("carol"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([{"id": "w1", "org": "org-a"}]));

    let (status, body) = send(
        &app,
        "GET",
        "/v1/tenancy/workspaces/w1/projects",
        Some("carol"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([{"id": "p1", "workspace": "w1"}]));

    // org-b has no workspace here, so bob's own tenant lists nothing from org-a.
    let (status, body) = send(
        &app,
        "GET",
        "/v1/tenancy/orgs/org-b/workspaces",
        Some("bob"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!([]));
}

#[tokio::test]
async fn new_read_routes_reject_missing_token() {
    let app = seeded_with_org_b().await;
    for path in [
        "/v1/tenancy/orgs/org-a/members",
        "/v1/tenancy/orgs/org-a/workspaces",
        "/v1/tenancy/workspaces/w1/projects",
    ] {
        let (status, body) = send(&app, "GET", path, None, None).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}");
        assert_eq!(body, json!({"error": "unauthorized"}));
    }
}

#[tokio::test]
async fn authorization_contract_preserves_append_only_audit_for_allowed_and_denied() {
    let (app, store) = app_with_store();
    assert_eq!(
        send(&app, "POST", "/v1/tenancy/bootstrap", Some("root"), None)
            .await
            .0,
        StatusCode::CREATED
    );
    assert_eq!(
        send(
            &app,
            "POST",
            "/v1/tenancy/orgs",
            Some("root"),
            Some(json!({"id": "org-a", "admin": "alice"})),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    assert_eq!(
        send(
            &app,
            "POST",
            "/v1/tenancy/workspaces",
            Some("alice"),
            Some(json!({"id": "w1", "org": "org-a"})),
        )
        .await
        .0,
        StatusCode::CREATED
    );
    assert_eq!(
        send(
            &app,
            "POST",
            "/v1/tenancy/projects",
            Some("alice"),
            Some(json!({"id": "p1", "workspace": "w1"})),
        )
        .await
        .0,
        StatusCode::CREATED
    );

    let (feature_status, feature_body) = send(
        &app,
        "PUT",
        "/v1/tenancy/orgs/org-a/features/tasks",
        Some("root"),
        Some(json!({"status": "active"})),
    )
    .await;
    assert_eq!(feature_status, StatusCode::OK, "{feature_body}");

    let before = store.lock().unwrap().snapshot.audit.len();
    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/authorize",
        Some("alice"),
        Some(json!({"project": "p1", "feature": "tasks", "level": "view"})),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({"allowed": true}));
    let after_allowed = store.lock().unwrap().snapshot.audit.len();
    assert_eq!(after_allowed, before + 1);

    let (status, body) = send(
        &app,
        "POST",
        "/v1/tenancy/authorize",
        Some("alice"),
        Some(json!({"project": "missing", "feature": "tasks", "level": "view"})),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body, json!({"error": "unknown_scope"}));
    let store = store.lock().unwrap();
    assert_eq!(store.snapshot.audit.len(), after_allowed + 1);
    let last = store.snapshot.audit.last().unwrap();
    assert!(!last.allowed);
    assert_eq!(
        last.reason,
        Some(plaesy_domain_identity::tenancy::Denial::UnknownScope)
    );
}
