//! Transport HTTP async untuk klien web (fitur `web`): `fetch` lewat gloo-net.
//! Jalur ini terpisah dari [`Transport`] sinkron di `mod.rs` karena browser fetch async.

use gloo_net::http::Request as FetchRequest;
use serde_json::{json, Value};
use std::fmt;

/// Galat transport fetch di browser.
#[derive(Debug, Clone, PartialEq)]
pub enum FetchError {
    Network(String),
    /// Non-success status. `reason` is the server's `error` text when the body has one.
    HttpStatus {
        status: u16,
        reason: Option<String>,
    },
    InvalidJson(String),
}

impl fmt::Display for FetchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Network(msg) => write!(f, "jaringan: {msg}"),
            Self::HttpStatus {
                status,
                reason: None,
            } => write!(f, "HTTP status: {status}"),
            Self::HttpStatus {
                status,
                reason: Some(reason),
            } => write!(f, "HTTP status: {status}: {reason}"),
            Self::InvalidJson(msg) => write!(f, "JSON tidak valid: {msg}"),
        }
    }
}

impl std::error::Error for FetchError {}

/// Mengirim GET permintaan dan mengembalikan body sebagai JSON.
///
/// # Errors
///
/// Galat jaringan atau body bukan JSON.
pub async fn get_json(url: &str) -> Result<Value, FetchError> {
    let resp = FetchRequest::get(url)
        .send()
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|e| FetchError::InvalidJson(e.to_string()))
}

/// Mengirim PUT permintaan dengan body JSON.
///
/// # Errors
///
/// Galat jaringan.
pub async fn put_json(url: &str, body: &Value) -> Result<u16, FetchError> {
    let resp = FetchRequest::put(url)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .map_err(|e| FetchError::Network(e.to_string()))?
        .send()
        .await
        .map_err(|e| FetchError::Network(e.to_string()))?;
    Ok(resp.status())
}

/// Hasil validasi flow yang dikembalikan oleh API server.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationReport {
    pub valid: bool,
    pub errors: Vec<String>,
}

/// Sumber report validasi.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSource {
    Server,
    LocalFallback,
}

/// Report validasi beserta sumbernya.
#[derive(Debug, Clone, PartialEq)]
pub struct ValidationOutcome {
    pub report: ValidationReport,
    pub source: ValidationSource,
}

/// Reject non-success HTTP responses before decoding an API body.
pub(super) fn ensure_success_status(status: u16, body: &str) -> Result<(), FetchError> {
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(FetchError::HttpStatus {
            status,
            reason: super::error_reason(body),
        })
    }
}

