//! `plaesy os-automation run`: one permission-gated action inside a pinned sandbox (spec R9, R10).
//!
//! The owner pins the platform, the allowed actions, and the sandbox root in
//! `.plaesy/os-automation.json`. Without that file nothing runs. The pin is local state and is
//! not committed. Example:
//!
//! ```json
//! {"platform": "windows", "actions": ["read_file", "list_dir"], "sandbox_root": "C:\\sandbox"}
//! ```
//!
//! Each action also needs a grant (`plaesy approvals approve os.read_file`) and external effects
//! on for this deployment (`PLAESY_EXTERNAL_EFFECTS=1`). Every decision is appended to
//! `.plaesy/audit.log` with the action and the reason, and never with file content.

use super::{approvals::audit_at, common::find_root, CliResult};
use clap::{Args as ClapArgs, Subcommand};
use plaesy_adapter_runstore::RunLog;
use plaesy_adapter_runtime::adapter::CancelFlag;
use plaesy_adapter_runtime::os_automation::{perform, Done, Stopped};
use plaesy_domain_workflow::os_automation::{decide, parse_pin, Action, Pin, Platform};
use plaesy_domain_workflow::policy::approvals::ApprovalStore;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// Pin file under `.plaesy`.
const PIN_FILE: &str = "os-automation.json";

#[derive(Debug, ClapArgs)]
#[command(arg_required_else_help = true)]
pub struct Args {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Run one action (`read_file`, `write_file`, or `list_dir`) inside the pinned sandbox.
    Run {
        /// Action name.
        #[arg(long)]
        action: String,
        /// Path relative to the sandbox root. No `..` and no absolute paths.
        #[arg(long)]
        path: String,
        /// File whose bytes `write_file` stores. Required for `write_file` only.
        #[arg(long)]
        content_file: Option<PathBuf>,
    },
}

pub fn run(args: &Args) -> CliResult {
    match &args.command {
        Command::Run {
            action,
            path,
            content_file,
        } => run_action(&find_root()?, action, path, content_file.as_deref()),
    }
}

fn run_action(
    root: &Path,
    action_name: &str,
    relative: &str,
    content_file: Option<&Path>,
) -> CliResult {
    let action = Action::parse(action_name).ok_or_else(|| {
        format!("unknown action: {action_name} (use read_file, write_file, or list_dir)")
    })?;
    let state = root.join(".plaesy");
    std::fs::create_dir_all(&state)?;
    let pin = read_pin(&state.join(PIN_FILE))?;

    let content = match (action, content_file) {
        (Action::WriteFile, Some(file)) => {
            std::fs::read(file).map_err(|error| format!("cannot read content file: {error}"))?
        }
        (Action::WriteFile, None) => return Err("write_file needs --content-file".into()),
        _ => Vec::new(),
    };

    let granted = ApprovalStore::new(RunLog::open(state.join("approvals.log")))
        .is_approved(&action.grant_id())
        .map_err(|error| error.to_string())?;
    let external_effects = std::env::var("PLAESY_EXTERNAL_EFFECTS").is_ok_and(|v| v == "1");
    let decision = decide(
        pin.as_ref(),
        Platform::current(),
        action,
        granted,
        external_effects,
    );
    let audit_action = format!("os:{}", action.as_str());
    let (allowed, reason) = match &decision {
        Ok(()) => (true, "approved"),
        Err(refusal) => (false, refusal.reason()),
    };
    audit_at(root, &audit_action, allowed, reason).map_err(|error| error.to_string())?;
    if let Err(refusal) = decision {
        return Err(format!("refused ({})", refusal.reason()).into());
    }
    let Some(pin) = pin else {
        return Err("refused (no_pin)".into());
    };

    let cancel = CancelFlag::new();
    match perform(
        Path::new(&pin.sandbox_root),
        action,
        relative,
        &content,
        &cancel,
    ) {
        Ok(Done::Read(bytes)) => {
            print!("{}", String::from_utf8_lossy(&bytes));
            Ok(())
        }
        Ok(Done::Wrote(bytes)) => {
            println!(
                "wrote {bytes} bytes sha256={} to {relative}",
                sha256_hex(&content)
            );
            Ok(())
        }
        Ok(Done::Listed(names)) => {
            for name in names {
                println!("{name}");
            }
            Ok(())
        }
        Err(Stopped::Cancelled) => Err("cancelled before the side effect".into()),
        Err(Stopped::Confined(message)) => {
            Err(format!("refused (path_outside_sandbox): {message}").into())
        }
        Err(Stopped::Failed(message)) => Err(message.into()),
    }
}

/// Reads the owner's pin. A missing file means no pin, which refuses every action.
fn read_pin(path: &Path) -> Result<Option<Pin>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => parse_pin(&text).map(Some),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("cannot read pin {}: {error}", path.display())),
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
