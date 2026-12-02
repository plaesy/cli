//! Adapter manajemen kerja eksternal: ClickUp, Jira, dan OpenProject (ADR 0014).
//!
//! Adapter hanya membaca item dan mengirim status yang diminta secara eksplisit untuk tugas
//! yang sudah ditautkan. Store tugas Plaesy tetap sumber kebenaran. Tanpa `enabled = true`,
//! `WorkAdapter::new` gagal sebelum ada permintaan jaringan apa pun.

pub mod clickup;
pub mod config;
pub mod jira;
pub mod mapping;
pub mod openproject;

#[cfg(test)]
mod test_support;

use base64::Engine as _;
use plaesy_domain_identity::secrets::SecretStore;
use plaesy_service::port::http::{HttpClient, HttpRequest, Method};
use serde_json::Value;
use std::time::Duration;

pub use config::{Provider, WorkConfig};
pub use mapping::{Link, LinkSet, PlaesyStatus, StatusMap, StatusPair};

/// Satu item dari penyedia, sudah dipetakan ke bentuk yang dipakai Plaesy untuk tampilan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkItem {
    /// ID item di penyedia: ID tugas ClickUp, kunci Jira, atau ID work package OpenProject.
    pub external_id: String,
    pub title: String,
    /// Nilai status yang dipetakan: nama (ClickUp, Jira) atau ID (OpenProject).
    pub status_key: String,
    /// Teks status untuk tampilan.
    pub status_label: String,
    /// Status Plaesy hasil pemetaan. `None` bila status belum dipetakan; ini hanya tampilan.
    pub plaesy_status: Option<PlaesyStatus>,
    pub assignee: Option<String>,
}

/// Galat adapter. Pesan tidak memuat token: semua teks dari penyedia diredaksi lebih dulu.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WorkError {
    #[error("adapter manajemen kerja nonaktif; atur `enabled = true` untuk mengaktifkannya")]
    Disabled,
    #[error("konfigurasi tidak valid: {0}")]
    Config(String),
    #[error("tugas `{0}` belum ditautkan ke item eksternal")]
    NotLinked(String),
    #[error("status Plaesy `{0}` belum dipetakan ke status penyedia")]
    UnmappedStatus(PlaesyStatus),
    #[error("tidak ada transisi ke status `{0}` dari status item saat ini")]
    NoTransition(String),
    #[error("gagal menghubungi penyedia: {0}")]
    Transport(String),
    #[error("penyedia menjawab status {status}: {detail}")]
    Remote { status: u16, detail: String },
    #[error("balasan penyedia tidak dapat dibaca: {0}")]
    Parse(String),
}

/// Klien adapter untuk satu konfigurasi penyedia.
pub struct WorkAdapter<'a> {
    config: &'a WorkConfig,
    http: &'a dyn HttpClient,
    base: String,
    /// Nilai header `Authorization` lengkap. Tidak pernah ditampilkan.
    auth: String,
    secrets: SecretStore,
    timeout: Duration,
}

impl<'a> WorkAdapter<'a> {
    /// Membuat adapter. Token diberikan pemanggil; konfigurasi hanya menyimpan nama variabelnya.
    ///
    /// # Errors
    ///
    /// `Disabled` bila `enabled` bernilai false. `Config` bila konfigurasi atau token tidak valid.
    pub fn new(
        config: &'a WorkConfig,
        http: &'a dyn HttpClient,
        token: &str,
    ) -> Result<Self, WorkError> {
        if !config.enabled {
            return Err(WorkError::Disabled);
        }
        config.validate()?;
        if token.trim().is_empty() {
            return Err(config_error("token kosong"));
        }
        let auth = match config.provider {
            Provider::ClickUp => token.to_owned(),
            Provider::Jira => {
                let email = config
                    .email
                    .as_deref()
                    .ok_or_else(|| config_error("jira membutuhkan `email`"))?;
                basic(&format!("{email}:{token}"))
            }
            Provider::OpenProject => basic(&format!("apikey:{token}")),
        };
        let mut secrets = SecretStore::new();
        secrets.insert("token", token);
        secrets.insert("auth", &auth);
        Ok(Self {
            config,
            http,
            base: config.base_url.trim_end_matches('/').to_owned(),
            auth,
            secrets,
            timeout: Duration::from_secs(30),
        })
    }

    /// Membaca item dari container yang dikonfigurasi. Satu halaman; galat bila hasil terpotong.
    ///
    /// # Errors
    ///
    /// Galat transport, status non-2xx, atau balasan yang tidak dapat dibaca.
    pub fn list(&self) -> Result<Vec<WorkItem>, WorkError> {
        match self.config.provider {
            Provider::ClickUp => clickup::list(self),
            Provider::Jira => jira::list(self),
            Provider::OpenProject => openproject::list(self),
        }
    }

    /// Mengirim status Plaesy ke item yang ditautkan. Tidak ada permintaan jaringan bila tugas
    /// belum ditautkan atau status belum dipetakan.
    ///
    /// # Errors
    ///
    /// `NotLinked`, `UnmappedStatus`, `NoTransition`, atau galat penyedia.
    pub fn push_status(
        &self,
        links: &LinkSet,
        plaesy_task_id: &str,
        target: PlaesyStatus,
    ) -> Result<(), WorkError> {
        let external_id = links
            .external_for(plaesy_task_id)
            .ok_or_else(|| WorkError::NotLinked(plaesy_task_id.to_owned()))?;
        let key = self
            .config
            .status_map
            .external_for(target)
            .ok_or(WorkError::UnmappedStatus(target))?;
        match self.config.provider {
            Provider::ClickUp => clickup::push_status(self, external_id, key),
            Provider::Jira => jira::push_status(self, external_id, key),
            Provider::OpenProject => openproject::push_status(self, external_id, key),
        }
    }

    pub(crate) fn config(&self) -> &WorkConfig {
        self.config
    }

    /// Mengirim satu permintaan JSON. Status non-2xx menjadi `Remote` dengan detail yang diredaksi.
    pub(crate) fn request(
        &self,
        method: Method,
        path: &str,
        body: Option<String>,
    ) -> Result<String, WorkError> {
        let mut headers = vec![
            ("Authorization".to_owned(), self.auth.clone()),
            ("Accept".to_owned(), "application/json".to_owned()),
        ];
        if body.is_some() {
            headers.push(("Content-Type".to_owned(), "application/json".to_owned()));
        }
        let request = HttpRequest {
            method,
            url: format!("{}{path}", self.base),
            headers,
            body,
            timeout: self.timeout,
        };
        let response = self
            .http
            .send(&request)
            .map_err(|error| WorkError::Transport(self.redact(&error.0)))?;
        if (200..300).contains(&response.status) {
            return Ok(response.body);
        }
        let detail: String = self.redact(&response.body).chars().take(300).collect();
        Err(WorkError::Remote {
            status: response.status,
            detail,
        })
    }

    fn redact(&self, text: &str) -> String {
        self.secrets.redact_all(text)
    }
}

pub(crate) fn config_error(message: &str) -> WorkError {
    WorkError::Config(message.to_owned())
}

pub(crate) fn parse_json(text: &str) -> Result<Value, WorkError> {
    serde_json::from_str(text).map_err(|error| WorkError::Parse(error.to_string()))
}

pub(crate) fn str_field(value: &Value, key: &str) -> Result<String, WorkError> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or_else(|| WorkError::Parse(format!("field `{key}` tidak ada")))
}

fn basic(raw: &str) -> String {
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(raw)
    )
}

#[cfg(test)]
#[path = "lib_test.rs"]
mod lib_test;
