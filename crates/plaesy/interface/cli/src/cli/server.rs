//! `plaesy server`: the document API over HTTP, assembled here (ADR 0003: `cli` is the only adapter assembler).
//!
//! Config layers, lowest to highest: built-in defaults, the `--config` TOML file, `PLAESY_SERVER_*`
//! environment variables, then command-line flags. The bind address is loopback by default. A
//! non-loopback bind is refused until authentication exists (backend plan, slice 4).

use std::future::Future;
use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use std::sync::Mutex;

use axum::http::{header, HeaderValue, Method};
use plaesy_adapter_sqlite::SqliteStore;
use plaesy_adapter_tenancy_postgres::TenancyStore;
use plaesy_domain_identity::tenancy::Tenancy;
use plaesy_interface_http::api::{api_router, ApiState, TaskSource, TaskSummary};
use plaesy_interface_http::auth::{KeySource, Verifier};
use plaesy_interface_http::bff::{
    authorization_code_form, basic_auth_value, load_settings, parse_discovery,
    parse_token_response, ws_proxy_routes, BffConfig, BffSetup, BffState, SignInSettings,
    TokenEndpoint, TokenSet,
};
use plaesy_interface_http::tenancy::{
    tenancy_router_with, SharedTenancy, TenancyApp, TenancyStorage,
};
use plaesy_interface_http::ws::{ws_router, WsApp};
use plaesy_interface_http::{router_with_cors, SharedStore};
use rusqlite::OptionalExtension;
use serde::Deserialize;
use thiserror::Error;
use tokio::net::TcpListener;
use tower_http::cors::CorsLayer;
use url::Url;

use super::CliResult;

/// Default listen address (decisions.md, backend server). Port 8787 is used by another service.
pub const DEFAULT_BIND: &str = "127.0.0.1:8790";
/// Default document database, relative to the working directory.
pub const DEFAULT_DB: &str = ".plaesy/server.sqlite";
/// Prefix for environment overrides, for example `PLAESY_SERVER_BIND`.
const ENV_PREFIX: &str = "PLAESY_SERVER_";
/// Explicit opt-in for the PostgreSQL tenancy adapter.
const TENANCY_DB_ENV: &str = "PLAESY_TENANCY_DB";
/// Authentication is not implemented yet (slice 3 and 4). Until it is, non-loopback binds stay refused.
const AUTH_ENABLED: bool = false;

/// Command-line arguments. Security-sensitive switches are file or environment only, on purpose.
#[derive(Debug, clap::Args)]
pub struct Args {
    /// TOML config file, applied below environment variables and flags
    #[arg(long)]
    pub config: Option<PathBuf>,
    /// Address to listen on, for example 127.0.0.1:8790
    #[arg(long)]
    pub bind: Option<String>,
    /// SQLite database file that holds the documents
    #[arg(long)]
    pub db: Option<PathBuf>,
}

impl Args {
    fn layer(&self) -> Layer {
        Layer {
            bind: self.bind.clone(),
            db: self.db.clone(),
            ..Layer::default()
        }
    }
}

/// One configuration layer. `None` means this layer does not set the key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub bind: Option<String>,
    pub db: Option<PathBuf>,
    pub tenancy_db: Option<String>,
    pub allow_non_loopback: Option<bool>,
    pub tls_terminated_upstream: Option<bool>,
    pub cors_origins: Option<Vec<String>>,
}

impl Layer {
    /// Keeps the keys of `self` and replaces each one that `higher` sets.
    #[must_use]
    pub fn overlay(self, higher: Layer) -> Layer {
        Layer {
            bind: higher.bind.or(self.bind),
            db: higher.db.or(self.db),
            tenancy_db: higher.tenancy_db.or(self.tenancy_db),
            allow_non_loopback: higher.allow_non_loopback.or(self.allow_non_loopback),
            tls_terminated_upstream: higher
                .tls_terminated_upstream
                .or(self.tls_terminated_upstream),
            cors_origins: higher.cors_origins.or(self.cors_origins),
        }
    }
}

