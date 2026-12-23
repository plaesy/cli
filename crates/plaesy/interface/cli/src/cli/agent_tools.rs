//! Read-only tools for the chat agent, confined to one workspace folder.
//!
//! Every path the model names is resolved against the workspace root and must stay inside it.
//! Absolute paths, `..`, and symlinks that point outside are refused before any file is read.

use std::fs;
use std::io::{self, BufRead, BufReader, Read};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use plaesy_loop::delegate::tool_turn::ToolSpec;
use serde_json::{json, Value};

use super::chat_settings::{key_env, PROVIDERS};

/// Largest file slice returned to the model. Longer files are cut and say so.
pub const MAX_READ_BYTES: usize = 16 * 1024;
/// Most directory entries returned in one listing.
pub const MAX_LIST_ENTRIES: usize = 200;
/// Largest file `write_file` will write.
pub const MAX_WRITE_BYTES: usize = 64 * 1024;
/// Longest command text the terminal tool accepts.
pub const MAX_COMMAND_CHARS: usize = 2000;
/// Most terminal output kept for the model. Longer output is cut and says so.
pub const MAX_TERMINAL_OUTPUT_BYTES: usize = 16 * 1024;
/// Maximum response bytes returned by the opt-in web fetch tool.
pub const MAX_WEB_FETCH_BYTES: usize = 16 * 1024;
const DEFAULT_TIMEOUT_SECS: u64 = 60;
const MAX_TIMEOUT_SECS: u64 = 300;

/// Most items in one plan or queue. Longer lists are refused so the model keeps them short.
pub const MAX_CHECKLIST_ITEMS: usize = 20;
/// Longest text of one plan or queue item, in characters.
pub const MAX_ITEM_CHARS: usize = 200;
/// Status an item of a plan or queue may have.
pub const CHECKLIST_STATUSES: [&str; 3] = ["pending", "in_progress", "done"];

/// Checks the `items` of an `update_plan` or `update_queue` call and returns them trimmed. A bad
/// item fails the whole call, so the client never shows a half-valid list.
///
/// # Errors
///
/// The list is missing, empty, longer than [`MAX_CHECKLIST_ITEMS`], or an item has no text, text
/// longer than [`MAX_ITEM_CHARS`], or a status outside [`CHECKLIST_STATUSES`].
pub fn checklist(input: &Value) -> Result<Vec<Value>, String> {
    let items = input
        .get("items")
        .and_then(Value::as_array)
        .ok_or("items harus berupa daftar")?;
    if items.is_empty() || items.len() > MAX_CHECKLIST_ITEMS {
        return Err(format!(
            "items harus berisi 1 sampai {MAX_CHECKLIST_ITEMS} entri"
        ));
    }
    items
        .iter()
        .map(|item| {
            let text = item
                .get("text")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|text| !text.is_empty() && text.chars().count() <= MAX_ITEM_CHARS)
                .ok_or("text tiap item harus 1 sampai 200 karakter")?;
            let status = item
                .get("status")
                .and_then(Value::as_str)
                .filter(|status| CHECKLIST_STATUSES.contains(status))
                .ok_or("status harus pending, in_progress, atau done")?;
            Ok(json!({ "text": text, "status": status }))
        })
        .collect()
}

/// Schema input bersama untuk `update_plan` dan `update_queue`.
fn checklist_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "items": {
                "type": "array",
                "description": "Seluruh daftar, 1 sampai 20 entri",
                "items": {
                    "type": "object",
                    "properties": {
                        "text": { "type": "string", "description": "Isi langkah, maksimal 200 karakter" },
                        "status": { "type": "string", "enum": ["pending", "in_progress", "done"] }
                    },
                    "required": ["text", "status"]
                }
            }
        },
        "required": ["items"]
    })
}

/// Isi file sebelum sebuah tulisan: path relatif dan byte lama (`None` bila file belum ada).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub relative: String,
    pub previous: Option<Vec<u8>>,
}

/// The tools the agent may call. `read_file` and `list_dir` only read. `write_file` changes a file and
/// needs the user's approval.
#[must_use]
pub fn tool_specs() -> Vec<ToolSpec> {
    tool_specs_with_web(false)
}

