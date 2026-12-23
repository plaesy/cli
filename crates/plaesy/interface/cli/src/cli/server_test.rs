use super::*;
use std::net::Ipv4Addr;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn bind_layer(bind: &str) -> Layer {
    Layer {
        bind: Some(bind.to_owned()),
        ..Layer::default()
    }
}

fn opted_in(bind: &str) -> Layer {
    Layer {
        bind: Some(bind.to_owned()),
        allow_non_loopback: Some(true),
        tls_terminated_upstream: Some(true),
        ..Layer::default()
    }
}

#[test]
fn default_bind_is_loopback_8790() {
    let config = resolve(Layer::default(), Layer::default(), Layer::default()).expect("defaults");
    assert_eq!(config.bind, "127.0.0.1:8790".parse().expect("addr"));
    assert_eq!(config.db, default_db_path());
    assert!(
        config.db.ends_with("server.sqlite"),
        "{}",
        config.db.display()
    );
    assert!(config.tenancy.is_none());
    assert!(check_bind(&config, false).is_ok());
}

#[test]
fn missing_tenancy_configuration_keeps_local_runtime_unconfigured() {
    let config = resolve(Layer::default(), Layer::default(), Layer::default()).expect("defaults");
    assert_eq!(config.tenancy, None);
}

#[test]
fn malformed_tenancy_configuration_is_a_typed_startup_error() {
    let result = resolve(
        Layer::default(),
        Layer::default(),
        Layer {
            tenancy_db: Some("not-a-postgres-url".to_owned()),
            ..Layer::default()
        },
    );
    assert_eq!(result, Err(ConfigError::BadTenancyDatabase));
}

#[test]
fn valid_tenancy_configuration_selects_postgres_without_connecting_during_parse() {
    let config = resolve(
        Layer::default(),
        Layer::default(),
        Layer {
            tenancy_db: Some("postgresql://127.0.0.1/plaesy".to_owned()),
            ..Layer::default()
        },
    )
    .expect("postgres config");
    assert_eq!(
        config.tenancy,
        Some(TenancyBackend::Postgres {
            url: "postgresql://127.0.0.1/plaesy".to_owned()
        })
    );
}

#[test]
fn sqlite_tenancy_configuration_selects_a_local_persistent_backend() {
    let config = resolve(
        Layer::default(),
        Layer::default(),
        Layer {
            tenancy_db: Some("sqlite:.plaesy/tenancy.sqlite".to_owned()),
            ..Layer::default()
        },
    )
    .expect("sqlite config");
    assert_eq!(
        config.tenancy,
        Some(TenancyBackend::Sqlite {
            path: PathBuf::from(".plaesy/tenancy.sqlite")
        })
    );
}

#[test]
fn sqlite_tenancy_round_trips_the_domain_snapshot() {
    let directory = tempfile::tempdir().expect("tempdir");
    let path = directory.path().join("tenancy.sqlite");
    let mut store = SqliteTenancy::open(&path).expect("open sqlite tenancy");
    let mut tenancy = Tenancy::new();
    let user = plaesy_domain_identity::tenancy::UserId::new("root");
    tenancy.register_user(user.clone());
    tenancy.bootstrap_super_admin(&user).expect("bootstrap");
    store.save(&tenancy).expect("save");
    let loaded = store.load().expect("load");
    assert_eq!(loaded.snapshot(), tenancy.snapshot());
}

#[test]
fn configured_backend_is_consumed_by_runtime_selection() {
    let config = resolve(
        Layer::default(),
        Layer::default(),
        Layer {
            tenancy_db: Some("postgresql://127.0.0.1/plaesy".to_owned()),
            ..Layer::default()
        },
    )
    .expect("postgres config");
    assert_eq!(
        select_tenancy_backend(&config),
        Some(TenancyBackend::Postgres {
            url: "postgresql://127.0.0.1/plaesy".to_owned()
        })
    );
}

#[test]
fn flags_override_environment_which_overrides_file() {
    let file = bind_layer("127.0.0.1:9001");
    let env = bind_layer("127.0.0.1:9002");
    let flags = bind_layer("127.0.0.1:9003");
    let config = resolve(file.clone(), env.clone(), flags).expect("flags win");
    assert_eq!(config.bind.port(), 9003);
    let config = resolve(file, env, Layer::default()).expect("env wins over file");
    assert_eq!(config.bind.port(), 9002);
}

