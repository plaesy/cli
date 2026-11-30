//! Deterministic, local checks for agent and harness configuration.
use super::CliResult;
use clap::{Args as ClapArgs, Subcommand};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, ClapArgs)]
pub struct SecurityArgs {
    #[command(subcommand)]
    pub command: Option<SecurityCommand>,
}

#[derive(Debug, Subcommand)]
pub enum SecurityCommand {
    /// Scan agent and harness configuration under a project root
    Scan {
        /// Project root (defaults to the current directory)
        #[arg(long)]
        root: Option<PathBuf>,
        /// Emit JSON findings
        #[arg(long)]
        json: bool,
    },
}

#[derive(Debug, Serialize)]
struct Finding {
    severity: &'static str,
    rule_id: &'static str,
    path: String,
    line: usize,
    message: &'static str,
}

pub fn run(args: &SecurityArgs) -> CliResult {
    let Some(SecurityCommand::Scan { root, json }) = &args.command else {
        return super::print_group_help("security");
    };
    let root = root.clone().unwrap_or(std::env::current_dir()?);
    let mut files = Vec::new();
    for name in [
        "AGENTS.md",
        "CLAUDE.md",
        "GEMINI.md",
        ".cursorrules",
        " .mcp.json",
        "mcp.json",
    ] {
        let name = name.trim();
        let path = root.join(name);
        if path.is_file() {
            files.push(path);
        }
    }
    for dir in [
        ".claude",
        ".cursor",
        ".codex",
        ".opencode",
        "agents",
        ".agents",
        "skills",
        ".claude/agents",
        ".claude/skills",
    ] {
        collect(&root, &root.join(dir), &mut files, 5)?;
    }
    files.sort();
    files.dedup();
    let mut findings = Vec::new();
    for file in files {
        let Ok(rel) = file.strip_prefix(&root) else {
            continue;
        };
        let display = rel.to_string_lossy().replace('\\', "/");
        let text = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let ext = file.extension().and_then(|x| x.to_str()).unwrap_or("");
        if (ext == "json" || ext == "jsonc")
            && serde_json::from_str::<serde_json::Value>(&text).is_err()
        {
            findings.push(Finding {
                severity: "high",
                rule_id: "CFG001",
                path: display.clone(),
                line: 1,
                message: "malformed JSON configuration",
            });
        }
        if ext == "toml" && toml::from_str::<toml::Value>(&text).is_err() {
            findings.push(Finding {
                severity: "high",
                rule_id: "CFG001",
                path: display.clone(),
                line: 1,
                message: "malformed TOML configuration",
            });
        }
        for (idx, line) in text.lines().enumerate() {
            let lower = line.to_ascii_lowercase();
            if secret_like(line) {
                findings.push(Finding {
                    severity: "critical",
                    rule_id: "SEC001",
                    path: display.clone(),
                    line: idx + 1,
                    message: "secret-like value detected; value redacted",
                });
            }
            if lower.contains("allow")
                && (line.contains("\"*\"")
                    || lower.contains("allowall")
                    || lower.contains("dangerouslyskippermissions"))
            {
                findings.push(Finding {
                    severity: "high",
                    rule_id: "PERM001",
                    path: display.clone(),
                    line: idx + 1,
                    message: "overly broad agent permission detected",
                });
            }
            if lower.contains("hooks")
                && (lower.contains("sh -c")
                    || lower.contains("bash -c")
                    || lower.contains("eval ")
                    || lower.contains("curl ") && lower.contains("|"))
            {
                findings.push(Finding {
                    severity: "high",
                    rule_id: "HOOK001",
                    path: display.clone(),
                    line: idx + 1,
                    message: "hook contains shell execution or pipeline hazard",
                });
            }
            if (lower.contains("command") || lower.contains("args"))
                && (lower.contains("npx")
                    || lower.contains("uvx")
                    || lower.contains("curl")
                    || lower.contains("http://"))
            {
                findings.push(Finding {
                    severity: "medium",
                    rule_id: "MCP001",
                    path: display.clone(),
                    line: idx + 1,
                    message: "MCP launch uses a mutable package or insecure remote pattern",
                });
            }
            if lower.contains("http://") && (lower.contains("mcp") || lower.contains("server")) {
                findings.push(Finding {
                    severity: "high",
                    rule_id: "MCP002",
                    path: display.clone(),
                    line: idx + 1,
                    message: "MCP/server endpoint uses plaintext HTTP",
                });
            }
        }
    }
    findings.sort_by(|a, b| (&a.path, a.line, a.rule_id).cmp(&(&b.path, b.line, b.rule_id)));
    if *json {
        println!("{}", serde_json::to_string_pretty(&findings)?);
    } else if findings.is_empty() {
        println!("No agent configuration findings.");
    } else {
        for f in &findings {
            println!(
                "{} {} {}:{}: {}",
                f.severity.to_uppercase(),
                f.rule_id,
                f.path,
                f.line,
                f.message
            );
        }
    }
    if findings
        .iter()
        .any(|f| f.severity == "critical" || f.severity == "high")
    {
        return Err("security policy violations found".into());
    }
    Ok(())
}

fn secret_like(line: &str) -> bool {
    let l = line.to_ascii_lowercase();
    let has_assignment = l.contains('=') || l.contains(':') || l.contains('"');
    [
        "sk-",
        "ghp_",
        "github_pat_",
        "gho_",
        "akia",
        "-----begin private key-----",
    ]
    .iter()
    .any(|marker| l.contains(marker))
        || has_assignment
            && ["api_key", "apikey", "secret", "password", "token"]
                .iter()
                .any(|marker| l.contains(marker))
            && line
                .split(['=', ':', '"'])
                .any(|value| value.trim().len() >= 20)
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<PathBuf>, depth: usize) -> CliResult {
    if depth == 0 || !dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            continue;
        }
        if ty.is_dir() {
            collect(root, &entry.path(), out, depth - 1)?;
        } else if ty.is_file() {
            let p = entry.path();
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("");
            if ["md", "json", "jsonc", "toml", "yaml", "yml"].contains(&ext) {
                out.push(p);
            }
        }
    }
    let _ = root;
    Ok(())
}

#[cfg(test)]
#[path = "security_test.rs"]
mod security_test;
