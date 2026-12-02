//! `plaesy work`: integrasi manajemen kerja eksternal (ClickUp, Jira, OpenProject) secara manual.
//!
//! Konfigurasi dibaca dari berkas TOML (default `<.plaesy>/work.toml`). Token dibaca dari
//! variabel environment yang namanya tertulis di konfigurasi, tidak pernah dari berkas.
//! Tautan tugas disimpan di `<.plaesy>/work-links.json`. Tanpa `enabled = true` tidak ada
//! permintaan jaringan sama sekali. Lihat `docs/commands/work.md`.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use plaesy_adapter_http_client::UreqClient;
use plaesy_adapter_work_management::{Link, LinkSet, PlaesyStatus, WorkAdapter, WorkConfig};

use super::CliResult;
use crate::tasks::{find_task, location::Location, Status};

/// Berkas konfigurasi default di dalam folder `.plaesy` proyek.
const DEFAULT_CONFIG: &str = "work.toml";
/// Berkas tautan default di dalam folder `.plaesy` proyek.
const DEFAULT_LINKS: &str = "work-links.json";

#[derive(Debug, clap::Args)]
pub struct Args {
    #[command(subcommand)]
    pub command: WorkCommand,
}

#[derive(Debug, clap::Subcommand)]
pub enum WorkCommand {
    /// Read the items of the configured container (one page, at most 100 items)
    List {
        /// Config file (TOML); defaults to `.plaesy/work.toml`
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Link one task to one external item; a task has at most one link
    Link {
        /// Task folder name
        task: String,
        /// ClickUp task ID, Jira issue key, or OpenProject work package ID
        external_id: String,
        /// Link file; defaults to `.plaesy/work-links.json`
        #[arg(long)]
        links: Option<PathBuf>,
    },
    /// Remove the link of one task
    Unlink {
        /// Task folder name
        task: String,
        /// Link file; defaults to `.plaesy/work-links.json`
        #[arg(long)]
        links: Option<PathBuf>,
    },
    /// Push the status of a linked task to the provider, through the configured status map
    Push {
        /// Task folder name
        task: String,
        /// Status to push: backlog, doing, review, or done. Defaults to the task's folder status
        #[arg(long)]
        status: Option<String>,
        /// Config file (TOML); defaults to `.plaesy/work.toml`
        #[arg(long)]
        config: Option<PathBuf>,
        /// Link file; defaults to `.plaesy/work-links.json`
        #[arg(long)]
        links: Option<PathBuf>,
    },
}

pub fn run(args: &Args) -> CliResult {
    let location = super::common::tasks_location()?;
    let dir = &location.plaesy_dir;
    match &args.command {
        WorkCommand::List { config } => list(&resolve(config, dir, DEFAULT_CONFIG)),
        WorkCommand::Link {
            task,
            external_id,
            links,
        } => link(
            &location,
            task,
            external_id,
            &resolve(links, dir, DEFAULT_LINKS),
        ),
        WorkCommand::Unlink { task, links } => {
            unlink(&location, task, &resolve(links, dir, DEFAULT_LINKS))
        }
        WorkCommand::Push {
            task,
            status,
            config,
            links,
        } => push(
            &location,
            task,
            status.as_deref(),
            &resolve(config, dir, DEFAULT_CONFIG),
            &resolve(links, dir, DEFAULT_LINKS),
        ),
    }
}

fn resolve(arg: &Option<PathBuf>, dir: &Path, default: &str) -> PathBuf {
    arg.clone().unwrap_or_else(|| dir.join(default))
}

fn list(config_path: &Path) -> CliResult {
    let config = load_config(config_path)?;
    let token = token_from_env(&config)?;
    let http = UreqClient;
    let adapter = WorkAdapter::new(&config, &http, &token)?;
    for item in adapter.list()? {
        let plaesy = item.plaesy_status.map_or("-", |status| status.as_str());
        println!(
            "{}\t{}\t{}\t{}",
            item.external_id, item.status_label, plaesy, item.title
        );
    }
    Ok(())
}

fn link(location: &Location, task: &str, external_id: &str, links_path: &Path) -> CliResult {
    require_task(location, task)?;
    let existing = load_links(links_path)?;
    let mut kept: Vec<Link> = existing
        .links()
        .iter()
        .filter(|link| link.plaesy_task_id != task)
        .cloned()
        .collect();
    kept.push(Link {
        plaesy_task_id: task.to_owned(),
        external_id: external_id.to_owned(),
    });
    save_links(links_path, &LinkSet::new(kept)?)?;
    println!("tugas {task} ditautkan ke {external_id}");
    Ok(())
}

fn unlink(location: &Location, task: &str, links_path: &Path) -> CliResult {
    require_task(location, task)?;
    let existing = load_links(links_path)?;
    let before = existing.links().len();
    let kept: Vec<Link> = existing
        .links()
        .iter()
        .filter(|link| link.plaesy_task_id != task)
        .cloned()
        .collect();
    if kept.len() == before {
        return Err(format!("tugas {task} belum punya tautan").into());
    }
    save_links(links_path, &LinkSet::new(kept)?)?;
    println!("tautan tugas {task} dihapus");
    Ok(())
}

fn push(
    location: &Location,
    task: &str,
    status: Option<&str>,
    config_path: &Path,
    links_path: &Path,
) -> CliResult {
    let folder = require_task(location, task)?;
    let target = match status {
        Some(text) => PlaesyStatus::parse(text).ok_or_else(|| {
            format!("status `{text}` tidak dikenal; pilih backlog, doing, review, atau done")
        })?,
        None => PlaesyStatus::parse(folder.as_str()).ok_or_else(|| {
            format!(
                "tugas ada di `{}`, yang belum punya pemetaan status; sebutkan --status",
                folder.as_str()
            )
        })?,
    };
    let config = load_config(config_path)?;
    let token = token_from_env(&config)?;
    let links = load_links(links_path)?;
    let http = UreqClient;
    let adapter = WorkAdapter::new(&config, &http, &token)?;
    adapter.push_status(&links, task, target)?;
    println!("status tugas {task} dikirim sebagai {}", target.as_str());
    Ok(())
}

/// Folder status tugas. Galat bila tugas tidak ada di `.plaesy/tasks`.
fn require_task(location: &Location, task: &str) -> Result<Status, String> {
    find_task(&location.tasks_dir, task)
        .map(|(status, _)| status)
        .ok_or_else(|| {
            format!(
                "tugas `{task}` tidak ditemukan di {}",
                location.tasks_dir.display()
            )
        })
}

fn load_config(path: &Path) -> Result<WorkConfig, String> {
    let text =
        fs::read_to_string(path).map_err(|error| format!("baca {}: {error}", path.display()))?;
    toml::from_str(&text)
        .map_err(|error| format!("konfigurasi {} tidak valid: {error}", path.display()))
}

/// Nilai token dari environment. Pesan galat hanya menyebut nama variabelnya.
fn token_from_env(config: &WorkConfig) -> Result<String, String> {
    match std::env::var(&config.token_env) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(format!(
            "token tidak ada: atur variabel environment `{}`",
            config.token_env
        )),
    }
}

fn load_links(path: &Path) -> Result<LinkSet, String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|error| format!("tautan {} tidak valid: {error}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(LinkSet::default()),
        Err(error) => Err(format!("baca {}: {error}", path.display())),
    }
}

fn save_links(path: &Path, links: &LinkSet) -> CliResult {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string_pretty(links)?;
    fs::write(path, format!("{text}\n"))?;
    Ok(())
}
