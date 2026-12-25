//! The four provider kinds: a local CLI, the Anthropic Messages API, Ollama,
//! and any OpenAI-compatible chat endpoint.
//!
//! API keys are read from the environment on every call and sent only in a
//! request header. They never reach a response, an error, or a log.

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use chrono::DateTime;
use serde_json::{json, Value};

use super::{flatten, Class, DelegateError, Message, Provider, ProviderReply, Request};
use crate::config::delegate::DelegateProviderConfig;

/// Output-token allowance when a request sets none.
pub const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 1024;

/// Longest error body echoed into an error message.
const MAX_ERROR_BODY: usize = 300;

/// Environment lookup, injected so tests never read the real environment.
pub type Getenv = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

fn key_envs(primary: &str, additional: &[String], default: &str) -> Vec<String> {
    let names = std::iter::once(if primary.is_empty() { default } else { primary })
        .chain(additional.iter().map(String::as_str));
    let mut unique = Vec::new();
    for name in names {
        if !name.is_empty() && !unique.iter().any(|seen| seen == name) {
            unique.push(name.to_owned());
        }
    }
    unique
}

fn find_api_key(getenv: &Getenv, names: &[String]) -> Option<(String, String)> {
    names.iter().find_map(|name| {
        getenv(name)
            .filter(|key| !key.is_empty())
            .map(|key| (name.clone(), key))
    })
}

fn try_api_keys<T>(
    provider: &str,
    getenv: &Getenv,
    names: &[String],
    mut call: impl FnMut(&str) -> Result<T, DelegateError>,
) -> Result<T, DelegateError> {
    let keys: Vec<String> = names
        .iter()
        .filter_map(|name| getenv(name).filter(|key| !key.is_empty()))
        .collect();
    if keys.is_empty() {
        return Err(missing_api_key(provider, names));
    }

    let mut last = None;
    for (index, key) in keys.iter().enumerate() {
        match call(key) {
            Ok(value) => return Ok(value),
            Err(error) if error.status == Some(401) && index + 1 < keys.len() => {
                last = Some(error);
            }
            Err(error) => return Err(error),
        }
    }
    Err(last.expect("non-empty key list always makes at least one call"))
}

fn missing_api_key(provider: &str, names: &[String]) -> DelegateError {
    DelegateError::terminal(format!(
        "provider {provider:?}: no API key environment variable is set ({})",
        names.join(", ")
    ))
}

/// Builds a provider from its config entry. With `fallback_models`, the result tries
/// `model` first and then each fallback model on the same endpoint.
///
/// # Errors
///
/// A terminal error for a missing field, an unknown type, or `fallback_models` on a
/// `cli` entry, which has no model to choose.
pub fn build(
    entry: &DelegateProviderConfig,
    getenv: Getenv,
) -> Result<Box<dyn Provider>, DelegateError> {
    if entry.fallback_models.is_empty() {
        return build_one(entry, getenv);
    }
    if entry.kind == "cli" {
        return Err(DelegateError::terminal(format!(
            "provider {:?}: cli type does not take fallback_models",
            entry.name
        )));
    }
    let mut models = Vec::with_capacity(1 + entry.fallback_models.len());
    for model in std::iter::once(&entry.model).chain(entry.fallback_models.iter()) {
        let mut single = entry.clone();
        single.model = model.clone();
        single.fallback_models = Vec::new();
        models.push(build_one(&single, Arc::clone(&getenv))?);
    }
    Ok(Box::new(ModelFallback {
        name: entry.name.clone(),
        models,
    }))
}

/// Tries each model of one configured provider in order. A retryable error moves on to
/// the next model. A terminal error stops at once, because another model on the same
/// endpoint would fail the same way.
pub struct ModelFallback {
    name: String,
    models: Vec<Box<dyn Provider>>,
}

impl Provider for ModelFallback {
    fn name(&self) -> &str {
        &self.name
    }

    fn complete(&self, req: &Request) -> Result<ProviderReply, DelegateError> {
        self.try_each(|provider| provider.complete(req))
    }

    // Every entry point must reach the models. A provider that only overrode `complete` would
    // otherwise be bypassed by chat, which calls `complete_messages_streaming`.
    fn complete_messages(
        &self,
        messages: &[Message],
        req: &Request,
    ) -> Result<ProviderReply, DelegateError> {
        self.try_each(|provider| provider.complete_messages(messages, req))
    }

