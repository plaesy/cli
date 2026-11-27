//! `plaesy env`: the control side of multi-environment orchestration (ADR 0012).
//!
//! An environment is a `plaesy agent serve` node reachable over HTTP, on a VPS or another device.
//! Profiles live in `~/.plaesy/environments.json`, or in the file named by `PLAESY_ENVIRONMENTS`.
//! A profile stores the name of the environment variable that holds the bearer token, never the
//! token itself. The CLI calls only environments the user registered and named on the command line.
//! Endpoints follow the network rule: `https` for any host, `http` only for loopback.

use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::agent_node::API_VERSION;
use super::CliResult;

/// Environment variable that overrides the profile file location.
pub const REGISTRY_ENV: &str = "PLAESY_ENVIRONMENTS";
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_ID_CHARS: usize = 64;

/// Kind of machine an environment runs on. It is a label for humans, not a behavior switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Local,
    Vps,
    Device,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Vps => "vps",
            Self::Device => "device",
        }
    }
}

/// A registered environment profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Environment {
    pub id: String,
    pub kind: Kind,
    pub endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_env: Option<String>,
}

/// `plaesy env`: manage environment profiles and sessions on them.
#[derive(Debug, clap::Args)]
pub struct EnvArgs {
    #[command(subcommand)]
    pub command: EnvAction,
}

#[derive(Debug, clap::Subcommand)]
pub enum EnvAction {
    /// Register an environment: a `plaesy agent serve` node on a VPS or device.
    Add {
        /// Profile name, for example `vps-1`.
        id: String,
        /// Base URL, for example `https://node.example.com` or `http://127.0.0.1:8765`.
        #[arg(long)]
        endpoint: String,
        /// Label for the kind of machine.
        #[arg(long, value_enum, default_value_t = Kind::Device)]
        kind: Kind,
        /// Name of the environment variable that holds the node's bearer token.
        #[arg(long)]
        token_env: Option<String>,
    },
    /// List registered environments.
    Ls,
    /// Remove a profile. The node itself is not changed.
    Rm { id: String },
    /// Check that an environment answers health and speaks the expected API version.
    Doctor { id: String },
    /// List sessions on every environment. Unreachable environments are shown with the reason.
    Sessions,
    /// Register a session on one environment. No harness is started yet.
    Spawn {
        /// Environment profile to use.
        env: String,
        /// Session id, unique on that node.
        #[arg(long)]
        id: String,
        /// Harness name, for example `claude-code`.
        #[arg(long)]
        harness: String,
        /// Worktree path on the node.
        #[arg(long)]
        worktree: String,
    },
}

/// Status and raw body of one node reply.
#[derive(Debug, PartialEq, Eq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// Sessions listed on one environment, or the reason it could not be read.
#[derive(Debug)]
pub struct EnvSessions {
    pub env_id: String,
    pub sessions: Result<Vec<Value>, String>,
}

pub fn run(args: &EnvArgs) -> CliResult {
    let path = registry_path()?;
    let mut envs = load(&path)?;
    match &args.command {
        EnvAction::Add {
            id,
            endpoint,
            kind,
            token_env,
        } => {
            let endpoint = normalize_endpoint(endpoint)?;
            let profile = Environment {
                id: id.clone(),
                kind: *kind,
                endpoint: endpoint.clone(),
                token_env: token_env.clone(),
            };
            add(&mut envs, profile)?;
            save(&path, &envs)?;
            println!("added environment {id} ({endpoint})");
        }
        EnvAction::Ls => print_environments(&envs),
        EnvAction::Rm { id } => {
            remove(&mut envs, id)?;
            save(&path, &envs)?;
            println!("removed profile {id}; the node itself was not changed");
        }
        EnvAction::Doctor { id } => {
            let env = find(&envs, id)?;
            let health = expect_ok(call(env, Verb::Get, "/v1/health", None)?)?;
            let capabilities = expect_ok(call(env, Verb::Get, "/v1/capabilities", None)?)?;
            let api = capabilities["api_version"].as_u64();
            if api != Some(u64::from(API_VERSION)) {
                return Err(format!(
                    "environment {id} speaks API {api:?}, this CLI expects {API_VERSION}"
                )
                .into());
            }
            println!(
                "{id}: {} (API {API_VERSION}, node version {})",
                health["status"].as_str().unwrap_or("unknown"),
                capabilities["version"].as_str().unwrap_or("unknown")
            );
        }
        EnvAction::Sessions => print_sessions(&collect_sessions(&envs)),
        EnvAction::Spawn {
            env,
            id,
            harness,
            worktree,
        } => {
            let target = find(&envs, env)?;
            let request = json!({ "id": id, "harness": harness, "worktree": worktree });
            let (status, body) = register_session(target, &request)?;
            let verb = if status == 201 {
                "registered"
            } else {
                "already registered"
            };
            println!(
                "{verb} session {id} on {env} (state: {}; no harness is started yet)",
                body["state"].as_str().unwrap_or("unknown")
            );
        }
    }
    Ok(())
}

