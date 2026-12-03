//! Penjadwalan paket kerja dari dependensi selesai-ke-mulai dalam satu proyek.
//!
//! Aturan:
//! - Paket mulai paling cepat sehari setelah semua dependensinya selesai.
//! - Tanggal mulai sendiri hanya bergeser ke belakang, tidak pernah dimajukan.
//! - Durasi dipertahankan: `selesai = mulai + (jatuh tempo - tanggal mulai asli)`. Bila paket
//!   tidak punya tanggal mulai sendiri, durasinya nol, sehingga selesai sama dengan mulai.
//! - Paket tanpa tanggal mulai dan tanpa dependensi tidak punya jadwal; selesainya jatuh tempo.
//! - Keterlambatan adalah hari selesai dijadwalkan melewati jatuh tempo.
//! - Dependensi melingkar ditolak dengan daftar ID yang terlibat.

use std::collections::{BTreeMap, VecDeque};

use chrono::{Duration, NaiveDate};
use serde::Serialize;

use crate::error::PortfolioError;
use crate::model::{Portfolio, WorkPackage};

/// Hasil penjadwalan satu paket kerja.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Scheduled {
    pub id: String,
    pub start: Option<NaiveDate>,
    pub finish: Option<NaiveDate>,
    /// Berapa hari tanggal mulai digeser karena dependensi.
    pub shifted_days: i64,
    /// Berapa hari selesai dijadwalkan melewati jatuh tempo.
    pub late_days: i64,
}

/// Menghitung jadwal semua paket kerja proyek, dalam urutan kemunculan di data.
///
/// # Errors
///
/// [`PortfolioError::UnknownDependency`] bila dependensi tidak ada di proyek yang sama,
/// [`PortfolioError::Cycle`] bila ada siklus.
pub fn schedule(portfolio: &Portfolio, project: &str) -> Result<Vec<Scheduled>, PortfolioError> {
    let packages: Vec<&WorkPackage> = portfolio
        .packages
        .iter()
        .filter(|p| p.project == project)
        .collect();
    let order = topological_order(&packages)?;

    let mut finish: BTreeMap<&str, Option<NaiveDate>> = BTreeMap::new();
    let mut results: BTreeMap<&str, Scheduled> = BTreeMap::new();
    for index in order {
        let package = packages[index];
        let dependency_finish = package
            .depends_on
            .iter()
            .filter_map(|dep| finish.get(dep.as_str()).copied().flatten())
            .max();
        let earliest = dependency_finish.map(|f| f + Duration::days(1));
        let start = match (package.start, earliest) {
            (Some(own), Some(bound)) => Some(own.max(bound)),
            (Some(own), None) => Some(own),
            (None, bound) => bound,
        };
        let shifted_days = match (package.start, start) {
            (Some(own), Some(actual)) => (actual - own).num_days().max(0),
            _ => 0,
        };
        let duration = match (package.start, package.due) {
            (Some(s), Some(d)) => (d - s).num_days(),
            _ => 0,
        };
        let end = match start {
            Some(actual) => Some(actual + Duration::days(duration)),
            None => package.due,
        };
        let late_days = match (end, package.due) {
            (Some(e), Some(d)) => (e - d).num_days().max(0),
            _ => 0,
        };
        finish.insert(package.id.as_str(), end);
        results.insert(
            package.id.as_str(),
            Scheduled {
                id: package.id.clone(),
                start,
                finish: end,
                shifted_days,
                late_days,
            },
        );
    }

    Ok(packages
        .iter()
        .filter_map(|p| results.get(p.id.as_str()).cloned())
        .collect())
}

/// Urutan topologi (Kahn). Sisa node dengan derajat masuk > 0 membentuk siklus.
fn topological_order(packages: &[&WorkPackage]) -> Result<Vec<usize>, PortfolioError> {
    let index: BTreeMap<&str, usize> = packages
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id.as_str(), i))
        .collect();
    let count = packages.len();
    let mut indegree = vec![0usize; count];
    let mut dependents: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (i, package) in packages.iter().enumerate() {
        for dependency in &package.depends_on {
            let Some(&j) = index.get(dependency.as_str()) else {
                return Err(PortfolioError::UnknownDependency {
                    package: package.id.clone(),
                    dependency: dependency.clone(),
                });
            };
            indegree[i] += 1;
            dependents[j].push(i);
        }
    }

    let mut ready: VecDeque<usize> = (0..count).filter(|&i| indegree[i] == 0).collect();
    let mut order = Vec::with_capacity(count);
    while let Some(i) = ready.pop_front() {
        order.push(i);
        for &k in &dependents[i] {
            indegree[k] -= 1;
            if indegree[k] == 0 {
                ready.push_back(k);
            }
        }
    }

    if order.len() < count {
        let cycle = (0..count)
            .filter(|&i| indegree[i] > 0)
            .map(|i| packages[i].id.clone())
            .collect();
        return Err(PortfolioError::Cycle(cycle));
    }
    Ok(order)
}

#[cfg(test)]
#[path = "schedule_test.rs"]
mod schedule_test;
