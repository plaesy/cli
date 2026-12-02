//! Konfigurasi adapter. Nilai token tidak pernah disimpan di sini; `token_env` hanya menyebut
//! nama variabel environment yang dibaca pemanggil.

use crate::mapping::StatusMap;
use crate::{config_error, WorkError};
use serde::{Deserialize, Serialize};

/// Penyedia yang didukung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    ClickUp,
    Jira,
    OpenProject,
}

/// Konfigurasi satu koneksi ke penyedia.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkConfig {
    /// Opt-in eksplisit. Bernilai false secara default.
    #[serde(default)]
    pub enabled: bool,
    pub provider: Provider,
    /// Origin penyedia tanpa path, misalnya `https://api.clickup.com` atau `https://acme.atlassian.net`.
    pub base_url: String,
    /// ClickUp: ID list. Jira: kunci project. OpenProject: ID project.
    pub container: String,
    /// Nama variabel environment yang berisi token.
    pub token_env: String,
    /// Email akun Jira Cloud untuk autentikasi Basic. Wajib untuk Jira.
    #[serde(default)]
    pub email: Option<String>,
    /// Pemetaan status Plaesy ke status penyedia.
    pub status_map: StatusMap,
}

impl WorkConfig {
    /// Memeriksa konfigurasi tanpa jaringan.
    ///
    /// # Errors
    ///
    /// `Config` bila origin, container, nama variabel token, email, atau peta status tidak valid.
    pub fn validate(&self) -> Result<(), WorkError> {
        let origin = self.base_url.trim_end_matches('/');
        let rest = origin
            .strip_prefix("https://")
            .or_else(|| origin.strip_prefix("http://"))
            .ok_or_else(|| config_error("base_url harus diawali http:// atau https://"))?;
        if rest.is_empty() || rest.contains('/') || rest.contains(char::is_whitespace) {
            return Err(config_error("base_url harus berupa origin tanpa path"));
        }
        if !is_segment(&self.container) {
            return Err(config_error(
                "container hanya boleh berisi huruf, angka, `-`, dan `_`",
            ));
        }
        if self.token_env.trim().is_empty() {
            return Err(config_error("token_env kosong"));
        }
        if self.provider == Provider::Jira && self.email.as_deref().unwrap_or("").is_empty() {
            return Err(config_error("jira membutuhkan `email`"));
        }
        self.status_map.validate()?;
        if self.provider == Provider::OpenProject
            && self
                .status_map
                .pairs()
                .iter()
                .any(|pair| !is_numeric(&pair.external))
        {
            return Err(config_error(
                "openproject: nilai status_map harus ID status berupa angka",
            ));
        }
        Ok(())
    }
}

/// Segmen path yang aman: huruf, angka, `-`, dan `_`. Dipakai untuk ID dan kunci yang masuk ke URL.
pub(crate) fn is_segment(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn is_numeric(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
pub(crate) fn sample(provider: Provider) -> WorkConfig {
    use crate::mapping::{PlaesyStatus, StatusPair};
    let status = |plaesy, external: &str| StatusPair {
        plaesy,
        external: external.to_owned(),
    };
    let (container, status_map) = match provider {
        Provider::ClickUp => (
            "900100",
            vec![
                status(PlaesyStatus::Doing, "in progress"),
                status(PlaesyStatus::Done, "complete"),
            ],
        ),
        Provider::Jira => (
            "OPS",
            vec![
                status(PlaesyStatus::Doing, "In Progress"),
                status(PlaesyStatus::Done, "Done"),
            ],
        ),
        Provider::OpenProject => (
            "42",
            vec![
                status(PlaesyStatus::Doing, "7"),
                status(PlaesyStatus::Done, "12"),
            ],
        ),
    };
    WorkConfig {
        enabled: true,
        provider,
        base_url: "https://example.invalid".to_owned(),
        container: container.to_owned(),
        token_env: "PLAESY_WORK_TOKEN".to_owned(),
        email: Some("bot@example.invalid".to_owned()),
        status_map: StatusMap::new(status_map).expect("sampel status_map valid"),
    }
}
