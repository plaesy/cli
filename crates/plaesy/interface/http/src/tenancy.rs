//! Rute HTTP untuk model tenancy (ADR 0012). Hanya memanggil [`Tenancy`]; aturan tetap di domain.
//!
//! Penyimpanan lewat [`TenancyStorage`]. Adapter PostgreSQL disuntikkan dari luar, jadi crate ini
//! tidak bergantung pada driver database.
//!
//! Autentikasi: `Authorization: Bearer <access token>` (JWT OIDC, RFC 9068), diverifikasi lewat
//! [`crate::auth::Verifier`]. Identitas pemanggil adalah `sub`. Pengguna yang belum dikenal
//! didaftarkan saat dirujuk (sebagai pemanggil atau sebagai admin/anggota di body).
//!
//! Rute:
//! - `POST /v1/tenancy/bootstrap` super admin pertama (sekali)
//! - `POST /v1/tenancy/super-admins` super admin baru
//! - `GET /v1/tenancy/orgs` daftar tenant yang boleh dilihat pemanggil (hanya baca)
//! - `POST /v1/tenancy/orgs` buat tenant
//! - `GET /v1/tenancy/orgs/{org}/members` anggota tenant yang boleh dilihat (hanya baca)
//! - `GET /v1/tenancy/orgs/{org}/workspaces` workspace tenant yang boleh dilihat (hanya baca)
//! - `GET /v1/tenancy/workspaces/{ws}/projects` proyek workspace yang boleh dilihat (hanya baca)
//! - `POST /v1/tenancy/orgs/{org}/members` tambah anggota tenant
//! - `PUT /v1/tenancy/orgs/{org}/features/{feature}` status fitur
//! - `POST /v1/tenancy/workspaces` buat workspace
//! - `PUT /v1/tenancy/workspaces/{ws}/roles/{role}` definisikan peran
//! - `PUT /v1/tenancy/workspaces/{ws}/members/{user}` tugaskan peran workspace
//! - `POST /v1/tenancy/projects` buat proyek
//! - `PUT /v1/tenancy/projects/{project}/members/{user}` tugaskan peran proyek
//! - `POST /v1/tenancy/authorize` putuskan akses (dicatat di audit)

use std::sync::{Arc, Mutex};

use crate::auth::Verifier;
use crate::bff::bearer;

use axum::{
    extract::{DefaultBodyLimit, Path, State},
    http::{HeaderMap, StatusCode},
    middleware,
    response::{IntoResponse, Response},
    routing::{get, post, put},
    Json, Router,
};
use plaesy_domain_identity::identity::ProjectId;
use plaesy_domain_identity::tenancy::{
    Denial, FeatureId, FeatureStatus, Level, OrgId, OrgRole, RoleDef, RoleId, Tenancy, UserId,
    WorkspaceId,
};
use serde_json::{json, Value};

/// Status autentikasi: token diverifikasi lewat [`Verifier`], identitas adalah `sub`.
#[derive(Clone)]
pub struct TenancyApp {
    /// Penyimpanan tenancy bersama.
    pub store: SharedTenancy,
    /// Verifikasi access token.
    pub verifier: Arc<Verifier>,
    /// Sign-in BFF (rute `/auth/*`). `None` berarti sign-in belum dikonfigurasi dan rute itu
    /// menjawab `503`. BFF tidak mengubah cara API mengenali pemanggil: API hanya menerima bearer.
    pub bff: crate::bff::BffSetup,
}

/// Penyimpanan tenancy yang disuntikkan dari luar (misalnya adapter PostgreSQL).
pub trait TenancyStorage: Send {
    /// Membaca seluruh state tenancy.
    ///
    /// # Errors
    ///
    /// Pesan kesalahan dari penyimpanan.
    fn load(&mut self) -> Result<Tenancy, String>;

    /// Menulis seluruh state tenancy.
    ///
    /// # Errors
    ///
    /// Pesan kesalahan dari penyimpanan.
    fn save(&mut self, tenancy: &Tenancy) -> Result<(), String>;
}

/// Penyimpanan bersama yang dipakai semua handler. Akses diserialkan lewat mutex.
pub type SharedTenancy = Arc<Mutex<dyn TenancyStorage>>;

