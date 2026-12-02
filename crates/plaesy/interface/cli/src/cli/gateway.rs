//! `plaesy gateway serve`: a long-running local listener for one agent name.
//!
//! It polls the local relay (`plaesy relay`) and prints each new message as it arrives, without
//! opening a chat session. Messages are shown, never acted on, and nothing is acknowledged, so the
//! person still decides what to do. The gateway opens no network port; it only reads the local
//! relay database of the repository.

use std::path::PathBuf;
use std::thread;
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
    chat_agents::spawn_listener(serve.path.clone(), serve.agent.clone(), interval, |text| {
        println!("{}", terminal_safe(text));
    });
    loop {
        thread::park();
    }
}

/// Makes relay text safe to print. Line feeds and tabs are kept. Every other control character
/// (escape, carriage return, bell, and the C1 range such as U+009B) is written as a visible
/// `\u{..}` escape, so a message cannot clear the screen, set colors, or overwrite the line.
#[must_use]
pub fn terminal_safe(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        } else {
            out.push_str(&format!("\\u{{{:x}}}", c as u32));
        }
    }
    out
}

#[cfg(test)]
#[path = "gateway_test.rs"]
mod gateway_test;