    fn complete_messages_streaming(
        &self,
        messages: &[Message],
        req: &Request,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<ProviderReply, DelegateError> {
        let mut emitted_text = false;
        self.try_each(|provider| {
            emitted_text = false;
            let result = provider.complete_messages_streaming(messages, req, &mut |chunk| {
                if !chunk.is_empty() {
                    emitted_text = true;
                }
                on_text(chunk);
            });
            if emitted_text {
                if let Err(mut error) = result {
                    // Once text reached the caller, another model would duplicate a partial answer.
                    error.class = Class::Terminal;
                    return Err(error);
                }
            }
            result
        })
    }
}

impl ModelFallback {
    /// Runs `call` on each model in order, stopping at the first success or terminal error.
    fn try_each<T>(
        &self,
        mut call: impl FnMut(&dyn Provider) -> Result<T, DelegateError>,
    ) -> Result<T, DelegateError> {
        let mut earlier: Vec<String> = Vec::new();
        let mut last: Option<DelegateError> = None;
        for provider in &self.models {
            match call(provider.as_ref()) {
                Ok(reply) => return Ok(reply),
                Err(e)
                    if e.class == Class::Terminal
                        || e.class == Class::RateLimited
                        || e.status == Some(401) =>
                {
                    return Err(e);
                }
                Err(e) => {
                    if let Some(prev) = last.replace(e) {
                        earlier.push(prev.message);
                    }
                }
            }
        }
        match last {
            Some(mut e) => {
                if !earlier.is_empty() {
                    earlier.push(e.message.clone());
                    e.message = earlier.join("; then ");
                }
                Err(e)
            }
            None => Err(DelegateError::terminal(format!(
                "provider {:?}: no model configured",
                self.name
            ))),
        }
    }
}

/// Builds the provider for exactly one model of `entry`.
fn build_one(
    entry: &DelegateProviderConfig,
    getenv: Getenv,
) -> Result<Box<dyn Provider>, DelegateError> {
    match entry.kind.as_str() {
        "cli" => {
            if entry.command.is_empty() {
                return Err(DelegateError::terminal(format!(
                    "provider {:?}: cli type needs a command",
                    entry.name
                )));
            }
            Ok(Box::new(CliProvider {
                name: entry.name.clone(),
                command: entry.command.clone(),
                args: entry.args.clone(),
            }))
        }
        "anthropic" => {
            require_model(entry)?;
            let key_envs = key_envs(&entry.api_key_env, &entry.api_key_envs, "ANTHROPIC_API_KEY");
            let endpoint = if entry.endpoint.is_empty() {
                "https://api.anthropic.com".to_owned()
            } else {
                entry.endpoint.clone()
            };
            Ok(Box::new(AnthropicProvider {
                name: entry.name.clone(),
                model: entry.model.clone(),
                endpoint,
                key_envs,
                getenv,
            }))
        }
        "ollama" => {
            require_model(entry)?;
            let endpoint = if entry.endpoint.is_empty() {
                "http://localhost:11434".to_owned()
            } else {
                entry.endpoint.clone()
            };
            Ok(Box::new(OllamaProvider {
                name: entry.name.clone(),
                model: entry.model.clone(),
                endpoint,
            }))
        }
        "openai" => {
            require_model(entry)?;
            if entry.endpoint.is_empty() {
                return Err(DelegateError::terminal(format!(
                    "provider {:?}: openai type needs an endpoint (the base URL)",
                    entry.name
                )));
            }
            Ok(Box::new(OpenAiProvider {
                name: entry.name.clone(),
                model: entry.model.clone(),
                endpoint: entry.endpoint.clone(),
                key_envs: key_envs(&entry.api_key_env, &entry.api_key_envs, ""),
                getenv,
            }))
        }
        other => Err(DelegateError::terminal(format!(
            "provider {:?}: unknown type {other:?} (supported: cli, anthropic, ollama, openai)",
            entry.name
        ))),
    }
}

/// Unwrap a stdio pipe that the spawn configuration promised. If it is missing, stop the child and
/// report a transient error instead of panicking.
fn piped_or_kill<T>(
    child: &mut std::process::Child,
    pipe: Option<T>,
    stream: &str,
    provider: &str,
) -> Result<T, DelegateError> {
    pipe.ok_or_else(|| {
        let _ = child.kill();
        let _ = child.wait();
        DelegateError::transient(format!("provider {provider:?}: {stream} was not piped"))
    })
}

fn require_model(entry: &DelegateProviderConfig) -> Result<(), DelegateError> {
    if entry.model.is_empty() {
        return Err(DelegateError::terminal(format!(
            "provider {:?}: {} type needs a model",
            entry.name, entry.kind
        )));
    }
    Ok(())
}

/// Runs a local CLI with the prompt on stdin. The CLI handles its own auth.
#[derive(Debug)]
pub struct CliProvider {
    name: String,
    command: String,
    args: Vec<String>,
}

impl Provider for CliProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn complete(&self, req: &Request) -> Result<ProviderReply, DelegateError> {
        if !self.streams_json() {
            let text = self.run_cli(req, None)?;
            return Ok(ProviderReply {
                text: text.trim().to_owned(),
                input_tokens: None,
                output_tokens: None,
            });
        }
        // stream-json output is not the answer itself: read the text deltas and the result line.
        let mut reply = empty_reply();
        {
            let mut feed = |line: &str| claude_stream_line(line, &mut reply, &mut |_: &str| {});
            self.run_cli(req, Some(&mut feed))?;
        }
        Ok(reply)
    }