/// Returns agent tools, optionally adding the networked `web_fetch` tool.
#[must_use]
pub fn tool_specs_with_web(web: bool) -> Vec<ToolSpec> {
    let mut specs = vec![
        ToolSpec {
            name: "read_file".to_owned(),
            description: "Baca isi file teks di folder kerja. Path relatif terhadap folder kerja."
                .to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Path file relatif" } },
                "required": ["path"]
            }),
            requires_approval: false,
        },
        ToolSpec {
            name: "list_dir".to_owned(),
            description: "Daftar isi sebuah folder di folder kerja. Folder diakhiri '/'.".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "Path folder relatif; kosong berarti folder kerja" } }
            }),
            requires_approval: false,
        },
        ToolSpec {
            name: "update_plan".to_owned(),
            description: "Catat atau perbarui rencana langkah untuk tugas bertahap. Kirim seluruh daftar \
setiap kali berubah. Tidak butuh persetujuan."
                .to_owned(),
            input_schema: checklist_schema(),
            requires_approval: false,
        },
        ToolSpec {
            name: "update_queue".to_owned(),
            description: "Catat pekerjaan yang masih tersisa dan yang sudah selesai. Kirim seluruh daftar \
setiap kali berubah. Tidak butuh persetujuan."
                .to_owned(),
            input_schema: checklist_schema(),
            requires_approval: false,
        },
        ToolSpec {
            name: "write_file".to_owned(),
            description: "Tulis teks ke file di folder kerja (membuat atau menimpa). Butuh persetujuan pengguna."
                .to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path file relatif" },
                    "content": { "type": "string", "description": "Isi file lengkap" }
                },
                "required": ["path", "content"]
            }),
            requires_approval: true,
        },
        ToolSpec {
            name: "terminal".to_owned(),
            description: "Jalankan satu perintah shell di folder kerja. Mengembalikan kode keluar dan keluaran. \
Butuh persetujuan pengguna. Perintah tidak dikurung di folder kerja, jadi hanya usulkan perintah yang relevan."
                .to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": {
                    "command": { "type": "string", "description": "Perintah lengkap untuk shell" },
                    "timeout_secs": { "type": "integer", "description": "Batas waktu 1 sampai 300 detik; default 60" }
                },
                "required": ["command"]
            }),
            requires_approval: true,
        },
    ];
    if web {
        specs.push(ToolSpec {
            name: "web_fetch".to_owned(),
            description: "Baca URL HTTPS (atau HTTP loopback) tanpa mengikuti redirect. Hanya aktif bila sesi mengizinkan web.".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": { "url": { "type": "string", "description": "URL HTTPS atau HTTP loopback" } },
                "required": ["url"]
            }),
            requires_approval: false,
        });
        specs.push(ToolSpec {
            name: "web_search".to_owned(),
            description: "Cari web melalui Plaesy Reach yang sudah dikonfigurasi. Hanya aktif bila sesi mengizinkan web.".to_owned(),
            input_schema: json!({
                "type": "object",
                "properties": { "query": { "type": "string", "description": "Pertanyaan pencarian" } },
                "required": ["query"]
            }),
            requires_approval: false,
        });
    }
    specs
}

/// A short, human-readable summary of a call, shown to the user before approval.
#[must_use]
pub fn approval_summary(name: &str, input: &Value) -> String {
    match name {
        "write_file" => format!(
            "Tulis file {} ({} byte)",
            input["path"].as_str().unwrap_or("?"),
            input["content"].as_str().map_or(0, str::len)
        ),
        "terminal" => format!(
            "Jalankan perintah: {}",
            input["command"].as_str().unwrap_or("?")
        ),
        other => format!("Jalankan {other}"),
    }
}

/// A workspace root that tools cannot leave.
#[derive(Debug, Clone)]
pub struct Sandbox {
    root: PathBuf,
    web: bool,
}

impl Sandbox {
    /// Opens `root`, which must exist.
    ///
    /// # Errors
    ///
    /// The folder is missing or cannot be resolved.
    pub fn new(root: &Path) -> io::Result<Self> {
        Ok(Self {
            root: fs::canonicalize(root)?,
            web: false,
        })
    }

    /// Enables the explicitly opt-in networked `web_fetch` tool.
    #[must_use]
    pub fn with_web(mut self, web: bool) -> Self {
        self.web = web;
        self
    }