/// Validates an endpoint and returns it without a trailing slash. Rejects user information in the
/// URL, and rejects `http` unless the host is loopback.
pub fn normalize_endpoint(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.chars().any(char::is_whitespace) {
        return Err("endpoint must not contain whitespace".to_owned());
    }
    let (scheme, rest) = if let Some(rest) = trimmed.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = trimmed.strip_prefix("http://") {
        ("http", rest)
    } else {
        return Err("endpoint must start with https:// or http://".to_owned());
    };
    let authority = rest.split('/').next().unwrap_or_default();
    if authority.contains('@') {
        return Err("endpoint must not contain user information".to_owned());
    }
    let host = host_of(authority);
    if host.is_empty() {
        return Err("endpoint has no host".to_owned());
    }
    if scheme == "http" && !is_loopback(host) {
        return Err(
            "http is allowed only for loopback hosts; use https for a remote environment"
                .to_owned(),
        );
    }
    Ok(trimmed.to_owned())
}

fn host_of(authority: &str) -> &str {
    if let Some(bracketed) = authority.strip_prefix('[') {
        return bracketed.split(']').next().unwrap_or_default();
    }
    authority.split(':').next().unwrap_or_default()
}

fn is_loopback(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// Adds a profile. Rejects an invalid id and a duplicate id.
pub fn add(envs: &mut Vec<Environment>, profile: Environment) -> Result<(), String> {
    if !valid_id(&profile.id) {
        return Err(format!(
            "environment id must be 1-{MAX_ID_CHARS} characters: letters, digits, '-', '_' or '.'"
        ));
    }
    if envs.iter().any(|existing| existing.id == profile.id) {
        return Err(format!("environment {} already exists", profile.id));
    }
    envs.push(profile);
    Ok(())
}

/// Removes a profile and returns it.
pub fn remove(envs: &mut Vec<Environment>, id: &str) -> Result<Environment, String> {
    let index = envs
        .iter()
        .position(|env| env.id == id)
        .ok_or_else(|| format!("no environment named {id}"))?;
    Ok(envs.remove(index))
}

/// Finds a profile by id.
pub fn find<'a>(envs: &'a [Environment], id: &str) -> Result<&'a Environment, String> {
    envs.iter()
        .find(|env| env.id == id)
        .ok_or_else(|| format!("no environment named {id}; run `plaesy env ls`"))
}

fn valid_id(id: &str) -> bool {
    let count = id.chars().count();
    (1..=MAX_ID_CHARS).contains(&count)
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Path of the profile file.
pub fn registry_path() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os(REGISTRY_ENV).filter(|value| !value.is_empty()) {
        return Ok(PathBuf::from(path));
    }
    let home = dirs::home_dir().ok_or_else(|| {
        format!("cannot find the home directory; set {REGISTRY_ENV} to a profile file path")
    })?;
    Ok(home.join(".plaesy").join("environments.json"))
}

/// Reads profiles. A missing file means no profiles.
pub fn load(path: &Path) -> Result<Vec<Environment>, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(format!("{}: {error}", path.display())),
    }
}

/// Writes profiles, creating the parent directory when needed.
pub fn save(path: &Path, envs: &[Environment]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| format!("{}: {error}", parent.display()))?;
    }
    let text = serde_json::to_string_pretty(envs).map_err(|error| error.to_string())?;
    std::fs::write(path, format!("{text}\n")).map_err(|error| format!("{}: {error}", path.display()))
}