#[test]
fn file_keeps_keys_that_higher_layers_do_not_set() {
    let file = Layer {
        db: Some(PathBuf::from("from-file.sqlite")),
        ..Layer::default()
    };
    let config = resolve(file, bind_layer("127.0.0.1:9004"), Layer::default()).expect("merge");
    assert_eq!(config.db, PathBuf::from("from-file.sqlite"));
    assert_eq!(config.bind.port(), 9004);
}

#[test]
fn environment_reads_prefixed_keys_and_skips_empty_values() {
    let env = layer_from_env(|name| match name {
        "PLAESY_SERVER_BIND" => Some("127.0.0.1:9100".to_owned()),
        "PLAESY_SERVER_DB" => Some(String::new()),
        "PLAESY_SERVER_ALLOW_NON_LOOPBACK" => Some("true".to_owned()),
        "PLAESY_SERVER_TLS_TERMINATED_UPSTREAM" => Some("0".to_owned()),
        "PLAESY_SERVER_CORS_ORIGINS" => {
            Some("https://a.example, http://localhost:5173 ,".to_owned())
        }
        "PLAESY_TENANCY_DB" => Some("postgresql://127.0.0.1/plaesy".to_owned()),
        _ => None,
    })
    .expect("env");
    assert_eq!(env.bind.as_deref(), Some("127.0.0.1:9100"));
    assert_eq!(env.db, None);
    assert_eq!(env.allow_non_loopback, Some(true));
    assert_eq!(env.tls_terminated_upstream, Some(false));
    assert_eq!(
        env.cors_origins,
        Some(vec![
            "https://a.example".to_owned(),
            "http://localhost:5173".to_owned()
        ])
    );
    assert_eq!(
        env.tenancy_db.as_deref(),
        Some("postgresql://127.0.0.1/plaesy")
    );
}

#[test]
fn environment_rejects_a_non_boolean_switch() {
    let error = layer_from_env(|name| {
        (name == "PLAESY_SERVER_ALLOW_NON_LOOPBACK").then(|| "yes".to_owned())
    })
    .expect_err("yes is not a boolean");
    assert!(matches!(error, ConfigError::BadFlag { .. }));
}

#[test]
fn non_loopback_bind_is_refused_without_opt_in() {
    let config = resolve(
        Layer::default(),
        Layer::default(),
        bind_layer("0.0.0.0:8790"),
    )
    .expect("parses");
    assert_eq!(
        check_bind(&config, false),
        Err(ConfigError::NonLoopbackRefused)
    );
    assert_eq!(
        check_bind(&config, true),
        Err(ConfigError::NonLoopbackRefused)
    );
}

#[test]
fn non_loopback_bind_needs_authentication_even_with_both_opt_ins() {
    let config =
        resolve(Layer::default(), Layer::default(), opted_in("0.0.0.0:8790")).expect("parses");
    assert_eq!(check_bind(&config, false), Err(ConfigError::AuthRequired));
    assert!(check_bind(&config, true).is_ok());
}

#[test]
fn only_one_opt_in_is_not_enough() {
    let only_flag = Layer {
        allow_non_loopback: Some(true),
        ..bind_layer("0.0.0.0:8790")
    };
    let config = resolve(Layer::default(), Layer::default(), only_flag).expect("parses");
    assert_eq!(
        check_bind(&config, true),
        Err(ConfigError::NonLoopbackRefused)
    );
}

#[test]
fn cors_origins_must_be_exact_origins() {
    assert!(resolve(
        Layer::default(),
        Layer::default(),
        Layer {
            cors_origins: Some(vec!["https://app.example".to_owned()]),
            ..Layer::default()
        }
    )
    .is_ok());
    for bad in [
        "*",
        "https://app.example/x",
        "app.example",
        "https://*.example",
        "https://",
    ] {
        let result = resolve(
            Layer::default(),
            Layer::default(),
            Layer {
                cors_origins: Some(vec![bad.to_owned()]),
                ..Layer::default()
            },
        );
        assert!(
            matches!(result, Err(ConfigError::BadOrigin(_))),
            "{bad} must be refused"
        );
    }
}