    #[must_use]
    pub fn web_enabled(&self) -> bool {
        self.web
    }

    /// The resolved workspace root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Runs one tool call. The error text is returned to the model as a tool error.
    ///
    /// # Errors
    ///
    /// Unknown tool, bad input, a path outside the workspace, or an unreadable target.
    pub fn run(&self, name: &str, input: &Value) -> Result<String, String> {
        match name {
            "read_file" => {
                let path = required_path(input)?;
                self.read_file(&path)
            }
            "list_dir" => {
                let path = input["path"].as_str().unwrap_or("").to_owned();
                self.list_dir(&path)
            }
            "write_file" => {
                let path = required_path(input)?;
                let content = input["content"]
                    .as_str()
                    .ok_or_else(|| "argumen 'content' wajib berupa teks".to_owned())?;
                self.write_file(&path, content)
            }
            "terminal" => self.run_terminal(input, &mut |_| {}),
            "web_fetch" if !self.web => Err("web tidak diaktifkan untuk sesi ini".to_owned()),
            "web_fetch" => web_fetch(
                input
                    .get("url")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "argumen 'url' wajib berupa teks".to_owned())?,
            ),
            "web_search" if !self.web => Err("web tidak diaktifkan untuk sesi ini".to_owned()),
            "web_search" => web_search(
                input
                    .get("query")
                    .and_then(Value::as_str)
                    .ok_or_else(|| "argumen 'query' wajib berupa teks".to_owned())?,
                &self.root,
            ),
            other => Err(format!("tool {other:?} tidak dikenal")),
        }
    }

    /// Reads what a `write_file` call is about to replace, before it runs. The path must pass the same
    /// checks as the write. A file that does not exist yet has no previous bytes.
    ///
    /// # Errors
    ///
    /// The path is missing, leaves the workspace, or the file cannot be read.
    pub fn snapshot(&self, input: &Value) -> Result<Snapshot, String> {
        let relative = required_path(input)?;
        let path = self.resolve_for_write(&relative)?;
        let previous = match fs::read(&path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => None,
            Err(error) => return Err(format!("{relative}: {error}")),
        };
        Ok(Snapshot { relative, previous })
    }

    /// Puts a file back as it was in `snapshot`: the old bytes, or removes the file if it did not
    /// exist before the change.
    ///
    /// # Errors
    ///
    /// The path leaves the workspace, or the file cannot be written or removed.
    pub fn restore(&self, snapshot: &Snapshot) -> Result<(), String> {
        let path = self.resolve_for_write(&snapshot.relative)?;
        match &snapshot.previous {
            Some(bytes) => {
                fs::write(&path, bytes).map_err(|error| format!("{}: {error}", snapshot.relative))
            }
            None => match fs::remove_file(&path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(format!("{}: {error}", snapshot.relative)),
            },
        }
    }

    /// Runs one shell command in the workspace folder. Each output line is passed to `on_line` as it
    /// arrives. The result is the exit code and the kept output. Provider API keys are not passed on.
    ///
    /// Callers must have the user's approval first. The command is not confined to the workspace.
    ///
    /// # Errors
    ///
    /// Missing or overlong command, a command that cannot start, or a timeout (the process is killed).
    pub fn run_terminal(
        &self,
        input: &Value,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<String, String> {
        let command = input["command"]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .ok_or_else(|| "argumen 'command' wajib berupa teks".to_owned())?;
        if command.chars().count() > MAX_COMMAND_CHARS {
            return Err(format!(
                "perintah terlalu panjang (maks {MAX_COMMAND_CHARS} karakter)"
            ));
        }
        let timeout = Duration::from_secs(
            input["timeout_secs"]
                .as_u64()
                .unwrap_or(DEFAULT_TIMEOUT_SECS)
                .clamp(1, MAX_TIMEOUT_SECS),
        );

        let mut process = shell_command(command);
        process
            .current_dir(&self.root)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for provider in PROVIDERS {
            if let Some(name) = key_env(provider) {
                process.env_remove(name);
            }
        }
        let mut child = process
            .spawn()
            .map_err(|_| "perintah tidak bisa dijalankan".to_owned())?;

        let (lines_tx, lines_rx) = mpsc::channel::<String>();
        if let Some(stdout) = child.stdout.take() {
            spawn_line_reader(stdout, lines_tx.clone());
        }
        if let Some(stderr) = child.stderr.take() {
            spawn_line_reader(stderr, lines_tx.clone());
        }
        drop(lines_tx);

        let deadline = Instant::now() + timeout;
        let mut kept = String::new();
        let mut truncated = false;
        loop {
            let now = Instant::now();
            if now >= deadline {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "perintah melewati batas waktu {} detik",
                    timeout.as_secs()
                ));
            }
            match lines_rx.recv_timeout((deadline - now).min(Duration::from_millis(100))) {
                Ok(line) => {
                    on_line(&line);
                    if kept.len() < MAX_TERMINAL_OUTPUT_BYTES {
                        kept.push_str(&line);
                        kept.push('\n');
                    } else {
                        truncated = true;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        let status = child
            .wait()
            .map_err(|_| "perintah tidak bisa dipantau".to_owned())?;
        let code = status
            .code()
            .map_or_else(|| "tanpa kode".to_owned(), |c| c.to_string());
        let mut out = format!("exit {code}\n{kept}");
        if truncated {
            out.push_str(&format!(
                "[terpotong: keluaran melebihi {MAX_TERMINAL_OUTPUT_BYTES} byte]\n"
            ));
        }
        Ok(out)
    }

    /// Writes a text file inside the workspace, creating or replacing it. The parent folder must
    /// already exist inside the workspace.
    fn write_file(&self, relative: &str, content: &str) -> Result<String, String> {
        if content.len() > MAX_WRITE_BYTES {
            return Err(format!(
                "isi file terlalu besar (maks {MAX_WRITE_BYTES} byte)"
            ));
        }
        let target = self.resolve_for_write(relative)?;
        if target.is_dir() {
            return Err("path ini folder; tidak bisa ditulis sebagai file".to_owned());
        }
        fs::write(&target, content)
            .map_err(|e| format!("tidak bisa menulis file: {}", kind_text(&e)))?;
        Ok(format!("ditulis {} byte ke {relative}", content.len()))
    }

    fn read_file(&self, relative: &str) -> Result<String, String> {
        let target = self.resolve(relative)?;
        if target.is_dir() {
            return Err("path ini folder; gunakan list_dir".to_owned());
        }
        let bytes =
            fs::read(&target).map_err(|e| format!("tidak bisa membaca file: {}", kind_text(&e)))?;
        let shown = &bytes[..bytes.len().min(MAX_READ_BYTES)];
        let mut text = String::from_utf8_lossy(shown).into_owned();
        if bytes.len() > MAX_READ_BYTES {
            text.push_str(&format!(
                "\n[terpotong: {} dari {} byte ditampilkan]",
                MAX_READ_BYTES,
                bytes.len()
            ));
        }
        Ok(text)
    }

    fn list_dir(&self, relative: &str) -> Result<String, String> {
        let target = if relative.trim().is_empty() {
            self.root.clone()
        } else {
            self.resolve(relative)?
        };
        if !target.is_dir() {
            return Err("path ini bukan folder".to_owned());
        }
        let mut names: Vec<String> = fs::read_dir(&target)
            .map_err(|e| format!("tidak bisa membuka folder: {}", kind_text(&e)))?
            .filter_map(Result::ok)
            .map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                if entry.path().is_dir() {
                    format!("{name}/")
                } else {
                    name
                }
            })
            .collect();
        names.sort();
        let total = names.len();
        names.truncate(MAX_LIST_ENTRIES);
        let mut out = names.join("\n");
        if total > MAX_LIST_ENTRIES {
            out.push_str(&format!(
                "\n[terpotong: {MAX_LIST_ENTRIES} dari {total} entri]"
            ));
        }
        if out.is_empty() {
            out.push_str("(folder kosong)");
        }
        Ok(out)
    }

    /// Resolves a path for writing. The file itself may not exist yet, so only its parent folder is
    /// canonicalized. The file name must be a plain name.
    fn resolve_for_write(&self, relative: &str) -> Result<PathBuf, String> {
        let path = Path::new(relative);
        for part in path.components() {
            match part {
                Component::Normal(_) | Component::CurDir => {}
                _ => {
                    return Err(
                        "path harus relatif dan tidak boleh keluar dari folder kerja".to_owned(),
                    )
                }
            }
        }
        let file_name = path
            .file_name()
            .ok_or_else(|| "path harus menunjuk ke nama file".to_owned())?;
        let parent = path.parent().unwrap_or(Path::new(""));
        let parent_resolved = if parent.as_os_str().is_empty() {
            self.root.clone()
        } else {
            if !self.root.join(parent).exists() {
                return Err("folder induk tidak ada di folder kerja".to_owned());
            }
            self.resolve(&parent.to_string_lossy())?
        };
        if !parent_resolved.is_dir() || !parent_resolved.starts_with(&self.root) {
            return Err("folder induk tidak ada di folder kerja".to_owned());
        }
        Ok(parent_resolved.join(file_name))
    }

    /// Resolves `relative` under the root, refusing anything that would land outside it.
    fn resolve(&self, relative: &str) -> Result<PathBuf, String> {
        let path = Path::new(relative);
        for part in path.components() {
            match part {
                Component::Normal(_) | Component::CurDir => {}
                _ => {
                    return Err(
                        "path harus relatif dan tidak boleh keluar dari folder kerja".to_owned(),
                    )
                }
            }
        }
        let joined = self.root.join(path);
        let resolved = fs::canonicalize(&joined)
            .map_err(|e| format!("path tidak ditemukan: {}", kind_text(&e)))?;
        if !resolved.starts_with(&self.root) {
            return Err("path keluar dari folder kerja".to_owned());
        }
        Ok(resolved)
    }
}

