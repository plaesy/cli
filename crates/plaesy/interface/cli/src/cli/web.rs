//! `plaesy web`: run the Dioxus web client.

use super::CliResult;
use clap::{Args as ClapArgs, Subcommand};
use std::{
    io::{BufRead, BufReader},
    process::{Command as ProcessCommand, Stdio},
    thread,
};

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: WebCommand,
}

#[derive(Debug, Subcommand)]
pub enum WebCommand {
    /// Build and serve the web client locally.
    Start {
        /// Address to bind the development server to.
        #[arg(long, default_value = "127.0.0.1")]
        bind: String,
        /// Port for the web client.
        #[arg(long, default_value_t = 8080)]
        port: u16,
        /// Open browser automatically.
        #[arg(long, default_value_t = false)]
        open: bool,
    },
    /// Build the web client for deployment.
    Build,
}

/// Runs a Dioxus CLI operation for the Plaesy web client.
pub fn run(args: &Args) -> CliResult {
    let mut command = ProcessCommand::new("dx");
    command
        .arg(match &args.command {
            WebCommand::Start { .. } => "serve",
            WebCommand::Build => "build",
        })
        .args([
            "--web",
            "--package",
            "plaesy-interface-client",
            "--features",
            "web",
            "--bin",
            "plaesy-web",
        ]);

    if let WebCommand::Start { bind, port, open } = &args.command {
        command.args(["--addr", bind, "--port", &port.to_string()]);
        if !open {
            command.arg("--open=false");
        }
    }

    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| {
        let message = format!(
            "failed to start Dioxus CLI `dx`: {error}; install it with `cargo install dioxus-cli`"
        );
        crate::trace::event(
            "web.dx.spawn_error",
            serde_json::json!({ "error": message }),
        );
        message
    })?;
    let stdout = child.stdout.take().expect("piped stdout must be available");
    let stderr = child.stderr.take().expect("piped stderr must be available");
    let stdout_reader = thread::spawn(move || trace_output(stdout, "stdout"));
    let stderr_reader = thread::spawn(move || trace_output(stderr, "stderr"));
    let status = child
        .wait()
        .map_err(|error| format!("failed waiting for Dioxus CLI `dx`: {error}"))?;
    let _ = stdout_reader.join();
    let _ = stderr_reader.join();
    crate::trace::event(
        "web.dx.exit",
        serde_json::json!({ "success": status.success(), "code": status.code() }),
    );
    if !status.success() {
        return Err(format!("Dioxus CLI `dx` exited with {status}").into());
    }
    Ok(())
}

fn trace_output(reader: impl std::io::Read, stream: &str) {
    for line in BufReader::new(reader).lines() {
        match line {
            Ok(line) => {
                if stream == "stderr" {
                    eprintln!("{line}");
                } else {
                    println!("{line}");
                }
                crate::trace::event(
                    "web.dx.output",
                    serde_json::json!({ "stream": stream, "line": line }),
                );
            }
            Err(error) => crate::trace::event(
                "web.dx.read_error",
                serde_json::json!({ "stream": stream, "error": error.to_string() }),
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Debug, Parser)]
    struct TestCli {
        #[command(flatten)]
        command: Args,
    }

    #[test]
    fn parses_web_start_defaults_and_overrides() {
        let defaults = TestCli::try_parse_from(["plaesy", "start"]).expect("default args");
        assert!(matches!(
            defaults.command.command,
            WebCommand::Start { bind, port: 8080, open: false } if bind == "127.0.0.1"
        ));
        let custom = TestCli::try_parse_from([
            "plaesy",
            "start",
            "--bind",
            "localhost",
            "--port",
            "9000",
            "--open",
        ])
        .expect("custom args");
        assert!(matches!(
            custom.command.command,
            WebCommand::Start { bind, port: 9000, open: true } if bind == "localhost"
        ));
    }
}
