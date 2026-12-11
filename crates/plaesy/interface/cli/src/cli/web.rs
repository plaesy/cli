//! `plaesy web`: start the local SQLite-backed Dioxus web editor.

use std::path::{Path, PathBuf};
use std::process::{Child, Command as ProcessCommand, Stdio};

use axum::Router;
use clap::{Args as ClapArgs, Subcommand};
use tower_http::services::{ServeDir, ServeFile};

use super::CliResult;

const DEFAULT_API_BIND: &str = "127.0.0.1:8790";
const DEFAULT_WEB_BIND: &str = "127.0.0.1";
const DEFAULT_WEB_PORT: u16 = 8080;
const DEFAULT_DB: &str = ".plaesy/local-dashboard.sqlite";

/// Web dashboard commands.
#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

/// Web dashboard subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start the local SQLite API and packaged web editor.
    Start(StartArgs),
}

/// Options for `plaesy web start`.
#[derive(Debug, ClapArgs)]
pub struct StartArgs {
    /// Run the Dioxus development server instead of packaged web assets.
    #[arg(long)]
    pub dev: bool,
    /// Loopback API bind address.
    #[arg(long, default_value = DEFAULT_API_BIND)]
    pub api_bind: String,
    /// SQLite database file used by the API.
    #[arg(long, default_value = DEFAULT_DB)]
    pub db: PathBuf,
    /// Packaged web asset directory. Defaults to `web` beside the executable.
    #[arg(long)]
    pub web_dir: Option<PathBuf>,
    /// Web bind host.
    #[arg(long, default_value = DEFAULT_WEB_BIND)]
    pub web_bind: String,
    /// Web editor port.
    #[arg(long, default_value_t = DEFAULT_WEB_PORT)]
    pub web_port: u16,
}

/// Starts the local API and web editor, then waits for the web process.
///
/// # Errors
///
/// Returns an error when either child process cannot be started or the web process exits.
pub fn run(args: &Args) -> CliResult {
    match &args.command {
        Command::Start(start) => start_dashboard(start),
    }
}

fn start_dashboard(args: &StartArgs) -> CliResult {
    let executable = std::env::current_exe()?;
    let cors_origin = format!("http://{}:{}", args.web_bind, args.web_port);
    let mut api = ProcessCommand::new(&executable)
        .arg("--plain")
        .arg("server")
        .arg("--bind")
        .arg(&args.api_bind)
        .arg("--db")
        .arg(&args.db)
        .env("PLAESY_SERVER_CORS_ORIGINS", &cors_origin)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()?;

    let result = if args.dev {
        run_dioxus_dev(args)
    } else {
        let web_dir = resolve_web_dir(args.web_dir.as_deref(), &executable)?;
        run_packaged_web(args, web_dir)
    };
    terminate(&mut api);
    result
}

fn run_dioxus_dev(args: &StartArgs) -> CliResult {
    let mut web = ProcessCommand::new("dx")
        .arg("serve")
        .arg("--web")
        .arg("--package")
        .arg("plaesy-interface-client")
        .arg("--features")
        .arg("web")
        .arg("--bin")
        .arg("plaesy-web")
        .arg("--addr")
        .arg(&args.web_bind)
        .arg("--port")
        .arg(args.web_port.to_string())
        .arg("--open=false")
        .stdin(Stdio::inherit())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .map_err(|error| format!("gagal menjalankan dx: {error}"))?;

    eprintln!("Plaesy web development server berjalan dengan dx");
    wait_for_web(&mut web)
}

fn run_packaged_web(args: &StartArgs, web_dir: PathBuf) -> CliResult {
    let index = web_dir.join("index.html");
    let app =
        Router::new().fallback_service(ServeDir::new(&web_dir).fallback(ServeFile::new(index)));
    let bind = format!("{}:{}", args.web_bind, args.web_port);
    let runtime = tokio::runtime::Runtime::new()?;
    eprintln!("Plaesy web berjalan di http://{bind}/flows/flw_01J9Z3K8");
    eprintln!("Web assets: {}", web_dir.display());
    eprintln!("SQLite: {}", args.db.display());
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(&bind).await?;
        axum::serve(listener, app)
            .with_graceful_shutdown(shutdown_signal())
            .await
            .map_err(|error| -> Box<dyn std::error::Error> { Box::new(error) })
    })
}

fn resolve_web_dir(
    configured: Option<&Path>,
    executable: &Path,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let candidates = configured
        .map(Path::to_path_buf)
        .into_iter()
        .chain(std::env::var_os("PLAESY_WEB_DIR").map(PathBuf::from))
        .chain(executable.parent().map(|parent| parent.join("web")))
        .chain(
            std::env::current_dir()
                .ok()
                .map(|root| root.join("target/dx/plaesy-web/debug/web/public")),
        );
    for candidate in candidates {
        if candidate.join("index.html").is_file() {
            return Ok(candidate);
        }
    }
    Err("web assets tidak ditemukan; paket rilis harus menyediakan folder `web` di samping binary. Developer dapat memakai `plaesy web start --dev` setelah memasang dx atau memberikan `--web-dir` ke hasil dx build.".into())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}

fn wait_for_web(web: &mut Child) -> CliResult {
    let status = web.wait()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("dx serve berhenti dengan status {status}").into())
    }
}

fn terminate(child: &mut Child) {
    if child.try_wait().ok().flatten().is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::{Cli, Command as RootCommand};
    use clap::Parser;
    use tempfile::tempdir;

    #[test]
    fn defaults_use_packaged_loopback_sqlite_dashboard() {
        let args = Cli::parse_from(["plaesy", "web", "start"]);
        let RootCommand::Web(args) = args.command else {
            panic!("expected web command");
        };
        let Command::Start(args) = args.command;
        assert!(!args.dev);
        assert_eq!(args.api_bind, DEFAULT_API_BIND);
        assert_eq!(args.db, PathBuf::from(DEFAULT_DB));
        assert_eq!(args.web_bind, DEFAULT_WEB_BIND);
        assert_eq!(args.web_port, DEFAULT_WEB_PORT);
    }

    #[test]
    fn resolves_a_directory_with_index_html() {
        let dir = tempdir().expect("temporary web directory");
        std::fs::write(dir.path().join("index.html"), "ok").expect("index fixture");
        let resolved = resolve_web_dir(Some(dir.path()), Path::new("missing/plaesy.exe"))
            .expect("configured web directory");
        assert_eq!(resolved, dir.path());
    }
}
