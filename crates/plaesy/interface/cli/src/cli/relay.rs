//! CLI for durable direct relay messages between registered agent identities.

use clap::{Parser, Subcommand};
use std::path::PathBuf;

use super::CliResult;

#[derive(Debug, Parser)]
#[command(arg_required_else_help = true)]
pub struct Args {
    /// SQLite database file. Protect it as private project data.
    #[arg(long, default_value = ".plaesy/relay.sqlite")]
    db: PathBuf,
    #[command(subcommand)]
    command: Action,
}

#[derive(Debug, Subcommand)]
enum Action {
    /// Send a durable message (repeat the ID for an idempotent retry).
    Send {
        #[arg(long)]
        id: String,
        #[arg(long)]
        from: String,
        #[arg(long)]
        to: String,
        body: String,
    },
    /// List pending messages for one agent. Read-only: it does not claim the message, acknowledge it,
    /// or move its task. Use `claim` to take delivery.
    Inbox {
        #[arg(long)]
        agent: String,
        #[arg(long, default_value_t = 100)]
        limit: usize,
    },
    /// Wait until a message is pending, then print it. Read-only, like `inbox`: it does not claim
    /// or acknowledge the message, and its task does not move. Use `claim` to take delivery.
    Wait {
        #[arg(long)]
        agent: String,
        /// Maximum seconds to wait; zero waits indefinitely.
        #[arg(long, default_value_t = 60)]
        timeout: u64,
        /// Poll interval in milliseconds.
        #[arg(long, default_value_t = 500)]
        poll_interval: u64,
    },
    /// Atomically claim the next available message with a bounded lease.
    Claim {
        #[arg(long)]
        agent: String,
        #[arg(long, default_value_t = 300)]
        lease_seconds: u64,
        /// Claim to show the message to a person: does not count as an attempt. Finish it with
        /// `ack --displayed`.
        #[arg(long)]
        display: bool,
    },
    /// Extend the lease of a claimed message that is still held by this token.
    Renew {
        #[arg(long)]
        id: String,
        #[arg(long)]
        agent: String,
        /// Lease token returned by `claim`; must not have expired.
        #[arg(long = "lease-token")]
        lease_token: String,
        #[arg(long, default_value_t = 300)]
        lease_seconds: u64,
    },
    /// Ask the sender for input while holding a claim: the task moves to `input-required`, the
    /// lease is released, and the attempt is not counted. Answers come back with the next claim.
    RequestInput {
        #[arg(long)]
        id: String,
        #[arg(long)]
        agent: String,
        /// Lease token returned by `claim`; must not have expired.
        #[arg(long = "lease-token")]
        lease_token: String,
        /// The question for the sender.
        #[arg(long)]
        question: String,
    },
    /// Acknowledge a pending message addressed to one agent.
    Ack {
        #[arg(long)]
        id: String,
        #[arg(long)]
        agent: String,
        /// Opaque lease token returned by `claim`; required for claimed messages.
        #[arg(long = "lease-token")]
        lease_token: Option<String>,
        /// Finish a display claim: the task becomes `displayed`, not `completed`. Needs
        /// `--lease-token`.
        #[arg(long)]
        displayed: bool,
    },
}

/// Execute the direct-message CLI action.
pub fn run(args: &Args) -> CliResult {
    if let Some(parent) = args.db.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let mut store = crate::relay::MessageStore::open(&args.db)?;
    match &args.command {
        Action::Send { id, from, to, body } => {
            let mut message = store.send(id, from, to, body)?;
            message.lease_owner = None;
            println!("{}", serde_json::to_string(&message)?);
        }
        Action::Inbox { agent, limit } => {
            let mut messages = store.inbox(agent, *limit)?;
            for message in &mut messages {
                message.lease_owner = None;
            }
            println!("{}", serde_json::to_string_pretty(&messages)?);
        }
        Action::Wait {
            agent,
            timeout,
            poll_interval,
        } => {
            if *poll_interval == 0 {
                return Err("poll interval must be greater than zero milliseconds".into());
            }
            let deadline = (*timeout > 0)
                .then(|| std::time::Instant::now() + std::time::Duration::from_secs(*timeout));
            loop {
                let messages = store.inbox(agent, 1)?;
                if let Some(mut message) = messages.into_iter().next() {
                    message.lease_owner = None;
                    println!("{}", serde_json::to_string(&message)?);
                    break;
                }
                if deadline.is_some_and(|end| std::time::Instant::now() >= end) {
                    println!("null");
                    break;
                }
                let interval = std::time::Duration::from_millis(*poll_interval);
                let sleep_for = deadline
                    .map(|end| {
                        interval.min(end.saturating_duration_since(std::time::Instant::now()))
                    })
                    .unwrap_or(interval);
                std::thread::sleep(sleep_for);
            }
        }
        Action::Claim {
            agent,
            lease_seconds,
            display,
        } => {
            let message = if *display {
                store.claim_next_displayed(agent, *lease_seconds)?
            } else {
                store.claim_next(agent, *lease_seconds)?
            };
            println!("{}", serde_json::to_string(&message)?);
        }
        Action::RequestInput {
            id,
            agent,
            lease_token,
            question,
        } => {
            store.request_input(id, agent, lease_token, question)?;
            println!("input requested for {id}");
        }
        Action::Renew {
            id,
            agent,
            lease_token,
            lease_seconds,
        } => {
            let Some(expiry) = store.renew_claim(id, agent, lease_token, *lease_seconds)? else {
                return Err(
                    "lease is missing, expired, already finished, or the lease token is stale"
                        .into(),
                );
            };
            println!(
                "{}",
                serde_json::json!({ "id": id, "lease_expiry_epoch_ms": expiry })
            );
        }
        Action::Ack {
            id,
            agent,
            lease_token,
            displayed,
        } => {
            let acknowledged = match (lease_token, displayed) {
                (Some(token), true) => store.acknowledge_claim_displayed(id, agent, token)?,
                (Some(token), false) => store.acknowledge_claim(id, agent, token)?,
                (None, true) => {
                    return Err("--displayed needs --lease-token from a display claim".into());
                }
                (None, false) => store.acknowledge(id, agent)?,
            };
            if !acknowledged {
                return Err(
                    "message is missing, already acknowledged, leased, or lease token is stale"
                        .into(),
                );
            }
            println!("acknowledged {id}");
        }
    }
    Ok(())
}
