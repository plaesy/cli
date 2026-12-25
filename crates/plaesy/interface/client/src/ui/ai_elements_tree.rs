//! Sumber dan pohon perubahan file untuk satu balasan. Dipisah dari `ai_elements.rs` agar berkas
//! komponen tidak makin panjang. Pohon dibangun dari daftar path; tidak ada data yang dibuat.

use dioxus::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// File yang dibaca agen dalam balasan ini, sebagai daftar sumber.
#[component]
pub fn Sources(items: Vec<String>) -> Element {
    rsx! {
        section { class: "{super::components::PANEL} text-sm", "aria-label": "Sumber",
            p { class: "font-medium leading-6", "Sumber" }
            ul { class: "mt-2 flex list-none flex-col gap-1 p-0 font-mono text-xs text-muted-foreground",
                for (index, item) in items.into_iter().enumerate() {
                    li { key: "{index}", class: "break-all", "{item}" }
                }
            }
        }
    }
}

/// Satu baris pohon file: kedalaman, nama, dan apakah folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    pub depth: usize,
    pub name: String,
    pub is_dir: bool,
}

/// Simpul folder: sub-folder dan file, keduanya terurut.
#[derive(Default)]
struct DirNode {
    dirs: BTreeMap<String, DirNode>,
    files: BTreeSet<String>,
}

impl DirNode {
    fn insert(&mut self, parts: &[&str]) {
        match parts {
            [] => {}
            [file] => {
                self.files.insert((*file).to_owned());
            }
            [dir, rest @ ..] => self.dirs.entry((*dir).to_owned()).or_default().insert(rest),
        }
    }

    fn flatten(&self, depth: usize, rows: &mut Vec<TreeRow>) {
        for (name, child) in &self.dirs {
            rows.push(TreeRow {
                depth,
                name: name.clone(),
                is_dir: true,
            });
            child.flatten(depth + 1, rows);
        }
        for name in &self.files {
            rows.push(TreeRow {
                depth,
                name: name.clone(),
                is_dir: false,
            });
        }
    }
}

/// Baris pohon untuk daftar path. Folder didahulukan di setiap tingkat. Pemisah `\` diubah menjadi
/// `/`, dan bagian kosong dilewati.
#[must_use]
pub fn tree_rows(paths: &[String]) -> Vec<TreeRow> {
    let mut root = DirNode::default();
    for path in paths {
        let normalized = path.replace('\\', "/");
        let parts: Vec<&str> = normalized
            .split('/')
            .filter(|part| !part.is_empty())
            .collect();
        root.insert(&parts);
    }
    let mut rows = Vec::new();
    root.flatten(0, &mut rows);
    rows
}

/// Perubahan file sebagai pohon. Folder diberi akhiran `/` dan dimajukan sesuai kedalaman.
#[component]
pub fn FileTree(paths: Vec<String>) -> Element {
    let rows = tree_rows(&paths);
    rsx! {
        section { class: "{super::components::PANEL} text-sm", "aria-label": "Perubahan file",
            p { class: "font-medium", "Perubahan file" }
            ul { class: "mt-2 flex list-none flex-col gap-0.5 p-0 font-mono text-xs",
                for (index, row) in rows.into_iter().enumerate() {
                    li {
                        key: "{index}",
                        class: if row.is_dir { "text-muted-foreground" } else { "" },
                        style: "padding-left: {row.depth * 14}px;",
                        if row.is_dir { "{row.name}/" } else { "{row.name}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_lists_folders_before_files_at_each_level() {
        let rows = tree_rows(&[
            "src/a.rs".to_owned(),
            "src/b/c.rs".to_owned(),
            "README.md".to_owned(),
        ]);
        let shape: Vec<(usize, &str, bool)> = rows
            .iter()
            .map(|r| (r.depth, r.name.as_str(), r.is_dir))
            .collect();
        assert_eq!(
            shape,
            vec![
                (0, "src", true),
                (1, "b", true),
                (2, "c.rs", false),
                (1, "a.rs", false),
                (0, "README.md", false),
            ]
        );
    }

    #[test]
    fn tree_accepts_windows_separators_and_skips_empty_parts() {
        let rows = tree_rows(&["sub\\x.txt".to_owned(), "//".to_owned()]);
        assert_eq!(
            rows,
            vec![
                TreeRow {
                    depth: 0,
                    name: "sub".into(),
                    is_dir: true
                },
                TreeRow {
                    depth: 1,
                    name: "x.txt".into(),
                    is_dir: false
                },
            ]
        );
    }
}