/// Router tenancy. Gabungkan ke router utama dengan `Router::merge`.
///
/// Batas body sama dengan router dokumen (`router`): `Content-Length` dicek di muka, dan
/// `DefaultBodyLimit` membatasi byte yang benar-benar dibaca (termasuk chunked). Layer ini
/// dipasang di sini, bukan di `router`, karena `merge` tidak membawa layer milik router lain.
pub fn tenancy_router(app: TenancyApp) -> Router {
    tenancy_router_with(app, Router::new())
}

/// Sama dengan [`tenancy_router`], tetapi proxy `/bff/api/*` juga bisa meneruskan ke `extra`: router
/// API lain di proses yang sama (misalnya `/v1/tasks`). Hanya path yang ada di allowlist proxy yang
/// sampai ke sana, dengan bearer dari sesi.
pub fn tenancy_router_with(app: TenancyApp, extra: Router) -> Router {
    let api = Router::new()
        .route("/v1/tenancy/bootstrap", post(bootstrap))
        .route("/v1/tenancy/super-admins", post(add_super_admin))
        .route("/v1/tenancy/orgs", get(list_orgs).post(create_org))
        .route(
            "/v1/tenancy/orgs/{org}/members",
            get(list_org_members).post(add_org_member),
        )
        .route(
            "/v1/tenancy/orgs/{org}/workspaces",
            get(list_org_workspaces),
        )
        .route(
            "/v1/tenancy/workspaces/{ws}/projects",
            get(list_workspace_projects),
        )
        .route(
            "/v1/tenancy/orgs/{org}/features/{feature}",
            put(set_feature),
        )
        .route("/v1/tenancy/workspaces", post(create_workspace))
        .route("/v1/tenancy/workspaces/{ws}/roles/{role}", put(define_role))
        .route(
            "/v1/tenancy/workspaces/{ws}/members/{user}",
            put(assign_ws_role),
        )
        .route("/v1/tenancy/projects", post(create_project))
        .route(
            "/v1/tenancy/projects/{project}/members/{user}",
            put(set_project_role),
        )
        .route("/v1/tenancy/authorize", post(authorize))
        // CSRF guard hanya untuk rute BFF. Rute API tidak memakai cookie, sehingga cookie di sana
        // ditolak `401` oleh `actor`, bukan diperiksa CSRF-nya.
        .merge(
            crate::bff::routes().layer(axum::middleware::from_fn_with_state(
                app.clone(),
                crate::bff::csrf_guard,
            )),
        )
        .with_state(app.clone());
    // Proxy `/bff/api/*` memanggil router API ini di proses yang sama, dengan bearer dari sesi.
    let proxy = crate::bff::proxy_routes(app, api.clone().merge(extra));
    // Batas body dari main berlaku untuk seluruh router tenancy, termasuk jalur proxy.
    api.merge(proxy)
        .layer(DefaultBodyLimit::max(super::MAX_BODY_BYTES as usize))
        .layer(middleware::from_fn(super::body_limit_middleware))
}

/// Menjalankan `f` atas tenancy yang dimuat tanpa menyimpan kembali. Dipakai untuk rute baca.
/// Galat domain dipetakan seperti rute tulis; hasil sukses dikirim dengan `200`.
async fn read<F>(store: SharedTenancy, f: F) -> Response
where
    F: FnOnce(&Tenancy) -> Result<Value, Denial> + Send + 'static,
{
    let joined = tokio::task::spawn_blocking(move || -> Result<Response, String> {
        let mut storage = store
            .lock()
            .map_err(|_| "penyimpanan terkunci".to_owned())?;
        let tenancy = storage.load()?;
        Ok(match f(&tenancy) {
            Ok(body) => (StatusCode::OK, Json(body)).into_response(),
            Err(denial) => denial_response(&denial),
        })
    })
    .await;
    match joined {
        Ok(Ok(response)) => response,
        Ok(Err(message)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": message })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "tugas pemblokir ditutup" })),
        )
            .into_response(),
    }
}