/// Membaca kontrak response `/v1/validate`.
///
/// Endpoint mengirim `{ "ir": Value, "valid": bool, "errors": [string] }` dengan
/// status 200 untuk hasil valid maupun tidak valid. Hanya `valid` dan `errors` yang
/// digunakan oleh adapter ini.
pub fn decode_validation_report(value: &Value) -> Result<ValidationReport, FetchError> {
    let valid = value.get("valid").and_then(Value::as_bool).ok_or_else(|| {
        FetchError::InvalidJson("field valid tidak ada atau bukan boolean".into())
    })?;
    let errors = value
        .get("errors")
        .and_then(Value::as_array)
        .ok_or_else(|| FetchError::InvalidJson("field errors tidak ada atau bukan array".into()))?
        .iter()
        .map(|error| {
            error
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| FetchError::InvalidJson("elemen errors harus berupa string".into()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ValidationReport { valid, errors })
}

/// Resolve an optional build-time API base URL, accepting HTTP(S) only.
pub fn configured_api_base_url(value: Option<&str>) -> Option<String> {
    let value = value?.trim().trim_end_matches('/');
    let parsed = url::Url::parse(value).ok()?;
    let host = parsed.host()?;
    let valid_host = match host {
        url::Host::Ipv4(_) | url::Host::Ipv6(_) => true,
        url::Host::Domain(domain) => valid_http_host(domain),
    };
    if !matches!(parsed.scheme(), "http" | "https")
        || !valid_host
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || !matches!(parsed.path(), "" | "/")
        || parsed.query().is_some()
        || parsed.fragment().is_some()
        || value.chars().any(char::is_whitespace)
    {
        return None;
    }
    Some(parsed.origin().ascii_serialization())
}

fn valid_http_host(host: &str) -> bool {
    if host.parse::<std::net::IpAddr>().is_ok() || host.eq_ignore_ascii_case("localhost") {
        return true;
    }

    host.split('.').all(|label| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    })
}

/// Memakai hasil server jika body sesuai kontrak; selain itu panggil fallback lokal.
pub fn decode_or_fallback(
    response: Result<Value, FetchError>,
    fallback: impl FnOnce() -> ValidationReport,
) -> ValidationOutcome {
    match response.and_then(|value| decode_validation_report(&value)) {
        Ok(report) => ValidationOutcome {
            report,
            source: ValidationSource::Server,
        },
        Err(_) => ValidationOutcome {
            report: fallback(),
            source: ValidationSource::LocalFallback,
        },
    }
}

/// Builds a request for an existing authenticated tenancy mutation route.
#[must_use]
pub fn tenancy_request(method: &'static str, path: &str, body: Option<Value>) -> super::Request {
    super::Request {
        method,
        path: path.to_owned(),
        body,
    }
}

/// Build the bootstrap request, which the server accepts only for the first local super-admin.
#[must_use]
pub fn tenancy_bootstrap_request() -> super::Request {
    tenancy_request("POST", "/v1/tenancy/bootstrap", None)
}

/// Build an organization creation request.
#[must_use]
pub fn tenancy_create_org_request(id: &str, admin: &str) -> super::Request {
    tenancy_request(
        "POST",
        "/v1/tenancy/orgs",
        Some(serde_json::json!({"id": id, "admin": admin})),
    )
}

/// Build an organization-member assignment request.
#[must_use]
pub fn tenancy_add_org_member_request(org: &str, user: &str, role: &str) -> super::Request {
    tenancy_request(
        "POST",
        &format!("/v1/tenancy/orgs/{}/members", super::encode_segment(org)),
        Some(serde_json::json!({"user": user, "role": role})),
    )
}

/// Build workspace creation request.
#[must_use]
pub fn tenancy_create_workspace_request(id: &str, org: &str) -> super::Request {
    tenancy_request(
        "POST",
        "/v1/tenancy/workspaces",
        Some(serde_json::json!({"id": id, "org": org})),
    )
}

/// Build workspace role assignment request.
#[must_use]
pub fn tenancy_assign_workspace_role_request(
    workspace: &str,
    user: &str,
    role: &str,
) -> super::Request {
    tenancy_request(
        "PUT",
        &format!(
            "/v1/tenancy/workspaces/{}/members/{}",
            super::encode_segment(workspace),
            super::encode_segment(user)
        ),
        Some(serde_json::json!({"role": role})),
    )
}

/// Build workspace role definition request.
#[must_use]
pub fn tenancy_define_role_request(
    workspace: &str,
    role: &str,
    definition: Value,
) -> super::Request {
    tenancy_request(
        "PUT",
        &format!(
            "/v1/tenancy/workspaces/{}/roles/{}",
            super::encode_segment(workspace),
            super::encode_segment(role)
        ),
        Some(definition),
    )
}

/// Build project creation request.
#[must_use]
pub fn tenancy_create_project_request(id: &str, workspace: &str) -> super::Request {
    tenancy_request(
        "POST",
        "/v1/tenancy/projects",
        Some(serde_json::json!({"id": id, "workspace": workspace})),
    )
}

/// Build project role assignment request.
#[must_use]
pub fn tenancy_assign_project_role_request(
    project: &str,
    user: &str,
    role: &str,
) -> super::Request {
    tenancy_request(
        "PUT",
        &format!(
            "/v1/tenancy/projects/{}/members/{}",
            super::encode_segment(project),
            super::encode_segment(user)
        ),
        Some(serde_json::json!({"role": role})),
    )
}

/// Build organization feature status request.
#[must_use]
pub fn tenancy_set_feature_request(org: &str, feature: &str, status: &str) -> super::Request {
    tenancy_request(
        "PUT",
        &format!(
            "/v1/tenancy/orgs/{}/features/{}",
            super::encode_segment(org),
            super::encode_segment(feature)
        ),
        Some(serde_json::json!({"status": status})),
    )
}

/// Build super-admin grant request.
#[must_use]
pub fn tenancy_add_super_admin_request(user: &str) -> super::Request {
    tenancy_request(
        "POST",
        "/v1/tenancy/super-admins",
        Some(serde_json::json!({"user": user})),
    )
}

/// One organization as returned by `GET /v1/tenancy/orgs`. The response has no member lists.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgSummary {
    /// Tenant identity.
    pub id: String,
    /// `admin` or `member` for the caller, or `None` for a super admin who is not a member.
    pub your_role: Option<String>,
    /// Stored feature statuses (`active` or `maintenance`), sorted by feature name.
    pub features: Vec<(String, String)>,
}

