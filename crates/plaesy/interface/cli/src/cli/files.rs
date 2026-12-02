//! `plaesy files`: local advisory file-ownership claims.
use super::{common::find_root, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use std::io::{self, Write};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

#[derive(Debug, ClapArgs)]
pub struct Args {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Declare that an agent is working on a project-relative file (advisory only)
    Claim {
        path: String,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        task: Option<String>,
        #[arg(long, default_value_t = 1800)]
        ttl: u64,
    },
    /// Show declared active holders of a file (not OS processes)
    Who { path: String },
    /// List declared active file claims
    List,
    /// Watch active claim snapshots and print observed changes as JSONL
    Watch {
        /// Polling interval, in milliseconds (100..=60000)
        #[arg(long, default_value_t = 500)]
        interval_ms: u64,
        /// Exit after this many intervals; 0 runs until interrupted
        #[arg(long, default_value_t = 0)]
        max_polls: u64,
    },
    /// Release your matching claim
    Release {
        path: String,
        #[arg(long)]
        agent: String,
        #[arg(long)]
        lease: String,
    },
    /// Print the digest of a file now on disk (or `absent`) to use as --base in `files write`
    Base { path: String },
    /// Write a file only if it still matches --base; otherwise keep your content and exit non-zero
    Write {
        path: String,
        /// Digest from `files base`, or `absent` if the file did not exist when you read it
        #[arg(long)]
        base: String,
        /// File holding the new content
        #[arg(long)]
        from: PathBuf,
        /// How long to wait for the write lock, in milliseconds
        #[arg(long, default_value_t = 5000)]
        lock_timeout_ms: u64,
    },
}

pub fn run(args: &Args) -> CliResult {
    let Some(command) = &args.command else {
        return super::print_group_help("files");
    };
    let root: PathBuf = find_root()?;
    match command {
        Command::Claim {
            path,
            agent,
            task,
            ttl,
        } => {
            let c = crate::files::claim(&root, path, agent, task.as_deref(), *ttl)?;
            println!(
                "Advisory claim: {} — agent={} lease={} expires={}{}",
                c.path,
                c.agent,
                c.lease_id,
                c.expires_at,
                c.task
                    .as_ref()
                    .map(|t| format!(" task={t}"))
                    .unwrap_or_default()
            );
            println!(
                "This is a coordination notice only; it does not prevent other processes from editing the file."
            );
        }
        Command::Who { path } => {
            let claims = crate::files::list(&root, Some(path))?;
            if claims.is_empty() {
                println!("No active advisory claim for {path}");
            }
            for c in claims {
                println!(
                    "{} — agent={} lease={} expires={}{}",
                    c.path,
                    c.agent,
                    c.lease_id,
                    c.expires_at,
                    c.task.map(|t| format!(" task={t}")).unwrap_or_default()
                );
            }
            println!("Claims are self-declared labels, not OS process or session identity.");
        }
        Command::List => {
            for c in crate::files::list(&root, None)? {
                println!(
                    "{} — agent={} lease={} expires={}{}",
                    c.path,
                    c.agent,
                    c.lease_id,
                    c.expires_at,
                    c.task
                        .map(|task| format!(" task={task}"))
                        .unwrap_or_default()
                );
            }
            println!("Claims are advisory declarations; writes are not fenced.");
        }
        Command::Watch {
            interval_ms,
            max_polls,
        } => watch(&root, *interval_ms, *max_polls)?,
        Command::Release { path, agent, lease } => {
            crate::files::release_lease(&root, path, agent, lease)?;
            println!("Released advisory claim: {path} — agent={agent} lease={lease}");
        }
        Command::Base { path } => {
            let base = crate::isolation::read_base(&root, path)?;
            println!("{}", base.digest.as_deref().unwrap_or("absent"));
        }
        Command::Write {
            path,
            base,
            from,
            lock_timeout_ms,
        } => {
            let content = std::fs::read(from)?;
            let expected = (base != "absent").then(|| base.clone());
            let base = crate::isolation::Base {
                path: path.clone(),
                digest: expected,
            };
            let timeout = Duration::from_millis(*lock_timeout_ms);
            match crate::isolation::write_if_unchanged(&root, &base, &content, timeout)? {
                crate::isolation::Outcome::Written { digest } => {
                    println!("Written {path} digest={digest}");
                }
                crate::isolation::Outcome::Stale { current, proposal } => {
                    return Err(format!(
                        "stale base for {path}: the file changed (now {}). Nothing was written; your content is kept at {}",
                        current.as_deref().unwrap_or("absent"),
                        proposal.display()
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

fn watch(root: &std::path::Path, interval_ms: u64, max_polls: u64) -> CliResult {
    if !(100..=60_000).contains(&interval_ms) {
        return Err("--interval-ms must be 100..=60000".into());
    }
    let mut previous = crate::files::snapshot(root)?;
    let mut stdout = io::BufWriter::new(io::stdout().lock());
    for poll in 1.. {
        thread::sleep(Duration::from_millis(interval_ms));
        let current = crate::files::snapshot(root)?;
        for change in crate::files::diff_snapshots(&previous, &current) {
            let event =
                serde_json::json!({"timestamp": chrono::Utc::now().to_rfc3339(), "change": change});
            serde_json::to_writer(&mut stdout, &event)?;
            stdout.write_all(b"\n")?;
            stdout.flush()?;
        }
        previous = current;
        if max_polls != 0 && poll >= max_polls {
            break;
        }
    }
    Ok(())
}
