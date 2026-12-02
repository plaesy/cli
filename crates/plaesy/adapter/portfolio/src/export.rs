//! Ekspor paket kerja satu proyek sebagai CSV atau JSON. Format CSV dan JSON cocok dengan impor.

use plaesy_domain_portfolio::{Portfolio, PortfolioError, WorkPackage};

use crate::csv;
use crate::import::{date_text, ImportError, RowInput};

/// Kolom CSV ekspor, sama dengan yang dibaca impor.
const HEADER: &str = "id,title,status,start,due,depends_on";

/// Mengekspor paket kerja proyek sebagai CSV dengan header.
///
/// # Errors
///
/// [`ImportError::Portfolio`] bila proyek tidak ada.
pub fn export_csv(portfolio: &Portfolio, project: &str) -> Result<String, ImportError> {
    let packages = project_packages(portfolio, project)?;
    let mut out = String::from(HEADER);
    out.push('\n');
    for package in packages {
        let fields = [
            csv::escape(&package.id),
            csv::escape(&package.title),
            package.status.label().to_owned(),
            date_text(package.start),
            date_text(package.due),
            csv::escape(&package.depends_on.join(";")),
        ];
        out.push_str(&fields.join(","));
        out.push('\n');
    }
    Ok(out)
}

/// Mengekspor paket kerja proyek sebagai JSON berupa larik objek [`RowInput`].
///
/// # Errors
///
/// [`ImportError::Portfolio`] bila proyek tidak ada, atau [`ImportError::Json`] bila serialisasi gagal.
pub fn export_json(portfolio: &Portfolio, project: &str) -> Result<String, ImportError> {
    let rows: Vec<RowInput> = project_packages(portfolio, project)?
        .into_iter()
        .map(RowInput::from_package)
        .collect();
    let mut text = serde_json::to_string_pretty(&rows)?;
    text.push('\n');
    Ok(text)
}

fn project_packages<'a>(
    portfolio: &'a Portfolio,
    project: &str,
) -> Result<Vec<&'a WorkPackage>, ImportError> {
    if portfolio.project(project).is_none() {
        return Err(PortfolioError::UnknownProject(project.to_owned()).into());
    }
    Ok(portfolio
        .packages
        .iter()
        .filter(|p| p.project == project)
        .collect())
}
