//! Impor paket kerja dari JSON atau CSV ke satu proyek.
//!
//! Aturan:
//! - Peran harus boleh mengubah paket (`member` atau `manager`).
//! - ID yang sudah ada dengan isi sama dicatat sebagai `unchanged`. Bila isinya berbeda, dicatat
//!   sebagai `conflicts` dan data yang ada tetap dipertahankan. Tidak ada penimpaan diam-diam.
//! - Dependensi boleh merujuk baris lain dalam berkas yang sama. Baris yang dependensinya tidak
//!   pernah bisa dipenuhi dicatat sebagai `rejected`.
//! - Kolom atau field yang tidak dikenal tidak dibuang diam-diam: namanya masuk `ignored_fields`.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use plaesy_domain_portfolio::{Action, Portfolio, PortfolioError, Role, Status, WorkPackage};
use serde::{Deserialize, Serialize};

use crate::csv;

const DATE_FORMAT: &str = "%Y-%m-%d";
const KNOWN_COLUMNS: [&str; 6] = ["id", "title", "status", "start", "due", "depends_on"];

/// Galat impor atau ekspor yang menghentikan seluruh operasi.
#[derive(Debug, thiserror::Error)]
pub enum ImportError {
    #[error(transparent)]
    Portfolio(#[from] PortfolioError),
    #[error("CSV tidak valid: {0}")]
    Csv(#[from] csv::CsvError),
    #[error("JSON tidak valid: {0}")]
    Json(#[from] serde_json::Error),
    #[error("kolom wajib {0} tidak ada di baris pertama CSV")]
    MissingColumn(&'static str),
}

/// Satu baris paket kerja mentah, sebelum divalidasi. Dipakai untuk JSON dan CSV.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RowInput {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub start: String,
    #[serde(default)]
    pub due: String,
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// Field yang tidak dikenal. Namanya dilaporkan, nilainya tidak disimpan.
    #[serde(flatten)]
    pub extra: BTreeMap<String, serde_json::Value>,
}

impl RowInput {
    /// Baris ekspor untuk satu paket kerja.
    #[must_use]
    pub fn from_package(package: &WorkPackage) -> Self {
        Self {
            id: package.id.clone(),
            title: package.title.clone(),
            status: package.status.label().to_owned(),
            start: date_text(package.start),
            due: date_text(package.due),
            depends_on: package.depends_on.clone(),
            extra: BTreeMap::new(),
        }
    }
}

/// Satu baris yang tidak masuk, atau konflik dengan data yang ada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    /// Nomor baris data, mulai dari 1 (tidak termasuk header CSV).
    pub row: usize,
    pub id: String,
    pub detail: String,
}

/// Hasil impor.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ImportReport {
    pub added: Vec<String>,
    pub unchanged: Vec<String>,
    pub conflicts: Vec<Issue>,
    pub rejected: Vec<Issue>,
    pub ignored_fields: Vec<String>,
}

/// Impor paket kerja dari teks CSV dengan header.
///
/// Kolom wajib: `id`, `title`, `status`. Kolom opsional: `start`, `due`, dan `depends_on`
/// (dipisah `;`). Kolom lain dicatat di `ignored_fields`.
///
/// # Errors
///
/// [`ImportError::Csv`], [`ImportError::MissingColumn`], atau galat portfolio yang menghentikan seluruh impor.
pub fn import_csv(
    portfolio: &mut Portfolio,
    role: Role,
    project: &str,
    text: &str,
) -> Result<ImportReport, ImportError> {
    let grid = csv::parse(text)?;
    let header = grid.first().ok_or(ImportError::MissingColumn("id"))?;
    let names: Vec<String> = header
        .iter()
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    let column = |name: &'static str| names.iter().position(|n| n == name);
    let id = column("id").ok_or(ImportError::MissingColumn("id"))?;
    let title = column("title").ok_or(ImportError::MissingColumn("title"))?;
    let status = column("status").ok_or(ImportError::MissingColumn("status"))?;
    let start = column("start");
    let due = column("due");
    let depends = column("depends_on");

    let rows: Vec<RowInput> = grid
        .iter()
        .skip(1)
        .map(|cells| {
            let cell = |index: Option<usize>| {
                index
                    .and_then(|i| cells.get(i))
                    .map(|v| v.trim().to_owned())
                    .unwrap_or_default()
            };
            let mut extra = BTreeMap::new();
            for (i, name) in names.iter().enumerate() {
                if !name.is_empty() && !KNOWN_COLUMNS.contains(&name.as_str()) {
                    let value = cells.get(i).cloned().unwrap_or_default();
                    extra.insert(name.clone(), serde_json::Value::String(value));
                }
            }
            RowInput {
                id: cell(Some(id)),
                title: cell(Some(title)),
                status: cell(Some(status)),
                start: cell(start),
                due: cell(due),
                depends_on: cell(depends)
                    .split(';')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned)
                    .collect(),
                extra,
            }
        })
        .collect();
    import_rows(portfolio, role, project, rows)
}