/// Menjalankan `f` atas tenancy yang dimuat, lalu menyimpan hasilnya. Audit dicatat walaupun
/// keputusan ditolak, sehingga penyimpanan selalu ditulis.
async fn run<F>(store: SharedTenancy, known: Vec<UserId>, f: F) -> Response
where
    F: FnOnce(&mut Tenancy) -> Result<(StatusCode, Value), Denial> + Send + 'static,
{
    let joined = tokio::task::spawn_blocking(move || -> Result<Response, String> {
        let mut storage = store
            .lock()
            .map_err(|_| "penyimpanan terkunci".to_owned())?;
        let mut tenancy = storage.load()?;
        for user in known {
            tenancy.register_user(user);
        }
        let outcome = f(&mut tenancy);
        storage.save(&tenancy)?;
        Ok(match outcome {
            Ok((status, body)) => (status, Json(body)).into_response(),
            Err(denial) => denial_response(&denial),
        })
    })
    .await;
    match joined {
        Ok(Ok(response)) => response,
        Ok(Err(message)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": message })),
        )
            .into_response(),
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "tugas pemblokir ditutup" })),
        )
            .into_response(),
    }
}

fn error(status: StatusCode, message: &str) -> Response {
    (status, Json(json!({ "error": message }))).into_response()
}

/// Sama seperti [`error`], dibungkus `Box` agar tipe `Err` tetap kecil.
fn boxed(status: StatusCode, message: &str) -> Box<Response> {
    Box::new(error(status, message))
}

/// Memetakan alasan domain ke kode HTTP.
fn denial_response(denial: &Denial) -> Response {
    let status = match denial {
        Denial::UnknownPrincipal => StatusCode::UNAUTHORIZED,
        Denial::UnknownScope => StatusCode::NOT_FOUND,
        Denial::UnknownRole => StatusCode::BAD_REQUEST,
        Denial::AlreadyExists => StatusCode::CONFLICT,
        Denial::NotMember
        | Denial::InsufficientLevel
        | Denial::FeatureDisabled
        | Denial::FeatureInMaintenance
        | Denial::NotSuperAdmin
        | Denial::NotOwner
        | Denial::WrongProject
        | Denial::NoGrant
        | Denial::Revoked
        | Denial::NoPendingTransfer => StatusCode::FORBIDDEN,
    };
    (status, Json(json!({ "error": denial.as_str() }))).into_response()
}

/// Membaca identitas pemanggil dari `Authorization: Bearer <token>` saja. Cookie sesi tidak
/// pernah diterima di rute API; permintaan tanpa bearer yang valid ditolak dengan `401` dan
/// `WWW-Authenticate`.
fn actor(app: &TenancyApp, headers: &HeaderMap) -> Result<UserId, Box<Response>> {
    let Some(token) = bearer(headers) else {
        return Err(Box::new(unauthorized()));
    };
    match app.verifier.verify(token) {
        Ok(sub) => Ok(UserId::new(sub)),
        Err(_) => Err(Box::new(unauthorized())),
    }
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(axum::http::header::WWW_AUTHENTICATE, "Bearer")],
        Json(json!({ "error": "unauthorized" })),
    )
        .into_response()
}

fn text(body: &Value, key: &str) -> Result<String, Box<Response>> {
    body.get(key)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            boxed(
                StatusCode::BAD_REQUEST,
                &format!("field {key} wajib berupa teks"),
            )
        })
}

fn parse_or<T>(value: &str, parse: fn(&str) -> Option<T>, what: &str) -> Result<T, Box<Response>> {
    parse(value).ok_or_else(|| {
        boxed(
            StatusCode::BAD_REQUEST,
            &format!("{what} tidak dikenal: {value}"),
        )
    })
}

fn level_of(value: &Value, what: &str) -> Result<Level, Box<Response>> {
    let text = value.as_str().ok_or_else(|| {
        boxed(
            StatusCode::BAD_REQUEST,
            &format!("{what} harus berupa teks"),
        )
    })?;
    parse_or(text, Level::parse, what)
}

/// Membaca definisi peran: `{"default": "view", "overrides": {"tasks": "full"}}`.
fn role_def(body: &Value) -> Result<RoleDef, Box<Response>> {
    let default = level_of(
        body.get("default")
            .ok_or_else(|| boxed(StatusCode::BAD_REQUEST, "field default wajib diisi"))?,
        "default",
    )?;
    let mut overrides = std::collections::BTreeMap::new();
    if let Some(map) = body.get("overrides").and_then(Value::as_object) {
        for (feature, level) in map {
            overrides.insert(FeatureId::new(feature), level_of(level, "level")?);
        }
    }
    Ok(RoleDef { default, overrides })
}

fn ok(body: Value) -> (StatusCode, Value) {
    (StatusCode::OK, body)
}

fn created(body: Value) -> (StatusCode, Value) {
    (StatusCode::CREATED, body)
}