/// Galat konfigurasi yang bisa langsung ditampilkan ke operator.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ConfigError {
    #[error("alamat bind tidak valid: {0}")]
    BadBind(String),
    #[error("nilai {name} tidak valid: {value} (pakai true atau false)")]
    BadFlag { name: String, value: String },
    #[error("origin CORS tidak valid: {0} (pakai http:// atau https:// tanpa path dan tanpa *)")]
    BadOrigin(String),
    #[error("bind non-loopback ditolak: butuh allow_non_loopback dan tls_terminated_upstream")]
    NonLoopbackRefused,
    #[error("bind non-loopback belum diizinkan: autentikasi perangkat belum aktif")]
    AuthRequired,
    #[error("konfigurasi database tenancy tidak valid")]
    BadTenancyDatabase,
}

/// Persistence adapter selected for tenancy at server startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TenancyBackend {
    /// SQLite is the local/default development tenancy backend.
    Sqlite { path: PathBuf },
    /// PostgreSQL is selected only when explicitly configured.
    Postgres { url: String },
}

/// Configuration after all layers are merged and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub bind: SocketAddr,
    pub db: PathBuf,
    pub allow_non_loopback: bool,
    pub tls_terminated_upstream: bool,
    pub cors_origins: Vec<String>,
    pub tenancy: Option<TenancyBackend>,
}

/// Builds the `Layer` for `PLAESY_SERVER_*` variables. `get` returns the raw value of a variable.
/// Empty values count as unset.
///
/// # Errors
///
/// [`ConfigError::BadFlag`] when a boolean variable is not `true`, `false`, `1`, or `0`.
pub fn layer_from_env(get: impl Fn(&str) -> Option<String>) -> Result<Layer, ConfigError> {
    let read = |suffix: &str| {
        let name = format!("{ENV_PREFIX}{suffix}");
        get(&name)
            .filter(|value| !value.is_empty())
            .map(|value| (name, value))
    };
    Ok(Layer {
        bind: read("BIND").map(|(_, value)| value),
        db: read("DB").map(|(_, value)| PathBuf::from(value)),
        allow_non_loopback: flag(read("ALLOW_NON_LOOPBACK"))?,
        tls_terminated_upstream: flag(read("TLS_TERMINATED_UPSTREAM"))?,
        cors_origins: read("CORS_ORIGINS").map(|(_, value)| {
            value
                .split(',')
                .map(|origin| origin.trim().to_owned())
                .filter(|origin| !origin.is_empty())
                .collect()
        }),
        tenancy_db: get(TENANCY_DB_ENV)
            .filter(|value| !value.is_empty())
            .or_else(|| read("TENANCY_DB").map(|(_, value)| value)),
    })
}

fn flag(entry: Option<(String, String)>) -> Result<Option<bool>, ConfigError> {
    match entry {
        None => Ok(None),
        Some((_, value)) if value == "true" || value == "1" => Ok(Some(true)),
        Some((_, value)) if value == "false" || value == "0" => Ok(Some(false)),
        Some((name, value)) => Err(ConfigError::BadFlag { name, value }),
    }
}

/// Merges the three layers (file, environment, flags) over the defaults and checks them.
///
/// # Errors
///
/// Returns the first invalid value.
pub fn resolve(file: Layer, env: Layer, flags: Layer) -> Result<ServerConfig, ConfigError> {
    let merged = file.overlay(env).overlay(flags);
    let bind_text = merged.bind.unwrap_or_else(|| DEFAULT_BIND.to_owned());
    let bind = bind_text
        .parse::<SocketAddr>()
        .map_err(|_| ConfigError::BadBind(bind_text.clone()))?;
    let cors_origins = merged.cors_origins.unwrap_or_default();
    for origin in &cors_origins {
        validate_origin(origin)?;
    }
    let tenancy = parse_tenancy_backend(merged.tenancy_db)?;
    Ok(ServerConfig {
        bind,
        db: merged.db.unwrap_or_else(|| PathBuf::from(DEFAULT_DB)),
        allow_non_loopback: merged.allow_non_loopback.unwrap_or(false),
        tls_terminated_upstream: merged.tls_terminated_upstream.unwrap_or(false),
        cors_origins,
        tenancy,
    })
}