/// Impor paket kerja dari JSON berupa larik objek [`RowInput`].
///
/// # Errors
///
/// [`ImportError::Json`] bila JSON tidak valid, atau galat portfolio yang menghentikan seluruh impor.
pub fn import_json(
    portfolio: &mut Portfolio,
    role: Role,
    project: &str,
    text: &str,
) -> Result<ImportReport, ImportError> {
    let rows: Vec<RowInput> = serde_json::from_str(text)?;
    import_rows(portfolio, role, project, rows)
}

fn import_rows(
    portfolio: &mut Portfolio,
    role: Role,
    project: &str,
    rows: Vec<RowInput>,
) -> Result<ImportReport, ImportError> {
    role.require(Action::Edit)?;
    if portfolio.project(project).is_none() {
        return Err(PortfolioError::UnknownProject(project.to_owned()).into());
    }

    let mut report = ImportReport::default();
    let mut ignored: BTreeSet<String> = BTreeSet::new();
    let mut pending: Vec<(usize, WorkPackage)> = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        let number = index + 1;
        ignored.extend(row.extra.keys().cloned());
        match to_package(&row, project) {
            Err(detail) => report.rejected.push(Issue {
                row: number,
                id: row.id.clone(),
                detail,
            }),
            Ok(package) => match portfolio.package(&package.id) {
                Some(existing) if *existing == package => report.unchanged.push(package.id),
                Some(existing) => {
                    let fields = differing_fields(existing, &package);
                    report.conflicts.push(Issue {
                        row: number,
                        id: package.id.clone(),
                        detail: format!(
                            "ID sudah ada dengan isi berbeda ({}); data yang ada dipertahankan",
                            fields.join(", ")
                        ),
                    });
                }
                None => pending.push((number, package)),
            },
        }
    }

    // Tambahkan baris yang dependensinya sudah ada, berulang sampai tidak ada kemajuan.
    loop {
        let before = pending.len();
        let mut waiting = Vec::new();
        for (number, package) in std::mem::take(&mut pending) {
            let ready = package
                .depends_on
                .iter()
                .all(|dependency| portfolio.package(dependency).is_some());
            if !ready {
                waiting.push((number, package));
                continue;
            }
            let id = package.id.clone();
            match portfolio.add_package(role, package) {
                Ok(()) => report.added.push(id),
                Err(error) => report.rejected.push(Issue {
                    row: number,
                    id,
                    detail: error.to_string(),
                }),
            }
        }
        pending = waiting;
        if pending.len() == before {
            break;
        }
    }
    for (number, package) in pending {
        report.rejected.push(Issue {
            row: number,
            id: package.id,
            detail: "dependensi tidak ditemukan atau melingkar".to_owned(),
        });
    }

    report.ignored_fields = ignored.into_iter().collect();
    Ok(report)
}

fn to_package(row: &RowInput, project: &str) -> Result<WorkPackage, String> {
    let status = Status::parse(row.status.trim())
        .ok_or_else(|| format!("status tidak dikenal: {}", row.status.trim()))?;
    let start = parse_date(&row.start)?;
    let due = parse_date(&row.due)?;
    Ok(WorkPackage {
        id: row.id.trim().to_owned(),
        project: project.to_owned(),
        title: row.title.trim().to_owned(),
        status,
        start,
        due,
        depends_on: row
            .depends_on
            .iter()
            .map(|d| d.trim().to_owned())
            .filter(|d| !d.is_empty())
            .collect(),
    })
}

fn parse_date(text: &str) -> Result<Option<NaiveDate>, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(trimmed, DATE_FORMAT)
        .map(Some)
        .map_err(|_| format!("tanggal tidak valid (YYYY-MM-DD): {trimmed}"))
}

fn differing_fields(existing: &WorkPackage, incoming: &WorkPackage) -> Vec<&'static str> {
    let mut fields = Vec::new();
    if existing.title != incoming.title {
        fields.push("judul");
    }
    if existing.status != incoming.status {
        fields.push("status");
    }
    if existing.start != incoming.start {
        fields.push("mulai");
    }
    if existing.due != incoming.due {
        fields.push("jatuh tempo");
    }
    if existing.depends_on != incoming.depends_on {
        fields.push("dependensi");
    }
    if existing.project != incoming.project {
        fields.push("proyek");
    }
    fields
}

pub(crate) fn date_text(date: Option<NaiveDate>) -> String {
    date.map(|d| d.format(DATE_FORMAT).to_string())
        .unwrap_or_default()
}

#[cfg(test)]
#[path = "import_test.rs"]
mod import_test;