/// Path of the organization list. The server returns only tenants the caller may see.
#[must_use]
pub fn tenancy_list_orgs_path() -> &'static str {
    "/v1/tenancy/orgs"
}

/// Path of one organization's member list.
#[must_use]
pub fn tenancy_list_org_members_path(org: &str) -> String {
    format!("/v1/tenancy/orgs/{}/members", super::encode_segment(org))
}

/// Path of one organization's workspace list.
#[must_use]
pub fn tenancy_list_org_workspaces_path(org: &str) -> String {
    format!("/v1/tenancy/orgs/{}/workspaces", super::encode_segment(org))
}

/// Path of one workspace's project list.
#[must_use]
pub fn tenancy_list_workspace_projects_path(ws: &str) -> String {
    format!(
        "/v1/tenancy/workspaces/{}/projects",
        super::encode_segment(ws)
    )
}

/// One member of an organization, as returned by the member list route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrgMember {
    /// User identity.
    pub user: String,
    /// `admin` or `member`.
    pub role: String,
}

/// Decodes the member list strictly. An unexpected shape is an error, never a partial list.
///
/// # Errors
///
/// `InvalidJson` if the value is not an array of well-formed member objects.
pub fn decode_member_list(value: &Value) -> Result<Vec<OrgMember>, FetchError> {
    let items = value
        .as_array()
        .ok_or_else(|| FetchError::InvalidJson("member list is not an array".to_owned()))?;
    items
        .iter()
        .map(|item| {
            let user = item
                .get("user")
                .and_then(Value::as_str)
                .filter(|user| !user.is_empty())
                .ok_or_else(|| FetchError::InvalidJson("member user missing".to_owned()))?;
            let role = match item.get("role").and_then(Value::as_str) {
                Some(role @ ("admin" | "member")) => role,
                _ => return Err(FetchError::InvalidJson("unknown member role".to_owned())),
            };
            Ok(OrgMember {
                user: user.to_owned(),
                role: role.to_owned(),
            })
        })
        .collect()
}

/// Decodes the organization list strictly. An unexpected shape is an error, never a partial list.
///
/// # Errors
///
/// `InvalidJson` if the value is not an array of well-formed organization objects.
pub fn decode_org_list(value: &Value) -> Result<Vec<OrgSummary>, FetchError> {
    let items = value
        .as_array()
        .ok_or_else(|| FetchError::InvalidJson("organization list is not an array".to_owned()))?;
    items
        .iter()
        .map(|item| {
            let id = item
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .ok_or_else(|| FetchError::InvalidJson("organization id missing".to_owned()))?;
            let your_role = match item.get("your_role") {
                Some(Value::Null) => None,
                Some(Value::String(role)) if role == "admin" || role == "member" => {
                    Some(role.clone())
                }
                _ => return Err(FetchError::InvalidJson("unknown your_role".to_owned())),
            };
            let stored = item
                .get("features")
                .and_then(Value::as_object)
                .ok_or_else(|| FetchError::InvalidJson("features missing".to_owned()))?;
            let mut features = Vec::with_capacity(stored.len());
            for (name, status) in stored {
                match status.as_str() {
                    Some(status @ ("active" | "maintenance")) => {
                        features.push((name.clone(), status.to_owned()));
                    }
                    _ => return Err(FetchError::InvalidJson("unknown feature status".to_owned())),
                }
            }
            features.sort();
            Ok(OrgSummary {
                id: id.to_owned(),
                your_role,
                features,
            })
        })
        .collect()
}