fn parse_tenancy_backend(value: Option<String>) -> Result<Option<TenancyBackend>, ConfigError> {
    let Some(url) = value.filter(|value| !value.trim().is_empty()) else {
        return Ok(None);
    };
    if let Some(path) = url.strip_prefix("sqlite:") {
        let path = path.strip_prefix("//").unwrap_or(path);
        if path.trim().is_empty() {
            return Err(ConfigError::BadTenancyDatabase);
        }
        return Ok(Some(TenancyBackend::Sqlite {
            path: PathBuf::from(path),
        }));
    }
    let parsed = Url::parse(&url).map_err(|_| ConfigError::BadTenancyDatabase)?;
    if !matches!(parsed.scheme(), "postgres" | "postgresql")
        || parsed.host_str().is_none()
        || parsed.path().trim_matches('/').is_empty()
    {
        return Err(ConfigError::BadTenancyDatabase);
    }
    Ok(Some(TenancyBackend::Postgres { url }))
}

fn select_tenancy_backend(config: &ServerConfig) -> Option<TenancyBackend> {
    config.tenancy.clone()
}

fn validate_origin(origin: &str) -> Result<(), ConfigError> {
    let host = origin
        .strip_prefix("https://")
        .or_else(|| origin.strip_prefix("http://"));
    match host {
        Some(host) if !host.is_empty() && !host.contains(['/', '*', ' ']) => Ok(()),
        _ => Err(ConfigError::BadOrigin(origin.to_owned())),
    }
}

/// Gerbang bind. Loopback always passes. A non-loopback bind needs both opt-ins and authentication.
///
/// # Errors
///
/// [`ConfigError::NonLoopbackRefused`] or [`ConfigError::AuthRequired`].
pub fn check_bind(config: &ServerConfig, auth_enabled: bool) -> Result<(), ConfigError> {
    if config.bind.ip().is_loopback() {
        return Ok(());
    }
    if !(config.allow_non_loopback && config.tls_terminated_upstream) {
        return Err(ConfigError::NonLoopbackRefused);
    }
    if !auth_enabled {
        return Err(ConfigError::AuthRequired);
    }
    Ok(())
}

/// Entry point for `plaesy server`. Diagnostics go to stderr; stdout stays empty.
pub fn run(args: &Args) -> CliResult {
    let file = match &args.config {
        Some(path) => toml::from_str::<Layer>(&std::fs::read_to_string(path)?)?,
        None => Layer::default(),
    };
    let env = layer_from_env(|name| std::env::var(name).ok())?;
    let config = resolve(file, env, args.layer())?;
    check_bind(&config, AUTH_ENABLED)?;
    if !config.bind.ip().is_loopback() && tls_paths().is_none() {
        return Err("bind non-loopback butuh TLS: set PLAESY_TLS_CERT dan PLAESY_TLS_KEY".into());
    }
    // The JWKS fetch and the synchronous PostgreSQL client start their own runtime, so they must
    // run before the async runtime is entered.
    let verifier = open_verifier()?;
    let tenancy = open_tenancy(select_tenancy_backend(&config).as_ref(), verifier.clone())?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(run_until_shutdown(config, tenancy, verifier))
}

async fn run_until_shutdown(
    config: ServerConfig,
    tenancy: Option<TenancyApp>,
    verifier: Option<Arc<Verifier>>,
) -> CliResult {
    let store = open_store(&config.db)?;
    let app = build_app(store, tenancy, &config.cors_origins, verifier);
    match tls_paths() {
        Some((cert, key)) => {
            let tls = axum_server::tls_rustls::RustlsConfig::from_pem_file(&cert, &key).await?;
            let handle = axum_server::Handle::new();
            let shutdown = handle.clone();
            tokio::spawn(async move {
                shutdown_signal().await;
                shutdown.graceful_shutdown(Some(std::time::Duration::from_secs(10)));
            });
            log_event("info", "listening (tls)", Some(config.bind));
            axum_server::bind_rustls(config.bind, tls)
                .handle(handle)
                .serve(app.into_make_service())
                .await?;
        }
        None => {
            let listener = TcpListener::bind(config.bind).await?;
            log_event("info", "listening", Some(listener.local_addr()?));
            axum::serve(listener, app)
                .with_graceful_shutdown(shutdown_signal())
                .await?;
        }
    }
    log_event("info", "stopped", None);
    Ok(())
}

