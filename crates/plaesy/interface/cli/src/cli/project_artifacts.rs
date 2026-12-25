//! Artefak proyek untuk halaman web: ADR, spec, plan, dan registry fitur.
//!
//! Hanya membaca. Sumber: folder proyek di vault (`decisions/`, `spec/`, `plan/`) dan
//! `docs/platform/feature-registry.tsv` di repo. Path tidak pernah datang dari klien.

use std::fs;
use std::path::Path;

use plaesy_tasks::tasks::location::Location;
use serde::Serialize;

/// Relatif terhadap root repo.
pub const REGISTRY_PATH: &str = "docs/platform/feature-registry.tsv";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Decision {
    pub file: String,
    pub number: String,
    pub title: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub name: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Feature {
    pub id: String,
    pub track: String,
    pub capability: String,
    pub status: String,
    pub evidence: Vec<String>,
    pub notes: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Artifacts {
    pub decisions: Vec<Decision>,
    pub specs: Vec<Folder>,
    pub plans: Vec<Folder>,
    pub features: Vec<Feature>,
}

/// Membaca ADR bernomor. `file` harus berbentuk `NNNN-slug.md`; selain itu dilewati.
pub fn parse_adr(file: &str, text: &str) -> Option<Decision> {
    // Nama ADR: `NNNN-` lalu huruf. `2026-12-02-...` ditolak karena karakter ke-6 angka.
    let bytes = file.as_bytes();
    if bytes.len() < 6
        || !bytes[..4].iter().all(u8::is_ascii_digit)
        || bytes[4] != b'-'
        || !bytes[5].is_ascii_alphabetic()
    {
        return None;
    }
    let number = file[..4].to_owned();
    let title = text
        .lines()
        .find_map(|line| line.strip_prefix("# ADR "))
        .map(|rest| {
            rest.split_once(':')
                .map_or(rest, |(_, title)| title)
                .trim()
                .to_owned()
        })?;
    let status = text
        .lines()
        .find_map(|line| line.strip_prefix("- Status:"))
        .map(|value| {
            value
                .replace('*', "")
                .split(['(', '.'])
                .next()
                .unwrap_or("")
                .trim()
                .to_owned()
        })
        .unwrap_or_default();
    Some(Decision {
        file: file.to_owned(),
        number,
        title,
        status,
    })
}

/// Membaca registry fitur (TSV dengan header). Baris rusak dilewati.
pub fn parse_registry(text: &str) -> Vec<Feature> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            if cells.len() != 7 {
                return None;
            }
            Some(Feature {
                id: cells[0].to_owned(),
                track: cells[1].to_owned(),
                capability: cells[2].to_owned(),
                status: cells[3].to_owned(),
                evidence: cells[4]
                    .split(';')
                    .map(str::trim)
                    .filter(|e| !e.is_empty())
                    .map(str::to_owned)
                    .collect(),
                notes: cells[6].to_owned(),
            })
        })
        .collect()
}

/// Judul dari H1 pertama, atau nama folder bila tidak ada.
fn folder_title(text: &str, fallback: &str) -> String {
    text.lines()
        .find_map(|line| line.strip_prefix("# "))
        .map(|t| t.trim().to_owned())
        .unwrap_or_else(|| fallback.to_owned())
}

/// Daftar folder spec atau plan. Folder yang tidak bisa dibaca dilewati, bukan error.
fn list_folders(dir: &Path) -> Vec<Folder> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<Folder> = entries
        .filter_map(Result::ok)
        .filter(|entry| entry.path().is_dir())
        .map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let text = fs::read_to_string(entry.path().join("README.md")).unwrap_or_default();
            let title = folder_title(&text, &name);
            Folder { name, title }
        })
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Kumpulkan artefak dari folder yang diberikan. Folder yang tidak ada menghasilkan daftar kosong.
pub fn collect_from(plaesy_dir: &Path, repo_root: &Path) -> Artifacts {
    let mut decisions: Vec<Decision> = fs::read_dir(plaesy_dir.join("decisions"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            if !file.ends_with(".md") {
                return None;
            }
            let text = fs::read_to_string(entry.path()).ok()?;
            parse_adr(&file, &text)
        })
        .collect();
    decisions.sort_by(|a, b| a.file.cmp(&b.file));

    let features = fs::read_to_string(repo_root.join(REGISTRY_PATH))
        .map(|text| parse_registry(&text))
        .unwrap_or_default();

    Artifacts {
        decisions,
        specs: list_folders(&plaesy_dir.join("spec")),
        plans: list_folders(&plaesy_dir.join("plan")),
        features,
    }
}

/// `GET /v1/projects/current/artifacts`: ADR, spec, plan, dan registry fitur untuk proyek saat ini.
pub async fn get_artifacts() -> axum::response::Response {
    use axum::response::IntoResponse;

    let result = tokio::task::spawn_blocking(|| -> Result<Artifacts, String> {
        let cwd = std::env::current_dir().map_err(|error| error.to_string())?;
        let location: Location =
            plaesy_tasks::tasks::location::locate(&cwd).map_err(|error| error.to_string())?;
        Ok(collect_from(&location.plaesy_dir, &location.repo_root))
    })
    .await;

    match result {
        Ok(Ok(artifacts)) => axum::Json(artifacts).into_response(),
        Ok(Err(error)) => (
            axum::http::StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(serde_json::json!({ "error": error })),
        )
            .into_response(),
        Err(_) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            axum::Json(serde_json::json!({ "error": "join" })),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adr_title_and_plain_status() {
        let text =
            "# ADR 0010: Design IR\n\n- Status: diterima lewat delegasi owner (2026-11-21). x\n";
        let d = parse_adr("0010-design-ir.md", text).unwrap();
        assert_eq!(d.number, "0010");
        assert_eq!(d.title, "Design IR");
        assert_eq!(d.status, "diterima lewat delegasi owner");
    }

    #[test]
    fn strips_markup_from_status() {
        let text = "# ADR 0012: Tenant\n- Status: **diterima** (keputusan)\n";
        assert_eq!(
            parse_adr("0012-tenant.md", text).unwrap().status,
            "diterima"
        );
    }

    #[test]
    fn skips_non_adr_files() {
        assert!(parse_adr("2026-12-02-note.md", "# ADR 1: x\n").is_none());
        assert!(parse_adr("template.md", "# ADR NNNN: x\n").is_none());
    }

    #[test]
    fn parses_registry_rows_and_skips_broken_ones() {
        let text = "id\ttrack\tcapability\tstatus\tevidence\thermes_ref\tnotes\n\
T1.1\tLoop\tCatalog\tpartial\ta.rs;b/\tref\tnote\n\
broken\trow\n";
        let rows = parse_registry(text);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].evidence, vec!["a.rs", "b/"]);
        assert_eq!(rows[0].status, "partial");
    }

    #[test]
    fn collects_from_folders_and_tolerates_missing_ones() {
        let vault = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(vault.path().join("decisions")).unwrap();
        std::fs::write(
            vault.path().join("decisions/0001-a.md"),
            "# ADR 0001: Alpha\n- Status: diterima\n",
        )
        .unwrap();
        std::fs::create_dir_all(vault.path().join("spec/topic-a")).unwrap();
        std::fs::write(vault.path().join("spec/topic-a/README.md"), "# Topik A\n").unwrap();

        let out = collect_from(vault.path(), repo.path());
        assert_eq!(out.decisions.len(), 1);
        assert_eq!(out.decisions[0].title, "Alpha");
        assert_eq!(out.specs[0].title, "Topik A");
        assert!(out.plans.is_empty());
        assert!(out.features.is_empty());
    }
}