async fn bootstrap(State(app): State<TenancyApp>, headers: HeaderMap) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let name = actor.as_str().to_owned();
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.bootstrap_super_admin(&actor)?;
        Ok(created(json!({ "super_admin": name })))
    })
    .await
}

async fn add_super_admin(
    State(app): State<TenancyApp>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let user = match text(&body, "user") {
        Ok(v) => v,
        Err(response) => return *response,
    };
    run(
        app.store.clone(),
        vec![actor.clone(), UserId::new(&user)],
        move |t| {
            t.add_super_admin(&actor, UserId::new(&user))?;
            Ok(created(json!({ "super_admin": user })))
        },
    )
    .await
}

async fn create_org(
    State(app): State<TenancyApp>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let (id, admin) = match (text(&body, "id"), text(&body, "admin")) {
        (Ok(id), Ok(admin)) => (id, admin),
        (Err(response), _) | (_, Err(response)) => return *response,
    };
    run(
        app.store.clone(),
        vec![actor.clone(), UserId::new(&admin)],
        move |t| {
            t.create_org(&actor, OrgId::new(&id), &UserId::new(&admin))?;
            Ok(created(json!({ "id": id, "admin": admin })))
        },
    )
    .await
}

async fn add_org_member(
    State(app): State<TenancyApp>,
    Path(org): Path<String>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let (user, role) = match (text(&body, "user"), text(&body, "role")) {
        (Ok(user), Ok(role)) => (user, role),
        (Err(response), _) | (_, Err(response)) => return *response,
    };
    let role = match parse_or(&role, OrgRole::parse, "peran organisasi") {
        Ok(v) => v,
        Err(response) => return *response,
    };
    run(
        app.store.clone(),
        vec![actor.clone(), UserId::new(&user)],
        move |t| {
            t.add_org_member(&actor, &OrgId::new(&org), UserId::new(&user), role)?;
            Ok(created(json!({ "user": user })))
        },
    )
    .await
}

async fn set_feature(
    State(app): State<TenancyApp>,
    Path((org, feature)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let status = match text(&body, "status") {
        Ok(text) => match parse_or(&text, FeatureStatus::parse, "status fitur") {
            Ok(status) => status,
            Err(response) => return *response,
        },
        Err(response) => return *response,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.set_org_feature_status(&actor, &OrgId::new(&org), FeatureId::new(&feature), status)?;
        Ok(ok(json!({ "feature": feature, "status": status.as_str() })))
    })
    .await
}

/// Daftar tenant yang boleh dilihat pemanggil: super admin melihat semua, pengguna lain hanya
/// tenant tempat ia menjadi anggota. Hanya membaca: penyimpanan tidak ditulis, dan pengguna
/// tidak didaftarkan. Pemanggil tanpa akses mendapat daftar kosong, bukan galat. Tidak ada daftar
/// anggota dalam respons. Fitur yang nonaktif tidak disimpan, jadi tidak muncul di `features`.
async fn list_orgs(State(app): State<TenancyApp>, headers: HeaderMap) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    read(app.store.clone(), move |tenancy| {
        Ok(Value::Array(
            tenancy
                .orgs_visible_to(&actor)
                .into_iter()
                .map(|view| {
                    let features: serde_json::Map<String, Value> = view
                        .features
                        .iter()
                        .map(|(feature, status)| {
                            (feature.as_str().to_owned(), json!(status.as_str()))
                        })
                        .collect();
                    json!({
                        "id": view.id.as_str(),
                        "your_role": view.your_role.map(OrgRole::as_str),
                        "features": features,
                    })
                })
                .collect(),
        ))
    })
    .await
}

/// Anggota tenant yang boleh dilihat pemanggil: semua anggota tenant dan super admin melihat
/// daftar lengkap (keputusan pemilik, dapat dicabut); pihak lain mendapat `404`.
async fn list_org_members(
    State(app): State<TenancyApp>,
    Path(org): Path<String>,
    headers: HeaderMap,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    read(app.store.clone(), move |tenancy| {
        let members = tenancy.org_members_visible_to(&actor, &OrgId::new(&org))?;
        Ok(Value::Array(
            members
                .into_iter()
                .map(|(user, role)| json!({"user": user.as_str(), "role": role.as_str()}))
                .collect(),
        ))
    })
    .await
}