    fn complete_messages_streaming(
        &self,
        messages: &[Message],
        req: &Request,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<ProviderReply, DelegateError> {
        if !self.streams_json() {
            let reply = self.complete_messages(messages, req)?;
            on_text(&reply.text);
            return Ok(reply);
        }
        let flat = Request {
            prompt: flatten(messages),
            ..req.clone()
        };
        let mut reply = empty_reply();
        {
            let mut feed = |line: &str| claude_stream_line(line, &mut reply, &mut *on_text);
            self.run_cli(&flat, Some(&mut feed))?;
        }
        Ok(reply)
    }
}

impl CliProvider {
    /// True when the arguments ask for `--output-format stream-json`, which the reply parser reads.
    fn streams_json(&self) -> bool {
        self.args.iter().any(|arg| arg == "stream-json")
    }

    /// Runs the command with the prompt on stdin and returns its stdout. `on_line` receives each
    /// stdout line as it arrives, so a streaming reply shows before the process ends.
    fn run_cli(
        &self,
        req: &Request,
        mut on_line: Option<&mut dyn FnMut(&str)>,
    ) -> Result<String, DelegateError> {
        let mut command = Command::new(&self.command);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if !req.dir.is_empty() {
            command.current_dir(&req.dir);
        }
        #[cfg(unix)]
        crate::loop_run::jobs::configure_process_group(&mut command);
        #[cfg(windows)]
        crate::loop_run::jobs::configure_suspended_start(&mut command);
        let mut child = command.spawn().map_err(|e| {
            DelegateError::transient(format!(
                "provider {:?}: {} failed: {e}",
                self.name, self.command
            ))
        })?;
        #[cfg(unix)]
        let process_id = child.id();
        #[cfg(windows)]
        let process_job =
            crate::loop_run::jobs::assign_to_kill_on_close_job(&mut child).map_err(|e| {
                let _ = child.kill();
                let _ = child.wait();
                DelegateError::transient(format!(
                    "provider {:?}: process control setup failed: {e}",
                    self.name
                ))
            })?;
        #[cfg(windows)]
        crate::loop_run::jobs::resume_suspended_child(&child).map_err(|e| {
            unsafe { windows_sys::Win32::Foundation::CloseHandle(process_job) };
            let _ = child.kill();
            let _ = child.wait();
            DelegateError::transient(format!(
                "provider {:?}: could not resume managed process: {e}",
                self.name
            ))
        })?;

        let stdin_pipe = child.stdin.take();
        let mut stdin = piped_or_kill(&mut child, stdin_pipe, "stdin", &self.name)?;
        let prompt = req.prompt.clone();
        let writer = thread::spawn(move || {
            // A child that exits early closes stdin; the write error is not an answer.
            let _ = stdin.write_all(prompt.as_bytes());
        });
        let stdout_pipe = child.stdout.take();
        let stdout = piped_or_kill(&mut child, stdout_pipe, "stdout", &self.name)?;
        let stderr_pipe = child.stderr.take();
        let mut stderr = piped_or_kill(&mut child, stderr_pipe, "stderr", &self.name)?;
        // Each line is also sent to the caller, so a streaming reply can show while the process runs.
        let (line_tx, line_rx) = mpsc::channel::<String>();
        let out_reader = thread::spawn(move || {
            let mut buf = String::new();
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                buf.push_str(&line);
                buf.push('\n');
                let _ = line_tx.send(line);
            }
            buf
        });
        let err_reader = thread::spawn(move || {
            let mut buf = String::new();
            let _ = stderr.read_to_string(&mut buf);
            buf
        });

