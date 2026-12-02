//! Model portfolio dan operasi yang memeriksa peran serta aturan data.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::error::PortfolioError;
use crate::rules::{Action, Role, Status};

/// Batas menit untuk satu entri waktu (24 jam).
pub const MAX_MINUTES_PER_ENTRY: u32 = 24 * 60;

/// Satu proyek.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
}

/// Satu paket kerja. Dependensi selesai-ke-mulai hanya boleh ke paket di proyek yang sama.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkPackage {
    pub id: String,
    pub project: String,
    pub title: String,
    pub status: Status,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
}

/// Satu catatan waktu pada paket kerja.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeEntry {
    pub id: String,
    pub package: String,
    pub date: NaiveDate,
    pub minutes: u32,
    pub author: String,
}

/// Seluruh data portfolio.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Portfolio {
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub packages: Vec<WorkPackage>,
    #[serde(default)]
    pub entries: Vec<TimeEntry>,
}

impl Portfolio {
    /// Menemukan proyek berdasarkan ID.
    #[must_use]
    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    /// Menemukan paket kerja berdasarkan ID.
    #[must_use]
    pub fn package(&self, id: &str) -> Option<&WorkPackage> {
        self.packages.iter().find(|p| p.id == id)
    }

    /// Menambahkan proyek baru. Membutuhkan peran manager.
    ///
    /// # Errors
    ///
    /// Peran tidak cukup, ID kosong, atau ID sudah dipakai.
    pub fn add_project(&mut self, role: Role, id: &str, name: &str) -> Result<(), PortfolioError> {
        role.require(Action::ManageProject)?;
        check_id(id)?;
        if self.project(id).is_some() {
            return Err(PortfolioError::Duplicate {
                kind: "proyek",
                id: id.to_owned(),
            });
        }
        self.projects.push(Project {
            id: id.to_owned(),
            name: name.to_owned(),
        });
        Ok(())
    }

    /// Menambahkan paket kerja. Membutuhkan peran member atau manager.
    ///
    /// # Errors
    ///
    /// Peran tidak cukup, proyek tidak ada, ID duplikat, dependensi tidak valid,
    /// atau tanggal mulai setelah jatuh tempo.
    pub fn add_package(
        &mut self,
        role: Role,
        package: WorkPackage,
    ) -> Result<(), PortfolioError> {
        role.require(Action::Edit)?;
        check_id(&package.id)?;
        if self.project(&package.project).is_none() {
            return Err(PortfolioError::UnknownProject(package.project.clone()));
        }
        if self.package(&package.id).is_some() {
            return Err(PortfolioError::Duplicate {
                kind: "paket kerja",
                id: package.id.clone(),
            });
        }
        if let (Some(start), Some(due)) = (package.start, package.due) {
            if start > due {
                return Err(PortfolioError::InvalidDates {
                    id: package.id.clone(),
                    start,
                    due,
                });
            }
        }
        for dependency in &package.depends_on {
            if *dependency == package.id {
                return Err(PortfolioError::Cycle(vec![package.id.clone()]));
            }
            let same_project = self
                .package(dependency)
                .is_some_and(|dep| dep.project == package.project);
            if !same_project {
                return Err(PortfolioError::UnknownDependency {
                    package: package.id.clone(),
                    dependency: dependency.clone(),
                });
            }
        }
        self.packages.push(package);
        Ok(())
    }

    /// Mengubah status paket kerja. Membutuhkan peran member atau manager.
    ///
    /// # Errors
    ///
    /// Peran tidak cukup, paket tidak ada, atau transisi tidak diizinkan.
    pub fn set_status(&mut self, role: Role, id: &str, to: Status) -> Result<(), PortfolioError> {
        role.require(Action::ChangeStatus)?;
        let package = self
            .packages
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| PortfolioError::UnknownPackage(id.to_owned()))?;
        package.status = package.status.transition(to)?;
        Ok(())
    }

    /// Mencatat waktu pada paket kerja. Membutuhkan peran member atau manager.
    ///
    /// # Errors
    ///
    /// Peran tidak cukup, paket tidak ada, ID kosong, atau menit di luar 1 sampai 1440.
    pub fn log_time(&mut self, role: Role, entry: TimeEntry) -> Result<(), PortfolioError> {
        role.require(Action::LogTime)?;
        check_id(&entry.id)?;
        if self.package(&entry.package).is_none() {
            return Err(PortfolioError::UnknownPackage(entry.package.clone()));
        }
        if entry.minutes == 0 || entry.minutes > MAX_MINUTES_PER_ENTRY {
            return Err(PortfolioError::InvalidMinutes(entry.minutes));
        }
        if self.entries.iter().any(|e| e.id == entry.id) {
            return Err(PortfolioError::Duplicate {
                kind: "entri waktu",
                id: entry.id.clone(),
            });
        }
        self.entries.push(entry);
        Ok(())
    }
}

fn check_id(id: &str) -> Result<(), PortfolioError> {
    if id.trim().is_empty() {
        Err(PortfolioError::EmptyId)
    } else {
        Ok(())
    }
}

#[cfg(test)]
#[path = "model_test.rs"]
mod model_test;
