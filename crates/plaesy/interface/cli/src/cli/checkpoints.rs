//! `plaesy checkpoints`: shows and clears the chat checkpoints of a workspace. Checkpoints are what
//! `/undo` restores; this command only lists them and deletes them. Workspace files are never changed.

use std::path::PathBuf;

use super::chat_checkpoint::Shadow;
use super::chat_settings::SettingsStore;
use super::CliResult;

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub action: Action,
}

#[derive(Debug, clap::Subcommand)]
pub enum Action {
    /// List the chat sessions of the workspace and how many checkpoints each keeps
    Status(Target),
    /// Delete checkpoints: one session with --session, or every session of the workspace
    Clear {
        #[command(flatten)]
        target: Target,
        /// Only this session's checkpoints; without it every session is cleared
        #[arg(long)]
        session: Option<String>,
    },
}

#[derive(Debug, clap::Args)]
pub struct Target {
    /// Workspace whose checkpoints to use (default: the current folder)
    #[arg(long)]
    pub workspace: Option<PathBuf>,
}

/// Runs the chosen action against the shadow store under the Plaesy data folder.
///
/// # Errors
///
/// The data folder cannot be found, the workspace cannot be read, or git fails.
pub fn run(args: &Args) -> CliResult {
    let data = SettingsStore::default_dir().ok_or("folder data Plaesy tidak ditemukan")?;
    let shadow = Shadow::open(&data)?;
    match &args.action {
        Action::Status(target) => {
            let workspace = workspace_of(target)?;
            let sessions = shadow.sessions(&workspace)?;
            if sessions.is_empty() {
                println!("tidak ada checkpoint untuk {}", workspace.display());
            }
            for (name, count) in sessions {
                println!("{name}\t{count} checkpoint");
            }
        }
        Action::Clear { target, session } => {
            let workspace = workspace_of(target)?;
            let removed = shadow.clear(&workspace, session.as_deref())?;
            println!("{removed} sesi dihapus");
        }
    }
    Ok(())
}

fn workspace_of(target: &Target) -> Result<PathBuf, Box<dyn std::error::Error>> {
    match &target.workspace {
        Some(path) => Ok(path.clone()),
        None => Ok(std::env::current_dir()?),
    }
}
