//! `plaesy web`: start the local SQLite-backed Dioxus web editor.

use std::path::PathBuf;
use std::process::{Child, Command as ProcessCommand, Stdio};

use clap::{Args as ClapArgs, Subcommand};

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
    /// Start the local SQLite API and Dioxus web editor.
    Start(StartArgs),
}

/// Options for `plaesy web start`.
#[derive(Debug, ClapArgs)]
pub struct StartArgs {
    /// Loopback API bind address.
    #[arg(long, default_value = DEFAULT_API_BIND)]
    pub api_bind: String,
    /// SQLite database file used by the API.
    #[arg(long, default_value = DEFAULT_DB)]
    pub db: PathBuf,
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

    let web_result = ProcessCommand::new("dx")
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
        .spawn();

    let mut web = match web_result {
        Ok(child) => child,
        Err(error) => {
            terminate(&mut api);
            return Err(format!("gagal menjalankan dx: {error}").into());
        }
    };

    eprintln!(
        "Plaesy web berjalan di http://{}:{}/flows/flw_01J9Z3K8",
        args.web_bind, args.web_port
    );
    eprintln!("SQLite: {}", args.db.display());

    let result = wait_for_web(&mut web);
    terminate(&mut api);
    result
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

    #[test]
    fn defaults_use_loopback_sqlite_dashboard() {
        let args = Cli::parse_from(["plaesy", "web", "start"]);
        let RootCommand::Web(args) = args.command else {
            panic!("expected web command");
        };
        let Command::Start(args) = args.command;
        assert_eq!(args.api_bind, DEFAULT_API_BIND);
        assert_eq!(args.db, PathBuf::from(DEFAULT_DB));
        assert_eq!(args.web_bind, DEFAULT_WEB_BIND);
        assert_eq!(args.web_port, DEFAULT_WEB_PORT);
    }
}