        let started = Instant::now();
        let mut termination_failed = false;
        let mut status = loop {
            drain_lines(&line_rx, &mut on_line);
            match child.try_wait() {
                Ok(Some(status)) => break Ok(status),
                Ok(None) => {
                    if !req.timeout.is_zero() && started.elapsed() >= req.timeout {
                        #[cfg(unix)]
                        let stopped = crate::loop_run::jobs::terminate_process_tree(process_id);
                        #[cfg(windows)]
                        let stopped = crate::loop_run::jobs::terminate_process_tree(process_job);
                        let _ = child.wait();
                        termination_failed = stopped.is_err();
                        break Err(match stopped {
                            Ok(()) => format!("stopped (timed out after {:?})", req.timeout),
                            Err(error) => format!(
                                "timeout after {:?}; process tree termination failed: {error}",
                                req.timeout
                            ),
                        });
                    }
                    thread::sleep(Duration::from_millis(20));
                }
                Err(e) => {
                    #[cfg(unix)]
                    let stopped = crate::loop_run::jobs::terminate_process_tree(process_id);
                    #[cfg(windows)]
                    let stopped = crate::loop_run::jobs::terminate_process_tree(process_job);
                    termination_failed = stopped.is_err();
                    let _ = child.wait();
                    break Err(e.to_string());
                }
            }
        };
        if status.is_ok() {
            while !writer.is_finished() || !out_reader.is_finished() || !err_reader.is_finished() {
                if !req.timeout.is_zero() && started.elapsed() >= req.timeout {
                    #[cfg(unix)]
                    let stopped = crate::loop_run::jobs::terminate_process_tree(process_id);
                    #[cfg(windows)]
                    let stopped = crate::loop_run::jobs::terminate_process_tree(process_job);
                    status = Err(match stopped {
                        Ok(()) => format!(
                            "stopped (timed out while draining output after {:?})",
                            req.timeout
                        ),
                        Err(error) => {
                            termination_failed = true;
                            format!(
                                "timeout after {:?}; process tree termination failed: {error}",
                                req.timeout
                            )
                        }
                    });
                    break;
                }
                thread::sleep(Duration::from_millis(20));
            }
        }
        if termination_failed {
            #[cfg(windows)]
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(process_job);
            }
            return Err(DelegateError::transient(format!(
                "provider {:?}: {}: {status:?}",
                self.name, self.command
            )));
        }
        let _ = writer.join();
        let stdout_text = out_reader.join().unwrap_or_default();
        drain_lines(&line_rx, &mut on_line);
        let stderr_text = err_reader.join().unwrap_or_default();
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(process_job);
        }

        match status {
            Ok(status) if status.success() => Ok(stdout_text),
            // A CLI that is missing, times out, or exits non-zero may not have reached a
            // model, so the next provider in a chain may still answer.
            Ok(status) => Err(DelegateError::transient(format!(
                "provider {:?}: {} failed: exit status {status}: {}",
                self.name,
                self.command,
                stderr_text.trim()
            ))),
            Err(reason) => Err(DelegateError::transient(format!(
                "provider {:?}: {reason}",
                self.name
            ))),
        }
    }
}

/// Calls the Anthropic Messages API.
#[derive(Clone)]
pub struct AnthropicProvider {
    name: String,
    model: String,
    endpoint: String,
    key_envs: Vec<String>,
    getenv: Getenv,
}

impl std::fmt::Debug for AnthropicProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AnthropicProvider")
            .field("name", &self.name)
            .field("model", &self.model)
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl Provider for AnthropicProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn complete(&self, req: &Request) -> Result<ProviderReply, DelegateError> {
        self.complete_messages(&[Message::user(req.prompt.clone())], req)
    }

    fn complete_messages(
        &self,
        messages: &[Message],
        req: &Request,
    ) -> Result<ProviderReply, DelegateError> {
        let body = anthropic_body(&self.model, max_tokens(req), messages);
        let url = format!("{}/v1/messages", self.endpoint.trim_end_matches('/'));
        let reply = try_api_keys(&self.name, &self.getenv, &self.key_envs, |key| {
            let headers = [
                ("content-type", "application/json".to_owned()),
                ("anthropic-version", "2023-06-01".to_owned()),
                ("x-api-key", key.to_owned()),
            ];
            post_json(&self.name, &url, &headers, &body, req.timeout)
        })?;
        Ok(anthropic_reply(&reply))
    }

    fn complete_turn(
        &self,
        messages: &[super::tool_turn::TurnMessage],
        tools: &[super::tool_turn::ToolSpec],
        req: &Request,
        thinking_budget: Option<u32>,
    ) -> Result<super::tool_turn::TurnReply, DelegateError> {
        let body = super::tool_turn::anthropic_turn_body(
            &self.model,
            max_tokens(req),
            messages,
            tools,
            thinking_budget,
        );
        let url = format!("{}/v1/messages", self.endpoint.trim_end_matches('/'));
        let reply = try_api_keys(&self.name, &self.getenv, &self.key_envs, |key| {
            let headers = [
                ("content-type", "application/json".to_owned()),
                ("anthropic-version", "2023-06-01".to_owned()),
                ("x-api-key", key.to_owned()),
            ];
            post_json(&self.name, &url, &headers, &body, req.timeout)
        })?;
        Ok(super::tool_turn::anthropic_turn_reply(&reply))
    }

    fn complete_messages_streaming(
        &self,
        messages: &[Message],
        req: &Request,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<ProviderReply, DelegateError> {
        let (_, key) = find_api_key(&self.getenv, &self.key_envs)
            .ok_or_else(|| missing_api_key(&self.name, &self.key_envs))?;
        let mut body = anthropic_body(&self.model, max_tokens(req), messages);
        body["stream"] = json!(true);
        let url = format!("{}/v1/messages", self.endpoint.trim_end_matches('/'));
        let headers = [
            ("content-type", "application/json".to_owned()),
            ("anthropic-version", "2023-06-01".to_owned()),
            ("x-api-key", key),
        ];
        let mut reply = empty_reply();
        post_lines(
            &self.name,
            &url,
            &headers,
            &body,
            req.timeout,
            &mut |line| match sse_data(line) {
                Some(data) => anthropic_stream_event(&self.name, data, &mut reply, &mut *on_text),
                None => Ok(()),
            },
        )?;
        Ok(reply)
    }
}

