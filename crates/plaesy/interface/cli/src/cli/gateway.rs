//! `plaesy gateway serve`: a long-running local listener for one agent name.
//!
//! It polls the local relay (`plaesy relay`) and prints each new message as it arrives, without
//! opening a chat session. Messages are shown, never acted on, and nothing is acknowledged, so the
//! person still decides what to do. The gateway opens no network port; it only reads the local
//! relay database of the repository.

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

use super::chat_agents;
use super::CliResult;

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub command: Action,
}

#[derive(Debug, clap::Subcommand)]
pub enum Action {
    /// Watch the relay for messages to one agent name and print each new one.
    Serve(ServeArgs),
}

#[derive(Debug, clap::Args)]
pub struct ServeArgs {
    /// Agent name whose inbox is polled.
    #[arg(long)]
    pub agent: String,
    /// Repository whose relay database is read.
    #[arg(long, default_value = ".")]
    pub path: PathBuf,
    /// Fallback check interval in seconds, used when file watching is unavailable.
    #[arg(long, default_value_t = 5)]
    pub interval: u64,
}

pub fn run(args: &Args) -> CliResult {
    match &args.command {
        Action::Serve(serve) => serve_forever(serve),
    }
}

fn serve_forever(serve: &ServeArgs) -> CliResult {
    let interval = Duration::from_secs(serve.interval.max(1));
    eprintln!(
        "gateway: watching relay for {} (fallback check every {}s, Ctrl+C to stop)",
        serve.agent,
        interval.as_secs()
    );
    let listener = chat_agents::spawn_listener(
        serve.path.clone(),
        serve.agent.clone(),
        interval,
        |text| write_line(&mut io::stdout().lock(), &terminal_safe(text)),
        |problem| eprintln!("gateway: {problem}"),
    );
    // The listener runs until it fails. A closed stdout or a panic ends it, and the gateway exits
    // with that error instead of parking forever.
    match listener.join() {
        Ok(Ok(())) => Ok(()),
        Ok(Err(err)) => Err(format!("gateway: stopped, stdout could not be written: {err}").into()),
        Err(_) => Err("gateway: stopped, the listener thread panicked".into()),
    }
}

/// Writes one line and flushes it. A write error, such as a closed pipe, is returned to the caller.
fn write_line(out: &mut impl Write, text: &str) -> io::Result<()> {
    writeln!(out, "{text}")?;
    out.flush()
}

/// Makes relay text safe to print. Line feeds and tabs are kept; every other control character
/// (escape, carriage return, bell, and the C1 range such as U+009B) is removed.
#[must_use]
pub fn terminal_safe(text: &str) -> String {
    text.chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

/// Makes an identity field safe to print without hiding control characters that distinguish names.
#[must_use]
pub fn terminal_visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
#[path = "gateway_test.rs"]
mod gateway_test;
