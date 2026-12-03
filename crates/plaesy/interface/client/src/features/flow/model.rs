//! Model view flow untuk editor: modul, edge dari ekspresi input, dan validasi lokal sederhana.

use super::layout::{layout, LayoutError};

/// Satu modul di kanvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleView {
    pub id: String,
    pub kind: String,
    /// Nama operasi dari dokumen (mis. `billing.get_invoice`). Kosong bila tidak ada.
    pub operation: String,
    /// Pasangan (nama input, ekspresi sumber).
    pub inputs: Vec<(String, String)>,
}

/// Edge dari modul sumber ke modul tujuan, diturunkan dari ekspresi `mID.path`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

/// Masalah validasi lokal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalIssue {
    EmptyId,
    DuplicateId(String),
    UnknownSource {
        module: String,
        source: String,
    },
    /// Modul yang tidak bisa diurutkan topologis: ada siklus, atau modul bergantung padanya.
    Cycle(Vec<String>),
}

/// Edge dari ekspresi input yang berbentuk `mID.path`. `flow.input.x` tidak membuat edge.
#[must_use]
pub fn edges(modules: &[ModuleView]) -> Vec<Edge> {
    let mut out = Vec::new();
    for module in modules {
        for (_, expr) in &module.inputs {
            if let Some(source) = source_module(expr) {
                out.push(Edge {
                    from: source.to_owned(),
                    to: module.id.clone(),
                });
            }
        }
    }
    out
}

/// Validasi lokal: id tidak kosong, unik, dan setiap sumber `mID` ada di flow.
#[must_use]
pub fn validate(modules: &[ModuleView]) -> Vec<LocalIssue> {
    let mut issues = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for module in modules {
        if module.id.is_empty() {
            issues.push(LocalIssue::EmptyId);
        } else if !seen.insert(module.id.clone()) {
            issues.push(LocalIssue::DuplicateId(module.id.clone()));
        }
    }
    let ids: std::collections::BTreeSet<&str> = modules.iter().map(|m| m.id.as_str()).collect();
    for module in modules {
        for (_, expr) in &module.inputs {
            if let Some(source) = source_module(expr) {
                if !ids.contains(source) {
                    issues.push(LocalIssue::UnknownSource {
                        module: module.id.clone(),
                        source: source.to_owned(),
                    });
                }
            }
        }
    }
    // Tata letak menolak siklus. Galat lain (sumber tak dikenal, id ganda) sudah dilaporkan di atas.
    let layout_ids: Vec<String> = modules.iter().map(|m| m.id.clone()).collect();
    let layout_edges: Vec<(String, String)> = edges(modules)
        .into_iter()
        .map(|edge| (edge.from, edge.to))
        .collect();
    if let Err(LayoutError::Cycle(cycle)) = layout(&layout_ids, &layout_edges) {
        issues.push(LocalIssue::Cycle(cycle));
    }
    issues
}

/// Mengambil `mID` dari ekspresi `mID.path...`. `None` untuk ekspresi lain.
fn source_module(expr: &str) -> Option<&str> {
    let head = expr.trim().split('.').next()?;
    let digits = head.strip_prefix('m')?;
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit())).then_some(head)
}

/// Membaca dokumen `flow-ir/1` (JSON) menjadi nama flow dan daftar modul untuk tampilan.
///
/// Hanya `id`, `kind`, dan `inputs` bernilai teks yang dipakai. Field lain (branch, retry,
/// for_each) belum ditampilkan, sehingga edge dari `branches` dan `modules` belum terlihat.
///
/// # Errors
///
/// Mengembalikan pesan teks bila JSON tidak valid atau `modules` tidak ada.
pub fn modules_from_flow_json(text: &str) -> Result<(String, Vec<ModuleView>), String> {
    let doc: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let name = doc
        .get("name")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("flow")
        .to_owned();
    let modules = doc
        .get("modules")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "dokumen tidak punya daftar `modules`".to_owned())?;
    let views = modules
        .iter()
        .map(|m| {
            let id = m
                .get("id")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let kind = m
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let operation = m
                .get("operation")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_owned();
            let inputs = m
                .get("inputs")
                .and_then(serde_json::Value::as_object)
                .map(|obj| {
                    obj.iter()
                        .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_owned())))
                        .collect()
                })
                .unwrap_or_default();
            ModuleView {
                id,
                kind,
                operation,
                inputs,
            }
        })
        .collect();
    Ok((name, views))
}

