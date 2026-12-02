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

use plaesy_adapter_sqlite::SqliteStore;
use plaesy_adapter_tenancy_postgres::TenancyStore;
use plaesy_domain_identity::tenancy::Tenancy;
use plaesy_interface_http::auth::{KeySource, Verifier};
use plaesy_interface_http::bff::{
    authorization_code_form, basic_auth_value, load_settings, parse_discovery,
    parse_token_response, BffConfig, BffSetup, BffState, SignInSettings, TokenEndpoint, TokenSet,
};
use plaesy_interface_http::tasks::tasks_router;
use plaesy_interface_http::tenancy::{tenancy_router, SharedTenancy, TenancyApp, TenancyStorage};
use plaesy_interface_http::ws::{ws_router, WsApp};
use tower_http::services::ServeDir;
use plaesy_interface_http::{router_with_cors, SharedStore};
use serde::Deserialize;
use thiserror::Error;
use tokio::net::TcpListener;

use super::CliResult;

/// Default listen address (decisions.md, backend server). Port 8787 is used by another service.
pub const DEFAULT_BIND: &str = "127.0.0.1:8790";
/// Default document database, relative to the working directory.
pub const DEFAULT_DB: &str = ".plaesy/server.sqlite";
/// Default task folder for `GET /v1/tasks`, relative to the working directory.
pub const DEFAULT_TASKS_DIR: &str = ".plaesy/tasks";
/// Prefix for environment overrides, for example `PLAESY_SERVER_BIND`.
const ENV_PREFIX: &str = "PLAESY_SERVER_";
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
    /// Task folder that `GET /v1/tasks` lists (default `.plaesy/tasks`)
    #[arg(long)]
    pub tasks_dir: Option<PathBuf>,
    /// Folder with the built web app, served at `/` (for example the output of `dx build`)
    #[arg(long)]
    pub web_dir: Option<PathBuf>,
}

impl Args {
    fn layer(&self) -> Layer {
        Layer {
            bind: self.bind.clone(),
            db: self.db.clone(),
            tasks_dir: self.tasks_dir.clone(),
            web_dir: self.web_dir.clone(),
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
    pub tasks_dir: Option<PathBuf>,
    pub web_dir: Option<PathBuf>,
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
            tasks_dir: higher.tasks_dir.or(self.tasks_dir),
            web_dir: higher.web_dir.or(self.web_dir),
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
}

/// Configuration after all layers are merged and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerConfig {
    pub bind: SocketAddr,
    pub db: PathBuf,
    pub tasks_dir: PathBuf,
    pub web_dir: Option<PathBuf>,
    pub allow_non_loopback: bool,
    pub tls_terminated_upstream: bool,
    pub cors_origins: Vec<String>,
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
        tasks_dir: read("TASKS_DIR").map(|(_, value)| PathBuf::from(value)),
        web_dir: read("WEB_DIR").map(|(_, value)| PathBuf::from(value)),
        allow_non_loopback: flag(read("ALLOW_NON_LOOPBACK"))?,
        tls_terminated_upstream: flag(read("TLS_TERMINATED_UPSTREAM"))?,
        cors_origins: read("CORS_ORIGINS").map(|(_, value)| {
            value
                .split(',')
                .map(|origin| origin.trim().to_owned())
                .filter(|origin| !origin.is_empty())
                .collect()
        }),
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
    Ok(ServerConfig {
        bind,
        db: merged.db.unwrap_or_else(|| PathBuf::from(DEFAULT_DB)),
        tasks_dir: merged
            .tasks_dir
            .unwrap_or_else(|| PathBuf::from(DEFAULT_TASKS_DIR)),
        web_dir: merged.web_dir,
        allow_non_loopback: merged.allow_non_loopback.unwrap_or(false),
        tls_terminated_upstream: merged.tls_terminated_upstream.unwrap_or(false),
        cors_origins,
    })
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
    // The synchronous PostgreSQL client starts its own runtime, so it must connect before the
    // async runtime is entered.
    let tenancy = open_tenancy()?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(run_until_shutdown(config, tenancy))
}

async fn run_until_shutdown(config: ServerConfig, tenancy: Option<TenancyApp>) -> CliResult {
    let store = open_store(&config.db)?;
    let ws_verifier = tenancy.as_ref().map(|state| state.verifier.clone());
    let app = build_app(store, tenancy, &config.cors_origins);
    let app = with_local_routes(app, &config, ws_verifier);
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

/// Menggabungkan router dokumen dengan router tenancy bila ada.
fn build_app(
    store: SharedStore,
    tenancy: Option<TenancyApp>,
    cors_origins: &[String],
) -> axum::Router {
    match tenancy {
        Some(state) => router_with_cors(store, cors_origins).merge(tenancy_router(state)),
        None => router_with_cors(store, cors_origins),
    }
}

/// Menambahkan rute lokal: WebSocket realtime, daftar task, dan halaman web (bila `web_dir` diisi).
/// WebSocket hanya dipasang di loopback. Tanpa tenancy ia berjalan tanpa token dan hanya memeriksa
/// origin; origin yang diizinkan adalah alamat bind server dan `cors_origins`.
fn with_local_routes(
    app: axum::Router,
    config: &ServerConfig,
    ws_verifier: Option<Arc<plaesy_interface_http::auth::Verifier>>,
) -> axum::Router {
    let port = config.bind.port();
    let mut origins = vec![
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    ];
    origins.extend(config.cors_origins.iter().cloned());
    let mut app = app.merge(tasks_router(config.tasks_dir.clone()));
    if config.bind.ip().is_loopback() {
        let ws = match ws_verifier {
            Some(verifier) => WsApp::new(verifier, origins),
            None => WsApp::local(origins),
        };
        app = app.merge(ws_router(ws));
    }
    match &config.web_dir {
        Some(dir) => app.fallback_service(ServeDir::new(dir)),
        None => app,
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
    let app = build_app(store, tenancy, cors_origins);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown)
        .await
}

/// Opens the PostgreSQL tenancy store when `PLAESY_TENANCY_DB` is set. Without it, the tenancy
/// routes are not mounted. The URL is never printed.
///
/// # Errors
///
/// Connection or migration errors from PostgreSQL.
pub fn open_tenancy() -> Result<Option<TenancyApp>, Box<dyn std::error::Error>> {
    let Ok(url) = std::env::var("PLAESY_TENANCY_DB") else {
        return Ok(None);
    };
    let issuer = std::env::var("PLAESY_OIDC_ISSUER")
        .map_err(|_| "PLAESY_OIDC_ISSUER wajib diisi bila PLAESY_TENANCY_DB dipakai")?;
    let audience = std::env::var("PLAESY_OIDC_AUDIENCE")
        .map_err(|_| "PLAESY_OIDC_AUDIENCE wajib diisi bila PLAESY_TENANCY_DB dipakai")?;
    let source_issuer = issuer.clone();
    let source: KeySource = Arc::new(move || fetch_jwks(&source_issuer).map_err(|e| e.to_string()));
    let verifier = Verifier::with_source(issuer, audience, source)?;
    let mut store = TenancyStore::connect(&url)?;
    store.migrate()?;
    let shared: SharedTenancy = Arc::new(Mutex::new(PgTenancy { store }));
    Ok(Some(TenancyApp {
        store: shared,
        verifier: Arc::new(verifier),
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
