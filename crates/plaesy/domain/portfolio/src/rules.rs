//! Peran, aksi, dan siklus status paket kerja.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::PortfolioError;

/// Peran yang dipakai saat memanggil operasi. Autentikasi identitas belum dicakup di sini.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Hanya membaca.
    Viewer,
    /// Mengubah paket kerja, status, dan mencatat waktu.
    Member,
    /// Semua aksi, termasuk membuat proyek.
    Manager,
}

/// Aksi yang diperiksa terhadap peran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Edit,
    ChangeStatus,
    LogTime,
    ManageProject,
}

impl Role {
    /// Nama peran untuk CLI dan pesan galat.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Viewer => "viewer",
            Self::Member => "member",
            Self::Manager => "manager",
        }
    }

    /// Membaca nama peran dari argumen CLI.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "viewer" => Some(Self::Viewer),
            "member" => Some(Self::Member),
            "manager" => Some(Self::Manager),
            _ => None,
        }
    }

    /// Apakah peran ini boleh melakukan `action`.
    #[must_use]
    pub fn allows(self, action: Action) -> bool {
        match action {
            Action::Edit | Action::ChangeStatus | Action::LogTime => {
                matches!(self, Self::Member | Self::Manager)
            }
            Action::ManageProject => matches!(self, Self::Manager),
        }
    }

    /// Memeriksa `action`, lalu mengembalikan galat bila peran tidak berhak.
    ///
    /// # Errors
    ///
    /// [`PortfolioError::Forbidden`] bila peran tidak boleh melakukan aksi itu.
    pub fn require(self, action: Action) -> Result<(), PortfolioError> {
        if self.allows(action) {
            Ok(())
        } else {
            Err(PortfolioError::Forbidden { role: self, action })
        }
    }
}

impl Action {
    /// Kata kerja untuk pesan galat.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Edit => "mengubah paket kerja",
            Self::ChangeStatus => "mengubah status",
            Self::LogTime => "mencatat waktu",
            Self::ManageProject => "membuat atau mengubah proyek",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Status paket kerja.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Status {
    Todo,
    InProgress,
    Done,
    Cancelled,
}

impl Status {
    /// Nama status untuk CLI, JSON, dan CSV.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Todo => "todo",
            Self::InProgress => "in-progress",
            Self::Done => "done",
            Self::Cancelled => "cancelled",
        }
    }

    /// Membaca nama status dari teks.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "todo" => Some(Self::Todo),
            "in-progress" => Some(Self::InProgress),
            "done" => Some(Self::Done),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    /// Apakah paket dengan status ini sudah selesai, tidak lagi dihitung terlambat.
    #[must_use]
    pub fn is_closed(self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }

    /// Memeriksa transisi `self` ke `to`. Transisi yang sama tidak diizinkan.
    ///
    /// Izin: todo ke in-progress atau cancelled; in-progress ke done, todo, atau cancelled;
    /// done ke in-progress (dibuka kembali); cancelled ke todo (dihidupkan kembali).
    ///
    /// # Errors
    ///
    /// [`PortfolioError::InvalidTransition`] bila transisi tidak diizinkan.
    pub fn transition(self, to: Status) -> Result<Status, PortfolioError> {
        use Status::{Cancelled, Done, InProgress, Todo};
        let allowed = matches!(
            (self, to),
            (Todo, InProgress)
                | (Todo, Cancelled)
                | (InProgress, Done)
                | (InProgress, Todo)
                | (InProgress, Cancelled)
                | (Done, InProgress)
                | (Cancelled, Todo)
        );
        if allowed {
            Ok(to)
        } else {
            Err(PortfolioError::InvalidTransition { from: self, to })
        }
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
#[path = "rules_test.rs"]
mod rules_test;