/// Request body for the Messages API. Roles are `user` and `assistant`.
/// The Messages API takes system text in a top-level `system` field, not as a message, so
/// system messages are moved there and the rest are sent as turns.
pub fn anthropic_body(model: &str, max_tokens: u32, messages: &[Message]) -> Value {
    let system: Vec<&str> = messages
        .iter()
        .filter(|m| m.role == "system")
        .map(|m| m.content.as_str())
        .collect();
    let turns: Vec<Message> = messages
        .iter()
        .filter(|m| m.role != "system")
        .cloned()
        .collect();
    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "messages": message_values(&turns),
    });
    if !system.is_empty() {
        body["system"] = json!(system.join(
            "

"
        ));
    }
    body
}

/// Text blocks of a Messages API reply, with token counts when reported.
#[must_use]
pub fn anthropic_reply(reply: &Value) -> ProviderReply {
    let text: String = reply["content"]
        .as_array()
        .map(|parts| {
            parts
                .iter()
                .filter(|p| p["type"] == "text")
                .filter_map(|p| p["text"].as_str())
                .collect()
        })
        .unwrap_or_default();
    ProviderReply {
        text,
        input_tokens: reply["usage"]["input_tokens"].as_u64(),
        output_tokens: reply["usage"]["output_tokens"].as_u64(),
    }
}

fn message_values(messages: &[Message]) -> Value {
    Value::Array(
        messages
            .iter()
            .map(|m| json!({ "role": m.role, "content": m.content }))
            .collect(),
    )
}

/// Calls a local Ollama server. Not billable: the model runs on the user's machine.
#[derive(Debug, Clone)]
pub struct OllamaProvider {
    name: String,
    model: String,
    endpoint: String,
}

impl Provider for OllamaProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn complete(&self, req: &Request) -> Result<ProviderReply, DelegateError> {
        self.complete_messages(&[Message::user(req.prompt.clone())], req)
    }

    fn complete_messages(
        &self,
        messages: &[Message],
        req: &Request,
    ) -> Result<ProviderReply, DelegateError> {
        let body = ollama_body(&self.model, max_tokens(req), messages);
        let url = format!("{}/api/chat", self.endpoint.trim_end_matches('/'));
        let headers = [("content-type", "application/json".to_owned())];
        let reply = post_json(&self.name, &url, &headers, &body, req.timeout)?;
        Ok(ollama_reply(&reply))
    }

    fn complete_messages_streaming(
        &self,
        messages: &[Message],
        req: &Request,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<ProviderReply, DelegateError> {
        let mut body = ollama_body(&self.model, max_tokens(req), messages);
        body["stream"] = json!(true);
        let url = format!("{}/api/chat", self.endpoint.trim_end_matches('/'));
        let headers = [("content-type", "application/json".to_owned())];
        let mut reply = empty_reply();
        post_lines(
            &self.name,
            &url,
            &headers,
            &body,
            req.timeout,
            &mut |line| ollama_stream_line(&self.name, line, &mut reply, &mut *on_text),
        )?;
        Ok(reply)
    }
}

/// Request body for Ollama's `/api/chat`, one non-streaming reply.
#[must_use]
pub fn ollama_body(model: &str, max_tokens: u32, messages: &[Message]) -> Value {
    json!({
        "model": model,
        "messages": message_values(messages),
        "stream": false,
        "options": { "num_predict": max_tokens },
    })
}

/// Reply text and token counts from `/api/chat`.
#[must_use]
pub fn ollama_reply(reply: &Value) -> ProviderReply {
    ProviderReply {
        text: reply["message"]["content"]
            .as_str()
            .unwrap_or("")
            .trim()
            .to_owned(),
        input_tokens: reply["prompt_eval_count"].as_u64(),
        output_tokens: reply["eval_count"].as_u64(),
    }
}