#[test]
fn bad_bind_text_is_reported() {
    let result = resolve(Layer::default(), Layer::default(), bind_layer("localhost"));
    assert_eq!(result, Err(ConfigError::BadBind("localhost".to_owned())));
}

#[test]
fn unknown_file_keys_are_rejected() {
    let parsed = toml::from_str::<Layer>("bnd = \"127.0.0.1:1\"\n");
    assert!(parsed.is_err());
}

#[tokio::test]
async fn serve_answers_health_and_stops_on_shutdown() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&dir.path().join("docs.sqlite")).expect("store");
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(serve_on(listener, store, async {
        let _ = stopped.await;
    }));

    let mut stream = tokio::net::TcpStream::connect(address)
        .await
        .expect("connect");
    stream
        .write_all(b"GET /v1/health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .await
        .expect("write");
    let mut response = String::new();
    stream.read_to_string(&mut response).await.expect("read");
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("\"ok\":true"), "{response}");

    stop.send(()).expect("shutdown signal");
    server.await.expect("join").expect("serve returns cleanly");
}

#[tokio::test]
async fn gap_bug_http_002() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&dir.path().join("docs.sqlite")).expect("store");
    let source: KeySource = Arc::new(|| Ok(r#"{"keys":[]}"#.to_owned()));
    let verifier = Arc::new(
        Verifier::with_source(
            "https://auth.example.test/realms/plaesy",
            "plaesy-api",
            source,
        )
        .expect("verifier"),
    );
    let origins = vec!["https://ui.example.test".to_owned()];
    let response = raw_request(
        build_app(store, None, &origins, Some(verifier), None),
        "OPTIONS /v1/ws HTTP/1.1\r\nHost: localhost\r\nOrigin: https://ui.example.test\r\nAccess-Control-Request-Method: GET\r\nAccess-Control-Request-Headers: authorization\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(
        response
            .to_ascii_lowercase()
            .contains("access-control-allow-origin: https://ui.example.test"),
        "{response}"
    );

    let store = open_store(&dir.path().join("docs.sqlite")).expect("store");
    let source: KeySource = Arc::new(|| Ok(r#"{"keys":[]}"#.to_owned()));
    let verifier = Arc::new(
        Verifier::with_source(
            "https://auth.example.test/realms/plaesy",
            "plaesy-api",
            source,
        )
        .expect("verifier"),
    );
    let response = raw_request(
        build_app(store, None, &origins, Some(verifier), None),
        "OPTIONS /v1/documents/flows/test HTTP/1.1\r\nHost: localhost\r\nOrigin: https://ui.example.test\r\nAccess-Control-Request-Method: PUT\r\nAccess-Control-Request-Headers: authorization\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(
        !response
            .to_ascii_lowercase()
            .contains("access-control-allow-methods: put"),
        "{response}"
    );
}

/// Mengirim satu permintaan mentah ke `app` dan mengembalikan baris status serta header-nya.
async fn raw_request(app: axum::Router, request: &str) -> String {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind");
    let address = listener.local_addr().expect("address");
    let server = tokio::spawn(async move { axum::serve(listener, app).await });
    let mut stream = tokio::net::TcpStream::connect(address)
        .await
        .expect("connect");
    stream.write_all(request.as_bytes()).await.expect("write");
    // Server boleh membiarkan koneksi terbuka (keep-alive) setelah 401, jadi jangan menunggu EOF:
    // baca sampai respons lengkap, EOF, atau jeda 5 detik.
    let mut buffer = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        let read =
            tokio::time::timeout(std::time::Duration::from_secs(5), stream.read(&mut chunk)).await;
        match read {
            Ok(Ok(0)) | Ok(Err(_)) | Err(_) => break,
            Ok(Ok(n)) => buffer.extend_from_slice(&chunk[..n]),
        }
        if response_complete(&buffer) {
            break;
        }
    }
    server.abort();
    String::from_utf8_lossy(&buffer).into_owned()
}

/// `true` ketika header sudah lengkap dan, bila ada `Content-Length`, badan sudah sepanjang itu.
fn response_complete(buffer: &[u8]) -> bool {
    let Some(end) = buffer.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let head = String::from_utf8_lossy(&buffer[..end]).to_ascii_lowercase();
    let length = head
        .lines()
        .find_map(|line| line.strip_prefix("content-length:"))
        .and_then(|value| value.trim().parse::<usize>().ok());
    match length {
        Some(length) => buffer.len() >= end + 4 + length,
        None => true,
    }
}

#[tokio::test]
async fn realtime_routes_are_not_mounted_without_oidc_settings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&dir.path().join("docs.sqlite")).expect("store");
    let app = build_app(store, None, &[], None, None);
    let response = raw_request(
        app,
        "GET /v1/tasks HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 404"), "{response}");
}

