//! Rekap per proyek: jumlah per status, paket yang lewat tempo, dan total waktu.

use std::collections::BTreeMap;

use chrono::NaiveDate;
use serde::Serialize;

use crate::error::PortfolioError;
use crate::model::Portfolio;

/// Rekap satu proyek pada tanggal tertentu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectReport {
    pub project: String,
    pub as_of: NaiveDate,
    /// Jumlah paket per label status (`todo`, `in-progress`, `done`, `cancelled`).
    pub by_status: BTreeMap<&'static str, usize>,
    /// ID paket yang jatuh temponya sebelum `as_of` dan belum selesai.
    pub overdue: Vec<String>,
    /// Total menit dari seluruh entri waktu paket proyek ini.
    pub minutes_logged: u64,
    /// Menit per paket yang punya entri waktu.
    pub minutes_by_package: BTreeMap<String, u64>,
}

/// Menyusun rekap proyek.
///
/// # Errors
///
/// [`PortfolioError::UnknownProject`] bila proyek tidak ada.
pub fn project_report(
    portfolio: &Portfolio,
    project: &str,
    as_of: NaiveDate,
) -> Result<ProjectReport, PortfolioError> {
    if portfolio.project(project).is_none() {
        return Err(PortfolioError::UnknownProject(project.to_owned()));
    }
    let packages: Vec<_> = portfolio
        .packages
        .iter()
        .filter(|p| p.project == project)
        .collect();

    let mut by_status: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut overdue = Vec::new();
    for package in &packages {
        *by_status.entry(package.status.label()).or_insert(0) += 1;
        if let Some(due) = package.due {
            if due < as_of && !package.status.is_closed() {
                overdue.push(package.id.clone());
            }
        }
    }

    let mut minutes_by_package: BTreeMap<String, u64> = BTreeMap::new();
    for entry in &portfolio.entries {
        if packages.iter().any(|p| p.id == entry.package) {
            *minutes_by_package.entry(entry.package.clone()).or_insert(0) +=
                u64::from(entry.minutes);
        }
    }
    let minutes_logged = minutes_by_package.values().sum();

    Ok(ProjectReport {
        project: project.to_owned(),
        as_of,
        by_status,
        overdue,
        minutes_logged,
        minutes_by_package,
    })
}

#[cfg(test)]
#[path = "report_test.rs"]
mod report_test;