/// Path sertifikat dan kunci TLS dari `PLAESY_TLS_CERT` dan `PLAESY_TLS_KEY`. Keduanya harus
/// diisi bersama; bila hanya satu, dianggap tidak ada agar tidak diam-diam jatuh ke HTTP.
fn tls_paths() -> Option<(PathBuf, PathBuf)> {
    let cert = std::env::var_os("PLAESY_TLS_CERT")?;
    let key = std::env::var_os("PLAESY_TLS_KEY")?;
    Some((PathBuf::from(cert), PathBuf::from(key)))
}

/// Menggabungkan router dokumen dengan router tenancy bila ada, lalu router realtime (WebSocket dan
/// REST `/v1`) bila verifier token tersedia. Router realtime ditambahkan setelah layer dokumen, sehingga
/// timeout dan batas body HTTP tidak berlaku untuk koneksi WebSocket.
///
/// Bila tenancy dan verifier keduanya ada, proxy `/bff/api/*` juga meneruskan ke REST `/v1` (chat dan
/// task), dan `/bff/ws` meneruskan handshake WebSocket dengan bearer dari sesi.
fn build_app(
    store: SharedStore,
    tenancy: Option<TenancyApp>,
    cors_origins: &[String],
    verifier: Option<Arc<Verifier>>,
) -> axum::Router {
    let realtime = verifier.map(|verifier| {
        let ws = WsApp::new(verifier, cors_origins.to_vec());
        let api = ApiState::new(ws.clone(), Arc::new(VaultTasks), env!("CARGO_PKG_VERSION"));
        (ws, api_router(api, cors_origins))
    });
    let app = match tenancy.clone() {
        Some(state) => {
            let extra = realtime
                .as_ref()
                .map_or_else(axum::Router::new, |(_, api)| api.clone());
            router_with_cors(store, cors_origins).merge(tenancy_router_with(state, extra))
        }
        None => router_with_cors(store, cors_origins),
    };
    let app = match realtime {
        Some((ws, api)) => {
            let ws_cors = cors_layer(cors_origins);
            let mut app = app
                .merge(ws_router(ws.clone()).layer(ws_cors.clone()))
                .merge(api);
            if let Some(state) = tenancy {
                app = app.merge(ws_proxy_routes(state, ws_router(ws)).layer(ws_cors));
            }
            app
        }
        None => {
            log_event(
                "warn",
                "realtime dan API /v1 dinonaktifkan: atur PLAESY_OIDC_ISSUER dan PLAESY_OIDC_AUDIENCE",
                None,
            );
            app
        }
    };
    app
}

fn cors_layer(cors_origins: &[String]) -> CorsLayer {
    CorsLayer::new()
        .allow_origin(
            cors_origins
                .iter()
                .filter_map(|origin| HeaderValue::from_str(origin).ok())
                .collect::<Vec<_>>(),
        )
        .allow_methods([Method::GET])
        .allow_headers([header::AUTHORIZATION, header::CONTENT_TYPE])
}

/// Daftar task dari vault yang ditemukan dari folder kerja server, lewat `plaesy-tasks`.
struct VaultTasks;

impl TaskSource for VaultTasks {
    fn list(&self) -> Result<Vec<TaskSummary>, String> {
        let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
        let location =
            plaesy_tasks::tasks::location::locate(&cwd).map_err(|error| error.to_string())?;
        let tasks = plaesy_tasks::tasks::list_all_tasks(&location.tasks_dir)
            .map_err(|error| error.to_string())?;
        Ok(tasks
            .into_iter()
            .map(|task| TaskSummary {
                spec: task.spec,
                status: task.status.as_str().to_owned(),
                name: task.name,
                title: task.title,
                phase: task.phase,
            })
            .collect())
    }
}