#[tokio::test]
async fn realtime_handshake_and_rest_reject_requests_without_token() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&dir.path().join("docs.sqlite")).expect("store");
    // Verifier tanpa kunci: token apa pun ditolak, jadi uji ini hanya membuktikan penolakan tanpa token.
    let source: KeySource = Arc::new(|| Ok(r#"{"keys":[]}"#.to_owned()));
    let verifier = Arc::new(
        Verifier::with_source(
            "https://auth.example.test/realms/plaesy",
            "plaesy-api",
            source,
        )
        .expect("verifier"),
    );
    let handshake = "GET /v1/ws HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nOrigin: https://app.example.test\r\n\r\n";
    let response = raw_request(
        build_app(store.clone(), None, &[], Some(verifier.clone()), None),
        handshake,
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 401"), "{response}");
    assert!(
        response
            .to_ascii_lowercase()
            .contains("www-authenticate: bearer"),
        "{response}"
    );

    let rest = "GET /v1/tasks HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
    let response = raw_request(build_app(store, None, &[], Some(verifier), None), rest).await;
    assert!(response.starts_with("HTTP/1.1 401"), "{response}");
}

#[tokio::test]
async fn sqlite_backend_mounts_the_authenticated_tenancy_http_flow() {
    let directory = tempfile::tempdir().expect("tempdir");
    let backend = TenancyBackend::Sqlite {
        path: directory.path().join("tenancy.sqlite"),
    };
    let source: KeySource = Arc::new(|| Ok(r#"{"keys":[]}"#.to_owned()));
    let verifier = Arc::new(
        Verifier::with_source(
            "https://auth.example.test/realms/plaesy",
            "plaesy-api",
            source,
        )
        .expect("verifier"),
    );
    let tenancy = open_tenancy(Some(&backend), Some(verifier.clone()))
        .expect("open sqlite tenancy")
        .expect("tenancy app");
    let docs = open_store(&directory.path().join("docs.sqlite")).expect("docs store");
    let response = raw_request(
        build_app(docs, Some(tenancy), &[], Some(verifier), None),
        "GET /v1/tenancy/orgs HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 401"), "{response}");
}

fn web_bundle() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    std::fs::write(dir.path().join("index.html"), "<html>shell-marker</html>").expect("index");
    std::fs::write(dir.path().join("app.js"), "console.log('asset-marker');").expect("asset");
    dir
}

#[tokio::test]
async fn web_bundle_serves_assets_and_spa_deep_links() {
    let bundle = web_bundle();
    let store_dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&store_dir.path().join("docs.sqlite")).expect("store");
    let app = with_web(
        build_app(store, None, &[], None, None),
        Some(bundle.path().to_path_buf()),
    );
    let asset = raw_request(
        app.clone(),
        "GET /app.js HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(asset.starts_with("HTTP/1.1 200"), "{asset}");
    assert!(asset.contains("asset-marker"), "{asset}");
    let deep_link = raw_request(
        app,
        "GET /flows/flw_1 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(deep_link.starts_with("HTTP/1.1 200"), "{deep_link}");
    assert!(deep_link.contains("shell-marker"), "{deep_link}");
}

#[tokio::test]
async fn web_bundle_does_not_capture_api_routes() {
    let bundle = web_bundle();
    let store_dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&store_dir.path().join("docs.sqlite")).expect("store");
    let app = with_web(
        build_app(store, None, &[], None, None),
        Some(bundle.path().to_path_buf()),
    );
    let response = raw_request(
        app,
        "GET /v1/tasks HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(!response.contains("shell-marker"), "{response}");
}

#[tokio::test]
async fn no_web_bundle_leaves_unknown_paths_unanswered() {
    let store_dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&store_dir.path().join("docs.sqlite")).expect("store");
    let app = with_web(build_app(store, None, &[], None, None), None);
    let response = raw_request(
        app,
        "GET /flows/flw_1 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 404"), "{response}");
}

struct FixedTasks(Result<Vec<TaskSummary>, String>);

impl TaskSource for FixedTasks {
    fn list(&self) -> Result<Vec<TaskSummary>, String> {
        self.0.clone()
    }
}

fn one_task() -> TaskSummary {
    TaskSummary {
        spec: "plaesy-agent-platform".to_owned(),
        topic: "plaesy-agent-platform".to_owned(),
        status: "doing".to_owned(),
        name: "high_feature-x".to_owned(),
        title: "Judul uji".to_owned(),
        phase: "implement".to_owned(),
    }
}

fn local_store() -> (tempfile::TempDir, SharedStore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let store = open_store(&dir.path().join("docs.sqlite")).expect("store");
    (dir, store)
}

#[tokio::test]
async fn local_app_serves_tasks_without_a_token() {
    let (_dir, store) = local_store();
    let app = build_local_app(store, 8790, Arc::new(FixedTasks(Ok(vec![one_task()]))));
    let response = raw_request(
        app,
        "GET /v1/tasks HTTP/1.1\r\nHost: 127.0.0.1:8790\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("\"title\":\"Judul uji\""), "{response}");
}