/// Id modul berikutnya berbentuk `mN`, dengan N lebih besar dari setiap N yang sudah dipakai.
#[must_use]
pub fn next_module_id(modules: &[ModuleView]) -> String {
    let highest = modules
        .iter()
        .filter_map(|m| m.id.strip_prefix('m')?.parse::<u64>().ok())
        .max()
        .unwrap_or(0);
    format!("m{}", highest + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_real_kirim_faktur_document() {
        let text = include_str!("../../platform/web/kirim-faktur.json");
        let (name, modules) = modules_from_flow_json(text).expect("dokumen contoh valid");
        assert_eq!(name, "kirim-faktur");
        assert_eq!(modules.first().map(|m| m.id.as_str()), Some("m1"));
        assert_eq!(modules[0].kind, "action");
        assert!(modules[0]
            .inputs
            .iter()
            .any(|(k, v)| k == "id" && v == "flow.input.invoice_id"));
    }

    #[test]
    fn rejects_document_without_modules() {
        assert!(modules_from_flow_json("{\"name\":\"x\"}").is_err());
    }

    fn module(id: &str, inputs: &[(&str, &str)]) -> ModuleView {
        ModuleView {
            id: id.to_owned(),
            kind: "action".to_owned(),
            operation: String::new(),
            inputs: inputs
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
        }
    }

    #[test]
    fn edges_come_from_module_references_only() {
        let modules = vec![
            module("m1", &[("id", "flow.input.invoice_id")]),
            module("m2", &[("id", "m1.invoice.id")]),
        ];
        assert_eq!(
            edges(&modules),
            vec![Edge {
                from: "m1".into(),
                to: "m2".into()
            }]
        );
    }

    #[test]
    fn validate_flags_unknown_source_duplicates_and_empty_ids() {
        let modules = vec![
            module("m1", &[]),
            module("m1", &[("x", "m9.out")]),
            module("", &[]),
        ];
        let issues = validate(&modules);
        assert!(issues.contains(&LocalIssue::DuplicateId("m1".into())));
        assert!(issues.contains(&LocalIssue::EmptyId));
        assert!(issues.contains(&LocalIssue::UnknownSource {
            module: "m1".into(),
            source: "m9".into()
        }));
    }

    #[test]
    fn gap_ux_ui_005_siklus_dilaporkan_validasi() {
        let modules = vec![
            module("m1", &[]),
            module("m2", &[("x", "m3.out")]),
            module("m3", &[("x", "m2.out")]),
        ];
        let issues = validate(&modules);
        assert!(
            issues.iter().any(|issue| matches!(
                issue,
                LocalIssue::Cycle(ids) if ids.contains(&"m2".to_owned()) && ids.contains(&"m3".to_owned())
            )),
            "siklus m2 <-> m3 harus dilaporkan: {issues:?}"
        );
    }

    #[test]
    fn next_module_id_follows_the_highest_free_number() {
        assert_eq!(next_module_id(&[]), "m1");
        let modules = vec![module("m1", &[]), module("m3", &[]), module("x", &[])];
        assert_eq!(next_module_id(&modules), "m4");
    }

    #[test]
    fn validate_accepts_a_consistent_flow() {
        let modules = vec![module("m1", &[]), module("m2", &[("x", "m1.out")])];
        assert!(validate(&modules).is_empty());
    }
}