/// Opens the SQLite document store and migrates it on open.
///
/// # Errors
///
/// Storage errors, or a schema newer than this build supports.
pub fn open_store(db: &Path) -> Result<SharedStore, Box<dyn std::error::Error>> {
    let store = SqliteStore::open(db)?;
    let shared: SharedStore = Arc::new(store);
    Ok(shared)
}

/// Serves the document router on `listener` until `shutdown` completes, then drains connections.
///
/// # Errors
///
/// Accept or serve errors from the listener.
pub async fn serve_on(
    listener: TcpListener,
    store: SharedStore,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    serve_on_with_cors(listener, store, &[], shutdown).await
}

/// Serves the document router with an explicit exact-origin CORS allowlist.
pub async fn serve_on_with_cors(
    listener: TcpListener,
    store: SharedStore,
    cors_origins: &[String],
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    serve_with_tenancy_and_cors(listener, store, None, cors_origins, shutdown).await
}

/// Like [`serve_on`], and also mounts the tenancy routes when `tenancy` is set.
///
/// # Errors
///
/// Accept or serve errors from the listener.
pub async fn serve_with_tenancy(
    listener: TcpListener,
    store: SharedStore,
    tenancy: Option<TenancyApp>,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    serve_with_tenancy_and_cors(listener, store, tenancy, &[], shutdown).await
}

