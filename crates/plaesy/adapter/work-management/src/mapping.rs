//! Pemetaan status Plaesy ke status penyedia, dan tautan manual tugas ke item eksternal.

use crate::{config_error, WorkError};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Status tugas di Plaesy. Sama dengan nama folder status di `.plaesy/tasks/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlaesyStatus {
    Backlog,
    Doing,
    Review,
    Done,
}

impl PlaesyStatus {
    pub const ALL: [PlaesyStatus; 4] = [Self::Backlog, Self::Doing, Self::Review, Self::Done];

    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Doing => "doing",
            Self::Review => "review",
            Self::Done => "done",
        }
    }

    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.as_str() == text)
    }
}

impl fmt::Display for PlaesyStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Satu pasangan pemetaan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusPair {
    pub plaesy: PlaesyStatus,
    /// Nama status (ClickUp, Jira) atau ID status (OpenProject).
    pub external: String,
}

/// Peta satu-ke-satu antara status Plaesy dan status penyedia.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StatusMap {
    pairs: Vec<StatusPair>,
}

impl StatusMap {
    /// # Errors
    ///
    /// `Config` bila ada status Plaesy atau status penyedia yang muncul lebih dari sekali,
    /// atau status penyedia kosong.
    pub fn new(pairs: Vec<StatusPair>) -> Result<Self, WorkError> {
        let map = Self { pairs };
        map.validate()?;
        Ok(map)
    }

    /// Memeriksa peta. Dipanggil juga setelah deserialisasi, yang tidak melewati `new`.
    ///
    /// # Errors
    ///
    /// Lihat [`StatusMap::new`].
    pub fn validate(&self) -> Result<(), WorkError> {
        for (index, pair) in self.pairs.iter().enumerate() {
            if pair.external.trim().is_empty() {
                return Err(config_error("status penyedia dalam status_map kosong"));
            }
            for other in &self.pairs[..index] {
                if other.plaesy == pair.plaesy {
                    return Err(config_error("status Plaesy muncul dua kali di status_map"));
                }
                if other.external == pair.external {
                    return Err(config_error(
                        "status penyedia muncul dua kali di status_map",
                    ));
                }
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn pairs(&self) -> &[StatusPair] {
        &self.pairs
    }

    #[must_use]
    pub fn external_for(&self, status: PlaesyStatus) -> Option<&str> {
        self.pairs
            .iter()
            .find(|pair| pair.plaesy == status)
            .map(|pair| pair.external.as_str())
    }

    #[must_use]
    pub fn plaesy_for(&self, external: &str) -> Option<PlaesyStatus> {
        self.pairs
            .iter()
            .find(|pair| pair.external == external)
            .map(|pair| pair.plaesy)
    }
}

/// Tautan manual: satu tugas Plaesy ke satu item eksternal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Link {
    pub plaesy_task_id: String,
    pub external_id: String,
}

/// Kumpulan tautan. Satu tugas hanya boleh punya satu tautan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct LinkSet {
    links: Vec<Link>,
}

impl LinkSet {
    /// # Errors
    ///
    /// `Config` bila ID tugas Plaesy muncul dua kali.
    pub fn new(links: Vec<Link>) -> Result<Self, WorkError> {
        let set = Self { links };
        for (index, link) in set.links.iter().enumerate() {
            if set.links[..index]
                .iter()
                .any(|other| other.plaesy_task_id == link.plaesy_task_id)
            {
                return Err(config_error("tugas Plaesy ditautkan dua kali"));
            }
        }
        Ok(set)
    }

    #[must_use]
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    #[must_use]
    pub fn external_for(&self, plaesy_task_id: &str) -> Option<&str> {
        self.links
            .iter()
            .find(|link| link.plaesy_task_id == plaesy_task_id)
            .map(|link| link.external_id.as_str())
    }
}

#[cfg(test)]
#[path = "mapping_test.rs"]
mod mapping_test;