/// Workspace dalam tenant yang boleh dilihat pemanggil (anggota tenant atau super admin).
async fn list_org_workspaces(
    State(app): State<TenancyApp>,
    Path(org): Path<String>,
    headers: HeaderMap,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    read(app.store.clone(), move |tenancy| {
        let org_id = OrgId::new(&org);
        let workspaces = tenancy.org_workspaces_visible_to(&actor, &org_id)?;
        Ok(Value::Array(
            workspaces
                .into_iter()
                .map(|ws| json!({"id": ws.as_str(), "org": org_id.as_str()}))
                .collect(),
        ))
    })
    .await
}

/// Proyek dalam workspace yang boleh dilihat pemanggil. Tenant diambil dari workspace tersimpan.
async fn list_workspace_projects(
    State(app): State<TenancyApp>,
    Path(ws): Path<String>,
    headers: HeaderMap,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    read(app.store.clone(), move |tenancy| {
        let ws_id = WorkspaceId::new(&ws);
        let projects = tenancy.workspace_projects_visible_to(&actor, &ws_id)?;
        Ok(Value::Array(
            projects
                .into_iter()
                .map(|project| json!({"id": project.as_str(), "workspace": ws_id.as_str()}))
                .collect(),
        ))
    })
    .await
}

async fn create_workspace(
    State(app): State<TenancyApp>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let (id, org) = match (text(&body, "id"), text(&body, "org")) {
        (Ok(id), Ok(org)) => (id, org),
        (Err(response), _) | (_, Err(response)) => return *response,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.create_workspace(WorkspaceId::new(&id), &OrgId::new(&org), &actor)?;
        Ok(created(json!({ "id": id, "org": org })))
    })
    .await
}

async fn define_role(
    State(app): State<TenancyApp>,
    Path((ws, role)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let def = match role_def(&body) {
        Ok(def) => def,
        Err(response) => return *response,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.define_role(&actor, &WorkspaceId::new(&ws), RoleId::new(&role), def)?;
        Ok(ok(json!({ "workspace": ws, "role": role })))
    })
    .await
}

async fn assign_ws_role(
    State(app): State<TenancyApp>,
    Path((ws, user)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let role = match text(&body, "role") {
        Ok(role) => role,
        Err(response) => return *response,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.assign_workspace_role(
            &actor,
            &WorkspaceId::new(&ws),
            UserId::new(&user),
            RoleId::new(&role),
        )?;
        Ok(ok(json!({ "workspace": ws, "user": user, "role": role })))
    })
    .await
}

async fn create_project(
    State(app): State<TenancyApp>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let (id, workspace) = match (text(&body, "id"), text(&body, "workspace")) {
        (Ok(id), Ok(workspace)) => (id, workspace),
        (Err(response), _) | (_, Err(response)) => return *response,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.create_project(ProjectId::new(&id), &WorkspaceId::new(&workspace), &actor)?;
        Ok(created(json!({ "id": id, "workspace": workspace })))
    })
    .await
}

async fn set_project_role(
    State(app): State<TenancyApp>,
    Path((project, user)): Path<(String, String)>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let role = match text(&body, "role") {
        Ok(role) => role,
        Err(response) => return *response,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.set_project_role(
            &actor,
            &ProjectId::new(&project),
            UserId::new(&user),
            RoleId::new(&role),
        )?;
        Ok(ok(
            json!({ "project": project, "user": user, "role": role }),
        ))
    })
    .await
}

async fn authorize(
    State(app): State<TenancyApp>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    let actor = match actor(&app, &headers) {
        Ok(v) => v,
        Err(response) => return *response,
    };
    let (project, feature) = match (text(&body, "project"), text(&body, "feature")) {
        (Ok(project), Ok(feature)) => (project, feature),
        (Err(response), _) | (_, Err(response)) => return *response,
    };
    let needed = match body.get("level") {
        Some(value) => match level_of(value, "level") {
            Ok(level) => level,
            Err(response) => return *response,
        },
        None => Level::View,
    };
    run(app.store.clone(), vec![actor.clone()], move |t| {
        t.authorize_user(
            &actor,
            &ProjectId::new(&project),
            &FeatureId::new(&feature),
            needed,
        )?;
        Ok(ok(json!({ "allowed": true })))
    })
    .await
}

#[cfg(test)]
#[path = "tenancy_test.rs"]
mod tenancy_test;