/// Like [`serve_with_tenancy`], with an explicit exact-origin CORS allowlist.
pub async fn serve_with_tenancy_and_cors(
    listener: TcpListener,
    store: SharedStore,
    tenancy: Option<TenancyApp>,
    cors_origins: &[String],
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> io::Result<()> {
    let verifier = tenancy.as_ref().map(|state| Arc::clone(&state.verifier));
    let app = build_app(store, tenancy, cors_origins, verifier);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
}

/// Opens the token verifier when `PLAESY_OIDC_ISSUER` and `PLAESY_OIDC_AUDIENCE` are both set. It
/// is shared by the tenancy routes, the WebSocket endpoint, and the REST `/v1` routes. Without them,
/// those routes are not mounted (fail closed). The keys are fetched once here, before the runtime.
///
/// # Errors
///
/// Discovery or JWKS errors, or a JWKS document that cannot be read.
pub fn open_verifier() -> Result<Option<Arc<Verifier>>, Box<dyn std::error::Error>> {
    let (Ok(issuer), Ok(audience)) = (
        std::env::var("PLAESY_OIDC_ISSUER"),
        std::env::var("PLAESY_OIDC_AUDIENCE"),
    ) else {
        return Ok(None);
    };
    let source_issuer = issuer.clone();
    let source: KeySource = Arc::new(move || fetch_jwks(&source_issuer).map_err(|e| e.to_string()));
    Ok(Some(Arc::new(Verifier::with_source(
        issuer, audience, source,
    )?)))
}

/// Opens the selected PostgreSQL tenancy store. Without explicit tenancy configuration, the
/// tenancy routes are not mounted. The URL is never printed. The tenancy routes use `verifier`,
/// which comes from [`open_verifier`].
///
/// # Errors
///
/// Missing OIDC settings, or connection or migration errors from PostgreSQL.
pub fn open_tenancy(
    backend: Option<&TenancyBackend>,
    verifier: Option<Arc<Verifier>>,
) -> Result<Option<TenancyApp>, Box<dyn std::error::Error>> {
    let Some(backend) = backend else {
        return Ok(None);
    };
    let verifier = verifier.ok_or(
        "PLAESY_OIDC_ISSUER dan PLAESY_OIDC_AUDIENCE wajib diisi bila PLAESY_TENANCY_DB dipakai",
    )?;
    let shared: SharedTenancy = match backend {
        TenancyBackend::Sqlite { path } => Arc::new(Mutex::new(SqliteTenancy::open(path)?)),
        TenancyBackend::Postgres { url } => {
            let mut store = TenancyStore::connect(url)?;
            store.migrate()?;
            Arc::new(Mutex::new(PgTenancy { store }))
        }
    };
    Ok(Some(TenancyApp {
        store: shared,
        verifier,
        bff: build_bff_setup(),
    }))
}

/// Membangun keadaan sign-in saat startup. Gagal tertutup: pengaturan yang kurang atau tidak valid
/// menghasilkan [`BffSetup::Disabled`], dan discovery atau JWKS yang gagal menghasilkan
/// [`BffSetup::Unavailable`]. Keduanya menjawab `503` di rute `/auth/*`. Nama pengaturan dicatat ke
/// stderr; nilai rahasia tidak pernah dicatat.
fn build_bff_setup() -> BffSetup {
    let settings = match load_settings(
        |name| std::env::var(name).ok(),
        |path| std::fs::read_to_string(path).map_err(|e| e.to_string()),
    ) {
        Ok(settings) => settings,
        Err(problems) => {
            let names: Vec<&str> = problems.iter().map(|p| p.name).collect();
            eprintln!(
                "sign-in dinonaktifkan: pengaturan kurang atau tidak valid: {}",
                names.join(", ")
            );
            return BffSetup::Disabled(problems);
        }
    };
    match start_bff(&settings) {
        Ok(state) => BffSetup::Enabled(Arc::new(state)),
        Err(reason) => {
            eprintln!("sign-in tidak tersedia: {reason}");
            BffSetup::Unavailable
        }
    }
}

/// Mengambil discovery (dari `PLAESY_OIDC_DISCOVERY_URL` bila diisi), memeriksa issuer-nya, lalu
/// menyiapkan verifier ID token berbasis JWKS dan klien token endpoint.
fn start_bff(settings: &SignInSettings) -> Result<BffState, String> {
    let discovery_url = settings.discovery_url.clone().unwrap_or_else(|| {
        format!(
            "{}/.well-known/openid-configuration",
            settings.issuer.trim_end_matches('/')
        )
    });
    let discovery = parse_discovery(&http_get(&discovery_url)?, &settings.issuer)?;
    let config = BffConfig::new(
        settings.issuer.clone(),
        settings.client_id.clone(),
        settings.client_secret().to_owned(),
        settings.redirect_uri.clone(),
        discovery.authorization_endpoint.clone(),
        settings.session_ttl,
    )?;
    // ID token: issuer publik, dan audience berupa client ID sesuai OIDC.
    let jwks_uri = discovery.jwks_uri.clone();
    let source: KeySource = Arc::new(move || http_get(&jwks_uri));
    let id_verifier =
        Verifier::with_source(settings.issuer.clone(), settings.client_id.clone(), source)?;
    let tokens = Arc::new(HttpTokenEndpoint {
        token_endpoint: discovery.token_endpoint,
        client_id: settings.client_id.clone(),
        client_secret: settings.client_secret().to_owned(),
    });
    Ok(BffState::new(config, tokens, id_verifier))
}

/// Mengambil dokumen HTTP sebagai teks. Galat hanya menyebut URL, tidak menyebut isi respons.
fn http_get(url: &str) -> Result<String, String> {
    ureq::get(url)
        .call()
        .and_then(|mut response| response.body_mut().read_to_string())
        .map_err(|_| format!("gagal mengambil {url}"))
}

/// Klien token endpoint nyata: POST form dengan `client_secret_basic` dan `code_verifier` PKCE.
struct HttpTokenEndpoint {
    token_endpoint: String,
    client_id: String,
    client_secret: String,
}

impl TokenEndpoint for HttpTokenEndpoint {
    fn exchange_code(
        &self,
        code: &str,
        code_verifier: &str,
        redirect_uri: &str,
    ) -> Result<TokenSet, String> {
        let form = authorization_code_form(code, code_verifier, redirect_uri);
        let text = ureq::post(&self.token_endpoint)
            .header(
                "Authorization",
                basic_auth_value(&self.client_id, &self.client_secret),
            )
            .send_form(form)
            .and_then(|mut response| response.body_mut().read_to_string())
            .map_err(|_| "permintaan ke token endpoint gagal".to_owned())?;
        parse_token_response(&text)
    }
}

/// Mengambil JWKS dari discovery issuer. Hanya HTTPS, kecuali loopback untuk pengembangan lokal.
fn fetch_jwks(issuer: &str) -> Result<String, Box<dyn std::error::Error>> {
    let issuer = issuer.trim_end_matches('/');
    let local = issuer.starts_with("https://localhost")
        || issuer.starts_with("http://localhost")
        || issuer.starts_with("http://127.0.0.1");
    if !issuer.starts_with("https://") && !local {
        return Err("issuer OIDC harus HTTPS".into());
    }
    let discovery = ureq::get(&format!("{issuer}/.well-known/openid-configuration"))
        .call()?
        .body_mut()
        .read_to_string()?;
    let jwks_uri = serde_json::from_str::<serde_json::Value>(&discovery)?
        .get("jwks_uri")
        .and_then(serde_json::Value::as_str)
        .ok_or("discovery tanpa jwks_uri")?
        .to_owned();
    Ok(ureq::get(&jwks_uri).call()?.body_mut().read_to_string()?)
}

/// Adapter from the HTTP port to the PostgreSQL store.
struct PgTenancy {
    store: TenancyStore,
}

/// Small local SQLite tenancy adapter. The domain snapshot remains the storage boundary so the
/// local backend and PostgreSQL backend exercise the same authorization rules.
struct SqliteTenancy {
    connection: rusqlite::Connection,
}

impl SqliteTenancy {
    fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(Box::new(error)))?;
        }
        let connection = rusqlite::Connection::open(path)?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS tenancy_state (id INTEGER PRIMARY KEY CHECK (id = 1), snapshot TEXT NOT NULL)",
        )?;
        Ok(Self { connection })
    }
}

