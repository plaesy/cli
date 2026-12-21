//! `plaesy web`: run the Dioxus web client.

use super::CliResult;
use clap::{Args as ClapArgs, Subcommand};
use std::process::Command as ProcessCommand;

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

    let status = command.status().map_err(|error| {
        format!(
            "failed to start Dioxus CLI `dx`: {error}; install it with `cargo install dioxus-cli`"
        )
    })?;
    if !status.success() {
        return Err(format!("Dioxus CLI `dx` exited with {status}").into());
    }
    Ok(())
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