/// Calls an OpenAI-compatible chat completions endpoint (OpenRouter, NVIDIA, Ollama
/// `/v1`, llama.cpp server, LM Studio). The endpoint is the base URL that already
/// holds the version prefix. An empty `key_env` sends no key, which suits a local server.
#[derive(Clone)]
pub struct OpenAiProvider {
    name: String,
    model: String,
    endpoint: String,
    key_envs: Vec<String>,
    getenv: Getenv,
}

impl std::fmt::Debug for OpenAiProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenAiProvider")
            .field("name", &self.name)
            .field("model", &self.model)
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl Provider for OpenAiProvider {
    fn name(&self) -> &str {
        &self.name
    }

    fn model(&self) -> &str {
        &self.model
    }

    fn complete(&self, req: &Request) -> Result<ProviderReply, DelegateError> {
        self.complete_messages(&[Message::user(req.prompt.clone())], req)
    }

    fn complete_messages(
        &self,
        messages: &[Message],
        req: &Request,
    ) -> Result<ProviderReply, DelegateError> {
        let body = openai_body(&self.model, req.max_output_tokens, messages);
        let url = format!("{}/chat/completions", self.endpoint.trim_end_matches('/'));
        let reply = if self.key_envs.is_empty() {
            post_json(
                &self.name,
                &url,
                &[("content-type", "application/json".to_owned())],
                &body,
                req.timeout,
            )?
        } else {
            try_api_keys(&self.name, &self.getenv, &self.key_envs, |key| {
                let headers = [
                    ("content-type", "application/json".to_owned()),
                    ("authorization", format!("Bearer {key}")),
                ];
                post_json(&self.name, &url, &headers, &body, req.timeout)
            })?
        };
        openai_reply(&self.name, &reply)
    }

    fn complete_messages_streaming(
        &self,
        messages: &[Message],
        req: &Request,
        on_text: &mut dyn FnMut(&str),
    ) -> Result<ProviderReply, DelegateError> {
        let mut headers = vec![("content-type", "application/json".to_owned())];
        if let Some((_, key)) = find_api_key(&self.getenv, &self.key_envs) {
            headers.push(("authorization", format!("Bearer {key}")));
        } else if !self.key_envs.is_empty() {
            return Err(missing_api_key(&self.name, &self.key_envs));
        }
        let mut body = openai_body(&self.model, req.max_output_tokens, messages);
        body["stream"] = json!(true);
        let url = format!("{}/chat/completions", self.endpoint.trim_end_matches('/'));
        let mut reply = empty_reply();
        post_lines(
            &self.name,
            &url,
            &headers,
            &body,
            req.timeout,
            &mut |line| openai_stream_line(&self.name, line, &mut reply, &mut *on_text),
        )?;
        Ok(reply)
    }
}

/// Request body for an OpenAI-compatible chat completions call. Zero `max_tokens` is sent as is.
#[must_use]
pub fn openai_body(model: &str, max_output_tokens: u32, messages: &[Message]) -> Value {
    json!({
        "model": model,
        "messages": message_values(messages),
        "max_tokens": max_output_tokens,
    })
}

/// First choice's text and usage. A reply with no choice is a terminal error.
///
/// # Errors
///
/// Terminal when the reply has no `choices[0].message.content`.
pub fn openai_reply(provider: &str, reply: &Value) -> Result<ProviderReply, DelegateError> {
    let text = reply["choices"]
        .get(0)
        .and_then(|c| c["message"]["content"].as_str())
        .ok_or_else(|| {
            DelegateError::terminal(format!("provider {provider:?}: response has no choices"))
        })?;
    Ok(ProviderReply {
        text: text.trim().to_owned(),
        input_tokens: reply["usage"]["prompt_tokens"].as_u64(),
        output_tokens: reply["usage"]["completion_tokens"].as_u64(),
    })
}

/// Passes every line received so far to the caller's callback, without waiting.
fn drain_lines(rx: &Receiver<String>, on_line: &mut Option<&mut dyn FnMut(&str)>) {
    while let Ok(line) = rx.try_recv() {
        if let Some(callback) = on_line.as_mut() {
            callback(&line);
        }
    }
}