/// The platform shell that runs a command string.
fn shell_command(command: &str) -> Command {
    if cfg!(windows) {
        let mut process = Command::new("cmd");
        process.arg("/C").arg(command);
        process
    } else {
        let mut process = Command::new("sh");
        process.arg("-c").arg(command);
        process
    }
}

/// Reads a stream line by line on its own thread, so stdout and stderr never block each other.
fn spawn_line_reader<R: Read + Send + 'static>(
    stream: R,
    lines: mpsc::Sender<String>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        for line in BufReader::new(stream).lines() {
            let Ok(line) = line else { break };
            if lines.send(line).is_err() {
                break;
            }
        }
    })
}

fn web_fetch(url: &str) -> Result<String, String> {
    plaesy_common::chat_webhook::validate_url(url).map_err(|error| error.to_string())?;
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(Duration::from_secs(DEFAULT_TIMEOUT_SECS)))
        .build()
        .into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("{url}: {error}"))?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .read_to_string()
        .map_err(|error| format!("membaca balasan: {error}"))?;
    let truncated = body.len() > MAX_WEB_FETCH_BYTES;
    let text: String = body.chars().take(MAX_WEB_FETCH_BYTES).collect();
    Ok(if truncated {
        format!("status={status}\n{text}\n…[terpotong]")
    } else {
        format!("status={status}\n{text}")
    })
}