/// Sends an authenticated GET and returns the JSON body. The token is used for this request only
/// and is never stored, the same rule as [`authorized_json_mutation`].
///
/// # Errors
///
/// Network errors, non-success HTTP status, or a non-JSON response.
pub async fn authorized_json_get(
    base_url: &str,
    path: &str,
    access_token: &str,
) -> Result<Value, FetchError> {
    let url = format!("{}{}", base_url.trim_end_matches('/'), path);
    let response = FetchRequest::get(&url)
        .header("Authorization", &format!("Bearer {access_token}"))
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}

/// Sends an authenticated JSON mutation. The caller must keep `access_token` in
/// volatile memory; this function never persists it.
///
/// # Errors
///
/// Network errors, non-success HTTP status, or a non-JSON response.
pub async fn authorized_json_mutation(
    base_url: &str,
    request: &super::Request,
    access_token: &str,
) -> Result<Value, FetchError> {
    let url = format!("{}{}", base_url.trim_end_matches('/'), request.path);
    let mut builder = match request.method {
        "POST" => FetchRequest::post(&url),
        "PUT" => FetchRequest::put(&url),
        _ => {
            return Err(FetchError::Network(
                "unsupported mutation method".to_owned(),
            ))
        }
    };
    builder = builder
        .header("Content-Type", "application/json")
        .header("Authorization", &format!("Bearer {access_token}"));
    let body = request
        .body
        .as_ref()
        .map_or_else(String::new, Value::to_string);
    let response = builder
        .body(body)
        .map_err(|error| FetchError::Network(error.to_string()))?
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}

/// Prefiks rute BFF. API tenancy dipanggil lewat `/bff/api/...` dengan cookie sesi; token akses
/// tidak pernah sampai ke browser.
pub const BFF_API_PREFIX: &str = "/bff/api";

/// Header yang membawa token CSRF pada permintaan tak-aman dengan cookie sesi.
pub const CSRF_HEADER: &str = "x-plaesy-csrf";

/// Sesi aktif dari `GET /auth/session`: identitas (`sub`) dan token CSRF untuk halaman ini.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInfo {
    pub user: String,
    pub csrf: String,
}

/// Membaca body `/auth/session`: `{ "user": string, "csrf": string }`.
///
/// # Errors
///
/// Field `user` atau `csrf` tidak ada atau bukan string.
pub fn decode_session(value: &Value) -> Result<SessionInfo, FetchError> {
    let field = |name: &str| {
        value
            .get(name)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| FetchError::InvalidJson(format!("field {name} tidak ada")))
    };
    Ok(SessionInfo {
        user: field("user")?,
        csrf: field("csrf")?,
    })
}

/// GET same-origin tanpa header otorisasi. Cookie sesi ikut terkirim oleh browser.
async fn same_origin_get(path: &str) -> Result<Value, FetchError> {
    let response = FetchRequest::get(path)
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}

/// Membaca sesi aktif. `HttpStatus { status: 401 }` berarti belum login; `503` berarti sign-in
/// tidak tersedia di server ini.
///
/// # Errors
///
/// Galat jaringan, status non-sukses, atau body yang tidak sesuai kontrak.
pub async fn bff_session() -> Result<SessionInfo, FetchError> {
    decode_session(&same_origin_get("/auth/session").await?)
}

/// GET tenancy lewat BFF. `path` adalah path API, misalnya `/v1/tenancy/orgs`.
///
/// # Errors
///
/// Galat jaringan, status non-sukses (termasuk `401` bila sesi habis), atau body bukan JSON.
pub async fn bff_get(path: &str) -> Result<Value, FetchError> {
    same_origin_get(&format!("{BFF_API_PREFIX}{path}")).await
}

