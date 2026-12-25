//! Delegate provider settings: which providers `plaesy delegate` may call.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Which providers `plaesy delegate` may call.
///
/// Only providers with `enabled` run. A `billable` provider also needs
/// `--confirm` on every run. `chains` names ordered fallbacks, tried only on
/// classified transient or rate-limit errors.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegateConfig {
    pub providers: Vec<DelegateProviderConfig>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub chains: BTreeMap<String, Vec<String>>,
}

/// One provider entry.
///
/// `kind` selects the implementation: `cli` (runs `command` with the prompt on
/// stdin), `anthropic` (Messages API), `ollama` (local HTTP), or `openai`
/// (OpenAI-compatible chat completions). Fields a kind does not use are ignored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DelegateProviderConfig {
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub enabled: bool,
    pub billable: bool,
    /// cli: executable name or path.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// cli: arguments placed before the prompt.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    /// anthropic, ollama, openai: model id.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// anthropic, ollama, openai: models tried in order after `model` when a call
    /// fails with a retryable error. They reuse the same endpoint and key.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallback_models: Vec<String>,
    /// ollama, openai: base URL.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub endpoint: String,
    /// anthropic, openai: name of the environment variable that holds the key.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub api_key_env: String,
    /// Additional key environment variables, tried in order when earlier entries are unset.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub api_key_envs: Vec<String>,
    /// Daily input plus output token cap for a billable provider. `0` means no cap.
    #[serde(skip_serializing_if = "is_zero")]
    pub daily_token_budget: i64,
    /// Price per million input tokens, in micro-USD (1 USD = 1_000_000). Set from the
    /// provider's published price in local config; the runtime never fetches it. `0` means unpriced.
    #[serde(skip_serializing_if = "is_zero")]
    pub input_micro_usd_per_mtok: i64,
    /// Price per million output tokens, in micro-USD. `0` means unpriced.
    #[serde(skip_serializing_if = "is_zero")]
    pub output_micro_usd_per_mtok: i64,
    /// Daily cost cap for a billable provider, in micro-USD. `0` means no cap. It needs a price.
    #[serde(skip_serializing_if = "is_zero")]
    pub daily_cost_budget_micro_usd: i64,
}

impl DelegateProviderConfig {
    /// True when at least one token price is set, so a call can be costed.
    #[must_use]
    pub fn is_priced(&self) -> bool {
        self.input_micro_usd_per_mtok > 0 || self.output_micro_usd_per_mtok > 0
    }
}

impl DelegateConfig {
    /// Built-in providers. CLIs run on the user's own subscription and are not
    /// billable. The Anthropic API is billable. Only `claude-cli` starts enabled.
    #[must_use]
    pub fn defaults() -> Self {
        Self {
            providers: vec![
                DelegateProviderConfig {
                    name: "claude-cli".into(),
                    kind: "cli".into(),
                    enabled: true,
                    command: "claude".into(),
                    args: [
                        "-p",
                        "--output-format",
                        "stream-json",
                        "--verbose",
                        "--include-partial-messages",
                    ]
                    .map(String::from)
                    .to_vec(),
                    ..Default::default()
                },
                DelegateProviderConfig {
                    name: "codex-cli".into(),
                    kind: "cli".into(),
                    command: "codex".into(),
                    args: vec!["exec".into(), "--ephemeral".into(), "-".into()],
                    ..Default::default()
                },
                DelegateProviderConfig {
                    name: "kilo-cli".into(),
                    kind: "cli".into(),
                    command: "kilo".into(),
                    args: vec!["run".into()],
                    ..Default::default()
                },
                DelegateProviderConfig {
                    name: "anthropic".into(),
                    kind: "anthropic".into(),
                    billable: true,
                    model: "claude-sonnet-5-5".into(),
                    api_key_env: "ANTHROPIC_API_KEY".into(),
                    ..Default::default()
                },
                DelegateProviderConfig {
                    name: "ollama".into(),
                    kind: "ollama".into(),
                    model: "llama3.2".into(),
                    endpoint: "http://localhost:11434".into(),
                    ..Default::default()
                },
            ],
            chains: BTreeMap::new(),
        }
    }
}

fn is_zero(value: &i64) -> bool {
    *value == 0
}

#[cfg(test)]
#[path = "delegate_test.rs"]
mod delegate_test;