/// Reads one line of `claude -p --output-format stream-json --verbose --include-partial-messages`.
/// Text deltas go to `on_text` as they arrive. The final `result` line supplies the token counts,
/// and its text too when no delta came. Lines that are not JSON are ignored.
fn claude_stream_line(line: &str, reply: &mut ProviderReply, on_text: &mut dyn FnMut(&str)) {
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return;
    };
    let event = &value["event"];
    if value["type"] == "stream_event"
        && event["type"] == "content_block_delta"
        && event["delta"]["type"] == "text_delta"
    {
        if let Some(text) = event["delta"]["text"].as_str() {
            reply.text.push_str(text);
            on_text(text);
        }
        return;
    }
    if let Some(result) = value.get("result").and_then(Value::as_str) {
        if reply.text.is_empty() && !result.is_empty() {
            reply.text = result.to_owned();
            on_text(result);
        }
        if let Some(usage) = value.get("usage") {
            let input = [
                "input_tokens",
                "cache_creation_input_tokens",
                "cache_read_input_tokens",
            ]
            .iter()
            .filter_map(|key| usage[*key].as_u64())
            .sum::<u64>();
            reply.input_tokens = Some(input);
            reply.output_tokens = usage["output_tokens"].as_u64();
        }
    }
}

fn empty_reply() -> ProviderReply {
    ProviderReply {
        text: String::new(),
        input_tokens: None,
        output_tokens: None,
    }
}

/// The payload of one Server-Sent Events line (`data: ...`), or `None` for any other line.
#[must_use]
pub fn sse_data(line: &str) -> Option<&str> {
    line.strip_prefix("data:").map(str::trim)
}

/// Applies one Messages API stream event. Text deltas go to `on_text` and into the reply; token
/// counts arrive on the first and the last event.
///
/// # Errors
///
/// Terminal for an undecodable event; an `overloaded_error` is transient, other errors terminal.
pub fn anthropic_stream_event(
    provider: &str,
    data: &str,
    reply: &mut ProviderReply,
    on_text: &mut dyn FnMut(&str),
) -> Result<(), DelegateError> {
    let event: Value = serde_json::from_str(data).map_err(|e| {
        DelegateError::terminal(format!("provider {provider:?}: decoding stream event: {e}"))
    })?;
    match event["type"].as_str() {
        Some("message_start") => {
            reply.input_tokens = event["message"]["usage"]["input_tokens"]
                .as_u64()
                .or(reply.input_tokens);
        }
        Some("content_block_delta") => {
            if let Some(text) = event["delta"]["text"].as_str() {
                on_text(text);
                reply.text.push_str(text);
            }
        }
        Some("message_delta") => {
            reply.output_tokens = event["usage"]["output_tokens"]
                .as_u64()
                .or(reply.output_tokens);
        }
        Some("error") => {
            let message = format!(
                "provider {provider:?}: {}",
                event["error"]["message"].as_str().unwrap_or("stream error")
            );
            return Err(
                if event["error"]["type"].as_str() == Some("overloaded_error") {
                    DelegateError::transient(message)
                } else {
                    DelegateError::terminal(message)
                },
            );
        }
        _ => {}
    }
    Ok(())
}

/// Applies one `/api/chat` stream line: a JSON object per line, the last one with `done` true
/// and the token counts.
///
/// # Errors
///
/// Terminal for an undecodable line or an error object.
pub fn ollama_stream_line(
    provider: &str,
    line: &str,
    reply: &mut ProviderReply,
    on_text: &mut dyn FnMut(&str),
) -> Result<(), DelegateError> {
    if line.trim().is_empty() {
        return Ok(());
    }
    let event: Value = serde_json::from_str(line).map_err(|e| {
        DelegateError::terminal(format!("provider {provider:?}: decoding stream line: {e}"))
    })?;
    if let Some(error) = event["error"].as_str() {
        return Err(DelegateError::terminal(format!(
            "provider {provider:?}: {error}"
        )));
    }
    if let Some(text) = event["message"]["content"].as_str() {
        if !text.is_empty() {
            on_text(text);
            reply.text.push_str(text);
        }
    }
    if event["done"].as_bool() == Some(true) {
        reply.input_tokens = event["prompt_eval_count"].as_u64();
        reply.output_tokens = event["eval_count"].as_u64();
    }
    Ok(())
}

/// Applies one OpenAI-compatible stream line (`data: {chunk}`, ending with `data: [DONE]`).
///
/// # Errors
///
/// Terminal for an undecodable chunk or an error object.
pub fn openai_stream_line(
    provider: &str,
    line: &str,
    reply: &mut ProviderReply,
    on_text: &mut dyn FnMut(&str),
) -> Result<(), DelegateError> {
    let Some(data) = sse_data(line) else {
        return Ok(());
    };
    if data.is_empty() || data == "[DONE]" {
        return Ok(());
    }
    let event: Value = serde_json::from_str(data).map_err(|e| {
        DelegateError::terminal(format!("provider {provider:?}: decoding stream chunk: {e}"))
    })?;
    if event["error"].is_object() {
        return Err(DelegateError::terminal(format!(
            "provider {provider:?}: {}",
            event["error"]["message"].as_str().unwrap_or("stream error")
        )));
    }
    if let Some(text) = event["choices"][0]["delta"]["content"].as_str() {
        if !text.is_empty() {
            on_text(text);
            reply.text.push_str(text);
        }
    }
    if let Some(tokens) = event["usage"]["prompt_tokens"].as_u64() {
        reply.input_tokens = Some(tokens);
    }
    if let Some(tokens) = event["usage"]["completion_tokens"].as_u64() {
        reply.output_tokens = Some(tokens);
    }
    Ok(())
}