#[tokio::test]
async fn local_app_reports_an_unreadable_vault_as_unavailable() {
    let (_dir, store) = local_store();
    let app = build_local_app(
        store,
        8790,
        Arc::new(FixedTasks(Err("tidak ada".to_owned()))),
    );
    let response = raw_request(
        app,
        "GET /v1/tasks HTTP/1.1\r\nHost: 127.0.0.1:8790\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 503"), "{response}");
    assert!(
        !response.contains("tidak ada"),
        "detail must not leak: {response}"
    );
}

#[tokio::test]
async fn local_app_refuses_a_foreign_host_name() {
    let (_dir, store) = local_store();
    let app = build_local_app(store, 8790, Arc::new(FixedTasks(Ok(vec![one_task()]))))
        .layer(axum::middleware::from_fn(require_loopback_host));
    let foreign = raw_request(
        app.clone(),
        "GET /v1/tasks HTTP/1.1\r\nHost: evil.example:8790\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");
    let local = raw_request(
        app,
        "GET /v1/tasks HTTP/1.1\r\nHost: localhost:8790\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(local.starts_with("HTTP/1.1 200"), "{local}");
}

#[test]
fn loopback_host_check_accepts_only_loopback_names() {
    for host in [
        "127.0.0.1:8790",
        "127.0.0.1",
        "localhost:8790",
        "[::1]:8790",
    ] {
        assert!(is_loopback_host(host), "{host} should be accepted");
    }
    for host in [
        "evil.example:8790",
        "127.0.0.1.nip.io",
        "localhost.evil.example",
        "",
    ] {
        assert!(!is_loopback_host(host), "{host} should be refused");
    }
}

/// Settings go to a scratch folder that these route tests never read.
fn build_local_app(store: SharedStore, port: u16, tasks: Arc<dyn TaskSource>) -> axum::Router {
    let scratch = tempfile::tempdir().expect("tempdir");
    super::build_local_app(
        store,
        port,
        tasks,
        SettingsStore::new(scratch.path().to_path_buf()),
        None,
    )
}

fn settings_app(dir: &std::path::Path) -> axum::Router {
    let store = open_store(&dir.join("docs.sqlite")).expect("store");
    super::build_local_app(
        store,
        8790,
        Arc::new(FixedTasks(Ok(vec![one_task()]))),
        SettingsStore::new(dir.to_path_buf()),
        None,
    )
}

fn put_request(origin: Option<&str>, body: &str) -> String {
    let origin_line = origin
        .map(|origin| format!("Origin: {origin}\r\n"))
        .unwrap_or_default();
    format!(
        "PUT /v1/settings HTTP/1.1\r\nHost: 127.0.0.1:8790\r\n{origin_line}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[tokio::test]
async fn settings_read_never_returns_the_key() {
    let dir = tempfile::tempdir().expect("tempdir");
    SettingsStore::new(dir.path().to_path_buf())
        .update(ChatSettingsUpdate {
            thinking: false,
            provider: "anthropic".to_owned(),
            model: "claude-test".to_owned(),
            endpoint: String::new(),
            api_key: Some("sk-secret-value".to_owned()),
        })
        .expect("seed");
    let response = raw_request(
        settings_app(dir.path()),
        "GET /v1/settings HTTP/1.1\r\nHost: 127.0.0.1:8790\r\nConnection: close\r\n\r\n",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
    assert!(response.contains("\"api_key_set\":true"), "{response}");
    assert!(
        !response.contains("sk-secret-value"),
        "key leaked: {response}"
    );
}

#[tokio::test]
async fn settings_write_is_refused_without_a_local_origin() {
    let dir = tempfile::tempdir().expect("tempdir");
    let body = r#"{"provider":"anthropic","model":"m","api_key":"sk-x"}"#;
    let foreign = raw_request(
        settings_app(dir.path()),
        &put_request(Some("https://evil.example"), body),
    )
    .await;
    assert!(foreign.starts_with("HTTP/1.1 403"), "{foreign}");
    let missing = raw_request(settings_app(dir.path()), &put_request(None, body)).await;
    assert!(missing.starts_with("HTTP/1.1 403"), "{missing}");
    assert!(!dir.path().join(".env").exists(), "nothing may be written");
}

#[tokio::test]
async fn settings_write_from_the_local_app_saves_and_hides_the_key() {
    let dir = tempfile::tempdir().expect("tempdir");
    let body = r#"{"provider":"anthropic","model":"claude-test","api_key":"sk-local-1"}"#;
    let saved = raw_request(
        settings_app(dir.path()),
        &put_request(Some("http://127.0.0.1:8790"), body),
    )
    .await;
    assert!(saved.starts_with("HTTP/1.1 200"), "{saved}");
    assert!(!saved.contains("sk-local-1"), "key echoed: {saved}");
    let env = std::fs::read_to_string(dir.path().join(".env")).expect("env");
    assert!(env.contains("ANTHROPIC_API_KEY=sk-local-1"), "{env}");
}

#[tokio::test]
async fn settings_write_reports_invalid_values_without_storing_them() {
    let dir = tempfile::tempdir().expect("tempdir");
    let body = r#"{"provider":"nope","model":"m"}"#;
    let response = raw_request(
        settings_app(dir.path()),
        &put_request(Some("http://127.0.0.1:8790"), body),
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    assert!(!dir.path().join("config.toml").exists());
}

/// Restore hanya dari origin lokal. Tanpa Origin, permintaan ditolak sebelum menyentuh file.
#[tokio::test]
async fn checkpoint_restore_refuses_a_request_without_the_local_origin() {
    let (_dir, store) = local_store();
    let app = build_local_app(store, 8790, Arc::new(FixedTasks(Ok(Vec::new()))));
    let response = raw_request(
        app,
        "POST /v1/checkpoints/cp-1/restore HTTP/1.1
Host: 127.0.0.1:8790
Content-Length: 0
Connection: close

",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 403"), "{response}");
}

/// Id checkpoint yang tidak dikenal menghasilkan 400 dengan pesan, bukan 500.
#[tokio::test]
async fn checkpoint_restore_reports_an_unknown_id() {
    let (_dir, store) = local_store();
    let app = build_local_app(store, 8790, Arc::new(FixedTasks(Ok(Vec::new()))));
    let response = raw_request(
        app,
        "POST /v1/checkpoints/cp-9/restore HTTP/1.1
Host: 127.0.0.1:8790
Origin: http://127.0.0.1:8790
Content-Length: 0
Connection: close

",
    )
    .await;
    assert!(response.starts_with("HTTP/1.1 400"), "{response}");
    assert!(response.contains("tidak ditemukan"), "{response}");
}