impl TenancyStorage for SqliteTenancy {
    fn load(&mut self) -> Result<Tenancy, String> {
        let snapshot = self
            .connection
            .query_row(
                "SELECT snapshot FROM tenancy_state WHERE id = 1",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|error| error.to_string())?;
        snapshot
            .map(|value| serde_json::from_str(&value).map(Tenancy::from_snapshot))
            .transpose()
            .map_err(|error| error.to_string())
            .map(|value| value.unwrap_or_else(Tenancy::new))
    }

    fn save(&mut self, tenancy: &Tenancy) -> Result<(), String> {
        let snapshot =
            serde_json::to_string(&tenancy.snapshot()).map_err(|error| error.to_string())?;
        let transaction = self
            .connection
            .transaction()
            .map_err(|error| error.to_string())?;
        transaction
            .execute("DELETE FROM tenancy_state WHERE id = 1", [])
            .map_err(|error| error.to_string())?;
        transaction
            .execute(
                "INSERT INTO tenancy_state (id, snapshot) VALUES (1, ?1)",
                [&snapshot],
            )
            .map_err(|error| error.to_string())?;
        transaction.commit().map_err(|error| error.to_string())
    }
}

impl TenancyStorage for PgTenancy {
    fn load(&mut self) -> Result<Tenancy, String> {
        self.store.load().map_err(|e| e.to_string())
    }

    fn save(&mut self, tenancy: &Tenancy) -> Result<(), String> {
        self.store.save(tenancy).map_err(|e| e.to_string())
    }
}

/// Completes on Ctrl+C, or on SIGTERM where the platform has it.
async fn shutdown_signal() {
    let ctrl_c = async {
        // A failed handler leaves the server running; there is nothing better to do here.
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        } else {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {}
        () = terminate => {}
    }
}

fn log_event(level: &str, event: &str, bind: Option<SocketAddr>) {
    let line = serde_json::json!({
        "level": level,
        "event": event,
        "bind": bind.map(|address| address.to_string()),
    });
    eprintln!("{line}");
}

#[cfg(test)]
#[path = "server_test.rs"]
mod server_test;