fn web_search(query: &str, root: &Path) -> Result<String, String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("query kosong".to_owned());
    }
    let binary =
        std::env::current_exe().map_err(|error| format!("plaesy tidak ditemukan: {error}"))?;
    let output = Command::new(binary)
        .current_dir(root)
        .args(["reach", "exa", query, "--action", "search"])
        .output()
        .map_err(|error| format!("menjalankan pencarian: {error}"))?;
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    if !output.status.success() && text.trim().is_empty() {
        text = String::from_utf8_lossy(&output.stderr).into_owned();
    }
    if text.chars().count() > MAX_WEB_FETCH_BYTES {
        text = text.chars().take(MAX_WEB_FETCH_BYTES).collect::<String>() + "\n…[terpotong]";
    }
    Ok(text)
}

fn required_path(input: &Value) -> Result<String, String> {
    input["path"]
        .as_str()
        .filter(|path| !path.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "argumen 'path' wajib berupa teks".to_owned())
}

/// A short, stable reason for an I/O error. Raw OS text can include paths, so it is not echoed.
fn kind_text(error: &io::Error) -> &'static str {
    match error.kind() {
        io::ErrorKind::NotFound => "tidak ditemukan",
        io::ErrorKind::PermissionDenied => "izin ditolak",
        _ => "kesalahan I/O",
    }
}

#[cfg(test)]
#[path = "agent_tools_test.rs"]
mod agent_tools_test;
