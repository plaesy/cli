//! Memory import from Hermes: `plaesy history memory` reads Hermes' `MEMORY.md` and `USER.md` and lists
//! their entries. With `--write` each new entry becomes a note through the same `remember` path the memory
//! tools use. Nothing is written by default. Sources are only read. Redaction is best effort, as for chats.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::import_sessions::redact;
use super::CliResult;

/// Hermes separates entries with a line that holds only `§`.
const SEPARATOR: &str = "\n§\n";

/// One entry from a Hermes memory file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `memory` for `MEMORY.md`, `user` for `USER.md`.
    pub kind: &'static str,
    pub text: String,
}

impl Entry {
    /// The note title: the first line, cut to a readable length.
    #[must_use]
    pub fn title(&self) -> String {
        let line = self.text.lines().next().unwrap_or("").trim();
        let cut: String = line.chars().take(70).collect();
        if line.chars().count() > 70 {
            format!("{cut}…")
        } else {
            cut
        }
    }

    /// Short, stable key for this entry, so a rerun can tell that it was imported before.
    #[must_use]
    pub fn key(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.text.hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }
}

/// Splits a Hermes memory file into entries. Empty entries are dropped.
#[must_use]
pub fn parse(kind: &'static str, text: &str) -> Vec<Entry> {
    text.replace("\r\n", "\n")
        .split(SEPARATOR)
        .map(|part| part.trim().trim_start_matches('§').trim())
        .filter(|part| !part.is_empty())
        .map(|part| Entry {
            kind,
            text: redact(part),
        })
        .collect()
}

/// Entries from both Hermes files under `home`, in file order. A missing file contributes nothing.
#[must_use]
pub fn read_hermes(home: &Path) -> Vec<Entry> {
    let mut out = Vec::new();
    for (name, kind) in [("MEMORY.md", "memory"), ("USER.md", "user")] {
        if let Ok(text) = fs::read_to_string(home.join(name)) {
            out.extend(parse(kind, &text));
        }
    }
    out
}

/// Where Hermes keeps its memory for this profile: `<hermes home>/memories`. The Hermes home is taken from
/// `HERMES_HOME`, or the default location used on Windows and Unix.
#[must_use]
pub fn hermes_memory_dir() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("HERMES_HOME").filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(home).join("memories"));
    }
    let base = dirs::data_local_dir().or_else(dirs::home_dir)?;
    Some(base.join("hermes").join("memories"))
}

/// Writes one entry as a new note in `inbox`, through `plaesy memory remember`. Returns the command's
/// output. An existing note with the same title is never overwritten by `remember`.
///
/// # Errors
///
/// `plaesy` cannot be run, or `remember` reports a failure.
pub fn write_entry(entry: &Entry) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let title = format!("Hermes {} {}", entry.kind, entry.key());
    let output = Command::new(exe)
        .args([
            "memory", "remember", "--folder", "inbox", "--tier", "semantic",
        ])
        .arg(&title)
        .arg(format!(
            "Sumber: memori Hermes ({}).\n\n{}",
            entry.kind, entry.text
        ))
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

/// Lists the entries, or writes the ones that are not already imported. Returns how many were written.
///
/// # Errors
///
/// The Hermes folder is not found, or a note cannot be written.
pub fn run_import(home: &Path, write: bool) -> Result<usize, String> {
    let entries = read_hermes(home);
    if entries.is_empty() {
        println!("tidak ada memori Hermes di {}", home.display());
        return Ok(0);
    }
    let mut written = 0;
    for entry in &entries {
        if !write {
            println!("{}\t{}\t{}", entry.kind, entry.key(), entry.title());
            continue;
        }
        match write_entry(entry) {
            Ok(note) => {
                written += 1;
                println!("ditulis\t{}\t{}\t{}", entry.kind, entry.key(), note);
            }
            Err(reason) => println!("gagal\t{}\t{}", entry.key(), reason),
        }
    }
    if !write {
        println!(
            "{} entri. Jalankan dengan --write untuk menulis ke memori.",
            entries.len()
        );
    }
    Ok(written)
}

/// Entry point for `plaesy history memory`.
///
/// # Errors
///
/// The Hermes memory folder cannot be found, or writing fails.
pub fn run(write: bool) -> CliResult {
    let home = hermes_memory_dir().ok_or("folder Hermes tidak ditemukan")?;
    run_import(&home, write)?;
    Ok(())
}

#[cfg(test)]
#[path = "import_memory_test.rs"]
mod import_memory_test;