fn max_tokens(req: &Request) -> u32 {
    if req.max_output_tokens == 0 {
        DEFAULT_MAX_OUTPUT_TOKENS
    } else {
        req.max_output_tokens
    }
}

/// POSTs JSON and passes each line of a 2xx reply to `on_line` as it arrives, so a streamed
/// reply shows while it is generated. A non-2xx reply is read whole and classified by
/// [`http_error`], as [`post_json`] does.
fn post_lines(
    provider: &str,
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
    timeout: Duration,
    on_line: &mut dyn FnMut(&str) -> Result<(), DelegateError>,
) -> Result<(), DelegateError> {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global((!timeout.is_zero()).then_some(timeout))
        .build();
    let agent: ureq::Agent = config.into();
    let mut request = agent.post(url);
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    let mut response = request.send(body.to_string()).map_err(|e| {
        DelegateError::transient(format!("provider {provider:?}: request failed: {e}"))
    })?;
    let status = response.status().as_u16();
    let retry = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    if !(200..=299).contains(&status) {
        let text = response.body_mut().read_to_string().map_err(|e| {
            DelegateError::transient(format!("provider {provider:?}: reading response: {e}"))
        })?;
        return Err(http_error(provider, status, retry.as_deref(), &text));
    }
    let reader = std::io::BufReader::new(response.body_mut().as_reader());
    for line in std::io::BufRead::lines(reader) {
        let line = line.map_err(|e| {
            DelegateError::transient(format!("provider {provider:?}: reading response: {e}"))
        })?;
        on_line(&line)?;
    }
    Ok(())
}

/// POSTs JSON and returns the decoded 2xx body. A non-2xx response is classified
/// by [`http_error`]. A transport failure is transient. A body that does not decode
/// is terminal, because retrying it elsewhere would repeat the call.
fn post_json(
    provider: &str,
    url: &str,
    headers: &[(&str, String)],
    body: &Value,
    timeout: Duration,
) -> Result<Value, DelegateError> {
    let config = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .timeout_global((!timeout.is_zero()).then_some(timeout))
        .build();
    let agent: ureq::Agent = config.into();
    let mut request = agent.post(url);
    for (name, value) in headers {
        request = request.header(*name, value.as_str());
    }
    let mut response = request.send(body.to_string()).map_err(|e| {
        DelegateError::transient(format!("provider {provider:?}: request failed: {e}"))
    })?;

    let status = response.status().as_u16();
    let retry = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned);
    let text = response.body_mut().read_to_string().map_err(|e| {
        DelegateError::transient(format!("provider {provider:?}: reading response: {e}"))
    })?;
    if !(200..=299).contains(&status) {
        return Err(http_error(provider, status, retry.as_deref(), &text));
    }
    serde_json::from_str(&text).map_err(|e| {
        DelegateError::terminal(format!("provider {provider:?}: decoding response: {e}"))
    })
}

/// Classifies a non-2xx response. 429 is rate limiting. 5xx is transient. Any other
/// 4xx is terminal, because the same request would fail elsewhere too.
#[must_use]
pub fn http_error(
    provider: &str,
    status: u16,
    retry_after: Option<&str>,
    body: &str,
) -> DelegateError {
    let message = format!("provider {provider:?}: HTTP {status}: {}", truncate(body));
    let mut error = match status {
        429 => DelegateError {
            class: Class::RateLimited,
            status: None,
            retry_after: retry_after.and_then(parse_retry_after),
            message,
        },
        500..=599 => DelegateError::transient(message),
        _ => DelegateError::terminal(message),
    };
    error.status = Some(status);
    error
}

/// Reads `Retry-After` as seconds, or as an HTTP date. `None` when absent or unusable.
#[must_use]
pub fn parse_retry_after(value: &str) -> Option<Duration> {
    let value = value.trim();
    if let Ok(secs) = value.parse::<u64>() {
        return (secs > 0).then(|| Duration::from_secs(secs));
    }
    let when = DateTime::parse_from_rfc2822(value).ok()?;
    let delta = when.timestamp() - chrono::Utc::now().timestamp();
    (delta > 0).then(|| Duration::from_secs(delta as u64))
}

fn truncate(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.chars().count() > MAX_ERROR_BODY {
        let cut: String = trimmed.chars().take(MAX_ERROR_BODY).collect();
        format!("{cut}...")
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
#[path = "providers_test.rs"]
mod providers_test;