/// Mutasi tenancy lewat BFF dengan token CSRF pada header `x-plaesy-csrf`. Token dipegang
/// pemanggil dalam memori dan tidak disimpan di sini.
///
/// # Errors
///
/// Galat jaringan, status non-sukses (`403` bila CSRF salah), atau body bukan JSON.
pub async fn bff_mutation(request: &super::Request, csrf: &str) -> Result<Value, FetchError> {
    let url = format!("{BFF_API_PREFIX}{}", request.path);
    let builder = match request.method {
        "POST" => FetchRequest::post(&url),
        "PUT" => FetchRequest::put(&url),
        _ => {
            return Err(FetchError::Network(
                "unsupported mutation method".to_owned(),
            ))
        }
    };
    let body = request
        .body
        .as_ref()
        .map_or_else(String::new, Value::to_string);
    let response = builder
        .header("Content-Type", "application/json")
        .header(CSRF_HEADER, csrf)
        .body(body)
        .map_err(|error| FetchError::Network(error.to_string()))?
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}

/// Mengakhiri sesi di server (`POST /auth/logout`, tanggapan `204`). Cookie sesi dihapus oleh
/// server lewat `Set-Cookie`.
///
/// # Errors
///
/// Galat jaringan atau status non-sukses (`401` bila sesi sudah tidak ada).
pub async fn bff_logout(csrf: &str) -> Result<(), FetchError> {
    let response = FetchRequest::post("/auth/logout")
        .header(CSRF_HEADER, csrf)
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)
}

/// Membuat endpoint dan request validasi menggunakan route builder kanonis.
#[must_use]
pub fn validation_request_url(base_url: &str, document: Value) -> (String, super::Request) {
    let request = super::validate(document);
    let url = format!("{}{}", base_url.trim_end_matches('/'), request.path);
    (url, request)
}

/// Memvalidasi dokumen lewat `POST {base_url}/v1/validate` menggunakan route builder kanonis.
///
/// # Errors
///
/// Galat jaringan atau balasan bukan JSON dengan field `valid` boolean dan `errors` string array.
pub async fn validate_document(
    base_url: &str,
    document: &Value,
) -> Result<ValidationReport, FetchError> {
    let (url, request) = validation_request_url(base_url, document.clone());
    let body = request.body.unwrap_or(Value::Null);
    let value = post_json(&url, &body).await?;
    decode_validation_report(&value)
}

/// Mengirim POST JSON dan membaca balasan JSON meski HTTP status non-2xx.
///
/// Validation endpoint currently returns 200 for both valid and invalid reports;
/// malformed requests and infrastructure errors remain network/HTTP errors.
///
/// # Errors
///
/// Galat jaringan atau body bukan JSON.
pub async fn post_json(url: &str, body: &Value) -> Result<Value, FetchError> {
    let response = FetchRequest::post(url)
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .map_err(|error| FetchError::Network(error.to_string()))?
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}

/// Memeriksa apakah server tersedia dengan GET `/v1/health`.
pub async fn is_server_available(base_url: &str) -> bool {
    let url = format!("{}/v1/health", base_url.trim_end_matches('/'));
    get_json(&url).await.is_ok()
}

/// Menjalankan satu flow melalui development run API dan mengembalikan snapshot akhirnya.
///
/// Endpoint ini sengaja memakai owner lokal tetap karena hanya dipakai oleh server loopback
/// development; production authentication tetap berada di boundary server.
pub async fn execute_flow(
    base_url: &str,
    flow_id: &str,
    document: &Value,
) -> Result<Value, FetchError> {
    let run_id = format!("web-{flow_id}-{}", js_sys::Date::now() as u64);
    let root = base_url.trim_end_matches('/');
    let submit = json!({
        "project_id": "local",
        "task_id": flow_id,
        "run_id": run_id,
        "session_id": "web",
        "idempotency_key": format!("web:{flow_id}:{}", js_sys::Date::now() as u64),
        "owner": "local-web",
        "max_attempts": 3,
        "payload": document,
    });
    post_json(&format!("{root}/v1/runs"), &submit).await?;
    let response = FetchRequest::post(&format!("{root}/v1/runs/{flow_id}/{run_id}/execute"))
        .header("x-plaesy-owner", "local-web")
        .send()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    let status = response.status();
    let text = response
        .text()
        .await
        .map_err(|error| FetchError::Network(error.to_string()))?;
    ensure_success_status(status, &text)?;
    serde_json::from_str(&text).map_err(|error| FetchError::InvalidJson(error.to_string()))
}