#[derive(Debug, Clone, Copy)]
pub enum Verb {
    Get,
    Post,
}

/// Sends one request to a node. The bearer token comes from the environment variable named in
/// the profile. A missing variable is an error, and no request is sent without it.
pub fn call(
    env: &Environment,
    verb: Verb,
    path: &str,
    body: Option<&Value>,
) -> Result<Reply, String> {
    let auth = match &env.token_env {
        Some(name) => {
            let token = std::env::var(name)
                .ok()
                .filter(|value| !value.is_empty())
                .ok_or_else(|| format!("environment variable {name} is not set or empty"))?;
            Some(format!("Bearer {token}"))
        }
        None => None,
    };
    let config = ureq::config::Config::builder()
        .http_status_as_error(false)
        .timeout_global(Some(REQUEST_TIMEOUT))
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let url = format!("{}{path}", env.endpoint);
    let outcome = match verb {
        Verb::Get => {
            let mut builder = agent.get(&url);
            if let Some(value) = &auth {
                builder = builder.header("Authorization", value.as_str());
            }
            builder.call()
        }
        Verb::Post => {
            let text = body.map(Value::to_string).unwrap_or_default();
            let mut builder = agent.post(&url).header("Content-Type", "application/json");
            if let Some(value) = &auth {
                builder = builder.header("Authorization", value.as_str());
            }
            builder.send(text.as_bytes())
        }
    };
    let mut response = outcome.map_err(|error| error.to_string())?;
    let status = response.status().as_u16();
    let mut text = String::new();
    response
        .body_mut()
        .as_reader()
        .read_to_string(&mut text)
        .map_err(|error| error.to_string())?;
    Ok(Reply { status, body: text })
}

fn expect_ok(reply: Reply) -> Result<Value, String> {
    if reply.status != 200 {
        return Err(format!("HTTP {}: {}", reply.status, reply.body));
    }
    serde_json::from_str(&reply.body).map_err(|error| error.to_string())
}

/// Registers a session on a node. Returns the status (201 new, 200 retry) and the record.
pub fn register_session(env: &Environment, request: &Value) -> Result<(u16, Value), String> {
    let reply = call(env, Verb::Post, "/v1/sessions", Some(request))?;
    match reply.status {
        200 | 201 => {
            let record = serde_json::from_str(&reply.body).map_err(|error| error.to_string())?;
            Ok((reply.status, record))
        }
        status => Err(format!("HTTP {status}: {}", reply.body)),
    }
}

/// Lists sessions on every environment. An unreachable environment keeps its entry, with the
/// reason, so the output never hides a node that failed.
pub fn collect_sessions(envs: &[Environment]) -> Vec<EnvSessions> {
    envs.iter()
        .map(|env| {
            let sessions = call(env, Verb::Get, "/v1/sessions", None)
                .and_then(expect_ok)
                .and_then(|body| match body["sessions"].as_array() {
                    Some(list) => Ok(list.clone()),
                    None => Err("reply has no sessions list".to_owned()),
                });
            EnvSessions {
                env_id: env.id.clone(),
                sessions,
            }
        })
        .collect()
}

fn print_environments(envs: &[Environment]) {
    if envs.is_empty() {
        println!("no environments registered; add one with `plaesy env add`");
        return;
    }
    for env in envs {
        println!(
            "{}\t{}\t{}\ttoken_env={}",
            env.id,
            env.kind.label(),
            env.endpoint,
            env.token_env.as_deref().unwrap_or("-")
        );
    }
}

fn print_sessions(rows: &[EnvSessions]) {
    for row in rows {
        match &row.sessions {
            Ok(list) if list.is_empty() => println!("{}\t(no sessions)", row.env_id),
            Ok(list) => {
                for session in list {
                    println!(
                        "{}\t{}\t{}\t{}\t{}",
                        row.env_id,
                        session["id"].as_str().unwrap_or("?"),
                        session["harness"].as_str().unwrap_or("?"),
                        session["state"].as_str().unwrap_or("?"),
                        session["worktree"].as_str().unwrap_or("?"),
                    );
                }
            }
            Err(reason) => println!("{}\tUNREACHABLE\t{reason}", row.env_id),
        }
    }
}

#[cfg(test)]
#[path = "agent_env_test.rs"]
mod agent_env_test;
