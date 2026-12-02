//! Perintah edit dan riwayat undo/redo untuk `design-ir/1` (ADR 0010).
//!
//! Setiap perintah dijalankan pada salinan dokumen. Hasilnya harus lolos
//! [`validate`](super::validate::validate); bila tidak, dokumen asal tetap utuh.
//! Setiap perintah yang berhasil menghasilkan kebalikannya, dan kebalikan itulah
//! yang dipakai untuk undo. Redo memakai kebalikan dari undo.
//!
//! Cakupan: menambah, menghapus, dan memindahkan node dalam pohon halaman atau
//! komponen, serta mengubah field (`style.*`, `layout.*`, `width`, `text`, dan
//! sejenisnya). `id`, `type`, dan `children` tidak bisa diubah lewat `set`.

use serde_json::Value;
use thiserror::Error;

use super::validate::validate;
use super::{array, str_of};

/// Field yang tidak boleh diubah lewat [`Op::SetField`].
const STRUCTURAL_FIELDS: &[&str] = &["id", "type", "children"];

/// Satu perintah edit atas dokumen design-ir/1.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    /// Menambah `node` ke `parent` (id halaman, atau id frame) pada posisi `index`.
    AddNode {
        parent: String,
        index: usize,
        node: Value,
    },
    /// Menghapus node `id` beserta seluruh anaknya.
    RemoveNode { id: String },
    /// Memindahkan node `id` ke `parent` pada posisi `index` di daftar tujuan
    /// setelah node itu dilepas dari posisi lamanya.
    MoveNode {
        id: String,
        parent: String,
        index: usize,
    },
    /// Mengubah field bertitik `path` (mis. `style.fill`, `width`) pada node `id`.
    /// Nilai `null` menghapus field.
    SetField {
        id: String,
        path: String,
        value: Value,
    },
}

/// Galat perintah edit. Pesannya dalam bahasa Indonesia, sesuai konvensi IR lain.
#[derive(Debug, Error, PartialEq)]
pub enum EditError {
    /// Nama perintah tidak dikenal.
    #[error("perintah tidak dikenal: {0}")]
    Unknown(String),
    /// Bentuk JSON perintah tidak sesuai.
    #[error("perintah tidak valid: {0}")]
    BadOp(String),
    /// Node atau induk tidak ditemukan.
    #[error("node tidak ditemukan: {0}")]
    NotFound(String),
    /// Induk tidak boleh menampung node itu, atau perpindahan membuat siklus.
    #[error("induk tidak valid: {0}")]
    BadParent(String),
    /// Indeks di luar rentang daftar anak.
    #[error("indeks {index} di luar rentang 0..={max}")]
    IndexOutOfRange { index: usize, max: usize },
    /// Field struktural tidak boleh diubah.
    #[error("field {0} tidak boleh diubah")]
    Forbidden(String),
    /// Hasil perintah melanggar aturan semantik design-ir/1.
    #[error("perintah membuat dokumen tidak valid: {0:?}")]
    Invalid(Vec<String>),
    /// Tidak ada langkah undo.
    #[error("tidak ada yang bisa di-undo")]
    NothingToUndo,
    /// Tidak ada langkah redo.
    #[error("tidak ada yang bisa di-redo")]
    NothingToRedo,
}

impl Op {
    /// Membaca satu perintah dari JSON, misalnya `{"op":"set","id":"nd_x","path":"width","value":120}`.
    ///
    /// # Errors
    ///
    /// Nama perintah tidak dikenal, atau field wajib hilang atau bertipe salah.
    pub fn from_json(value: &Value) -> Result<Self, EditError> {
        let kind = str_of(value, "op")
            .ok_or_else(|| EditError::BadOp("field op wajib berupa string".into()))?;
        match kind {
            "add_node" => Ok(Self::AddNode {
                parent: field_str(value, kind, "parent")?,
                index: field_index(value, kind)?,
                node: value
                    .get("node")
                    .cloned()
                    .ok_or_else(|| EditError::BadOp(format!("{kind}: field node wajib")))?,
            }),
            "remove_node" => Ok(Self::RemoveNode {
                id: field_str(value, kind, "id")?,
            }),
            "move_node" => Ok(Self::MoveNode {
                id: field_str(value, kind, "id")?,
                parent: field_str(value, kind, "parent")?,
                index: field_index(value, kind)?,
            }),
            "set" => Ok(Self::SetField {
                id: field_str(value, kind, "id")?,
                path: field_str(value, kind, "path")?,
                value: value.get("value").cloned().unwrap_or(Value::Null),
            }),
            other => Err(EditError::Unknown(other.to_string())),
        }
    }
}

/// Membaca daftar perintah (JSON array) dengan urutan yang sama.
///
/// # Errors
///
/// Nilai bukan array, atau salah satu perintah tidak valid.
pub fn parse_ops(value: &Value) -> Result<Vec<Op>, EditError> {
    value
        .as_array()
        .ok_or_else(|| EditError::BadOp("daftar perintah harus berupa array".into()))?
        .iter()
        .map(Op::from_json)
        .collect()
}

fn field_str(value: &Value, op: &str, key: &str) -> Result<String, EditError> {
    str_of(value, key)
        .map(str::to_string)
        .ok_or_else(|| EditError::BadOp(format!("{op}: field {key} wajib berupa string")))
}

fn field_index(value: &Value, op: &str) -> Result<usize, EditError> {
    value
        .get("index")
        .and_then(Value::as_u64)
        .and_then(|i| usize::try_from(i).ok())
        .ok_or_else(|| EditError::BadOp(format!("{op}: field index wajib bilangan bulat")))
}

/// Menerapkan `op` pada `doc`. Mengembalikan kebalikannya bila berhasil.
///
/// Dokumen hanya berubah bila hasilnya lolos validasi semantik.
///
/// # Errors
///
/// Perintah tidak bisa dijalankan, atau hasilnya melanggar aturan design-ir/1.
pub fn apply(doc: &mut Value, op: &Op) -> Result<Op, EditError> {
    let mut next = doc.clone();
    let inverse = apply_unchecked(&mut next, op)?;
    let errors = validate(&next);
    if !errors.is_empty() {
        return Err(EditError::Invalid(errors));
    }
    *doc = next;
    Ok(inverse)
}

/// Riwayat edit dengan undo dan redo. Dokumen awal harus sudah valid.
#[derive(Debug, Clone)]
pub struct History {
    doc: Value,
    undo: Vec<Op>,
    redo: Vec<Op>,
}

impl History {
    /// Membungkus dokumen valid dengan riwayat kosong.
    ///
    /// # Errors
    ///
    /// Dokumen tidak lolos validasi semantik.
    pub fn new(doc: Value) -> Result<Self, EditError> {
        let errors = validate(&doc);
        if !errors.is_empty() {
            return Err(EditError::Invalid(errors));
        }
        Ok(Self {
            doc,
            undo: Vec::new(),
            redo: Vec::new(),
        })
    }

    /// Dokumen saat ini.
    #[must_use]
    pub fn doc(&self) -> &Value {
        &self.doc
    }

    /// Mengambil dokumen dan membuang riwayatnya.
    #[must_use]
    pub fn into_doc(self) -> Value {
        self.doc
    }

    /// Apakah ada langkah undo.
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    /// Apakah ada langkah redo.
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Menjalankan `op` dan mencatatnya. Perintah baru menghapus riwayat redo.
    ///
    /// # Errors
    ///
    /// Lihat [`apply`]. Dokumen dan riwayat tidak berubah bila gagal.
    pub fn apply(&mut self, op: &Op) -> Result<(), EditError> {
        let inverse = apply(&mut self.doc, op)?;
        self.undo.push(inverse);
        self.redo.clear();
        Ok(())
    }

    /// Membatalkan satu langkah.
    ///
    /// # Errors
    ///
    /// Tidak ada langkah undo.
    pub fn undo(&mut self) -> Result<(), EditError> {
        let inverse = self.undo.last().cloned().ok_or(EditError::NothingToUndo)?;
        let forward = apply(&mut self.doc, &inverse)?;
        self.undo.pop();
        self.redo.push(forward);
        Ok(())
    }

    /// Mengulang satu langkah yang dibatalkan.
    ///
    /// # Errors
    ///
    /// Tidak ada langkah redo.
    pub fn redo(&mut self) -> Result<(), EditError> {
        let forward = self.redo.last().cloned().ok_or(EditError::NothingToRedo)?;
        let inverse = apply(&mut self.doc, &forward)?;
        self.redo.pop();
        self.undo.push(inverse);
        Ok(())
    }
}

fn apply_unchecked(doc: &mut Value, op: &Op) -> Result<Op, EditError> {
    match op {
        Op::AddNode {
            parent,
            index,
            node,
        } => {
            let id = str_of(node, "id")
                .ok_or_else(|| EditError::BadOp("node.id wajib berupa string".into()))?
                .to_string();
            if find_node(doc, &id).is_some() {
                return Err(EditError::BadOp(format!("id {id} sudah dipakai")));
            }
            check_owner(doc, parent, Some(node))?;
            ensure_list(doc, parent);
            insert_node(doc, parent, *index, node.clone())?;
            Ok(Op::RemoveNode { id })
        }
        Op::RemoveNode { id } => {
            let (parent, index, node) = take_node(doc, id)?;
            Ok(Op::AddNode {
                parent,
                index,
                node,
            })
        }
        Op::MoveNode { id, parent, index } => {
            let moved = find_node(doc, id)
                .ok_or_else(|| EditError::NotFound(id.clone()))?
                .clone();
            if subtree_contains(&moved, parent) {
                return Err(EditError::BadParent(format!(
                    "{id} tidak bisa dipindah ke dalam dirinya sendiri"
                )));
            }
            check_owner(doc, parent, Some(&moved))?;
            ensure_list(doc, parent);
            let (old_parent, old_index, node) = take_node(doc, id)?;
            insert_node(doc, parent, *index, node)?;
            Ok(Op::MoveNode {
                id: id.clone(),
                parent: old_parent,
                index: old_index,
            })
        }
        Op::SetField { id, path, value } => {
            check_path(path)?;
            let mut old: Option<Value> = None;
            let mut applied = false;
            visit_nodes(doc, &mut |node: &mut Value| {
                if str_of(node, "id") != Some(id.as_str()) {
                    return false;
                }
                old = Some(get_path(node, path).cloned().unwrap_or(Value::Null));
                applied = set_path(node, path, value.clone());
                true
            });
            let old = old.ok_or_else(|| EditError::NotFound(id.clone()))?;
            if !applied {
                return Err(EditError::BadOp(format!(
                    "path {path} tidak bisa dibuat pada {id}"
                )));
            }
            Ok(Op::SetField {
                id: id.clone(),
                path: path.clone(),
                value: old,
            })
        }
    }
}

/// Memastikan `owner` boleh menampung `node`. Halaman hanya menerima frame, dan
/// node hanya menerima anak bila tipenya `frame`.
fn check_owner(doc: &Value, owner: &str, node: Option<&Value>) -> Result<(), EditError> {
    let node_kind = node.and_then(|n| str_of(n, "type")).unwrap_or("");
    if array(doc, "pages")
        .iter()
        .any(|page| str_of(page, "id") == Some(owner))
    {
        return if node_kind == "frame" {
            Ok(())
        } else {
            Err(EditError::BadParent(format!(
                "halaman {owner} hanya menerima frame"
            )))
        };
    }
    match find_node(doc, owner) {
        Some(parent) if str_of(parent, "type") == Some("frame") => Ok(()),
        Some(_) => Err(EditError::BadParent(format!("{owner} bukan frame"))),
        None => Err(EditError::NotFound(owner.to_string())),
    }
}

fn check_path(path: &str) -> Result<(), EditError> {
    let segments: Vec<&str> = path.split('.').collect();
    if segments.iter().any(|s| s.is_empty()) {
        return Err(EditError::BadOp(format!("path tidak valid: {path:?}")));
    }
    if STRUCTURAL_FIELDS.contains(&segments[0]) {
        return Err(EditError::Forbidden(segments[0].to_string()));
    }
    Ok(())
}

fn get_path<'a>(node: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(node, |current, segment| current.get(segment))
}

/// Menulis `value` ke `path`, membuat objek perantara bila perlu. Mengembalikan
/// `false` bila ada segmen perantara yang bukan objek.
fn set_path(node: &mut Value, path: &str, value: Value) -> bool {
    let segments: Vec<&str> = path.split('.').collect();
    let mut current = node;
    let last = segments.len() - 1;
    for segment in &segments[..last] {
        let Some(object) = current.as_object_mut() else {
            return false;
        };
        current = object
            .entry((*segment).to_string())
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
    }
    let Some(object) = current.as_object_mut() else {
        return false;
    };
    let key = segments[last].to_string();
    if value.is_null() {
        object.remove(&key);
    } else {
        object.insert(key, value);
    }
    true
}

fn subtree_contains(node: &Value, id: &str) -> bool {
    str_of(node, "id") == Some(id)
        || array(node, "children")
            .iter()
            .any(|child| subtree_contains(child, id))
}

fn find_node<'a>(doc: &'a Value, id: &str) -> Option<&'a Value> {
    for page in array(doc, "pages") {
        for frame in array(page, "frames") {
            if let Some(found) = find_in(frame, id) {
                return Some(found);
            }
        }
    }
    for component in array(doc, "components") {
        if let Some(found) = component.get("root").and_then(|root| find_in(root, id)) {
            return Some(found);
        }
    }
    None
}

fn find_in<'a>(node: &'a Value, id: &str) -> Option<&'a Value> {
    if str_of(node, "id") == Some(id) {
        return Some(node);
    }
    array(node, "children")
        .iter()
        .find_map(|child| find_in(child, id))
}

type ListVisitor<'a> = dyn FnMut(&str, &mut Vec<Value>) -> bool + 'a;
type NodeVisitor<'a> = dyn FnMut(&mut Value) -> bool + 'a;

/// Mengunjungi setiap daftar anak (`pages[].frames` dan `children`), dengan id
/// pemiliknya. Berhenti saat `f` mengembalikan `true`.
fn visit_lists(doc: &mut Value, f: &mut ListVisitor<'_>) -> bool {
    if let Some(pages) = doc.get_mut("pages").and_then(Value::as_array_mut) {
        for page in pages.iter_mut() {
            let page_id = str_of(page, "id").unwrap_or("").to_string();
            if let Some(frames) = page.get_mut("frames").and_then(Value::as_array_mut) {
                if f(&page_id, &mut *frames) {
                    return true;
                }
                for frame in frames.iter_mut() {
                    if visit_list_node(frame, f) {
                        return true;
                    }
                }
            }
        }
    }
    if let Some(components) = doc.get_mut("components").and_then(Value::as_array_mut) {
        for component in components.iter_mut() {
            if let Some(root) = component.get_mut("root") {
                if visit_list_node(root, f) {
                    return true;
                }
            }
        }
    }
    false
}

fn visit_list_node(node: &mut Value, f: &mut ListVisitor<'_>) -> bool {
    let id = str_of(node, "id").unwrap_or("").to_string();
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        if f(&id, &mut *children) {
            return true;
        }
        for child in children.iter_mut() {
            if visit_list_node(child, f) {
                return true;
            }
        }
    }
    false
}

/// Mengunjungi setiap node pohon halaman dan komponen. Berhenti saat `f` mengembalikan `true`.
fn visit_nodes(doc: &mut Value, f: &mut NodeVisitor<'_>) -> bool {
    if let Some(pages) = doc.get_mut("pages").and_then(Value::as_array_mut) {
        for page in pages.iter_mut() {
            if let Some(frames) = page.get_mut("frames").and_then(Value::as_array_mut) {
                for frame in frames.iter_mut() {
                    if visit_node(frame, f) {
                        return true;
                    }
                }
            }
        }
    }
    if let Some(components) = doc.get_mut("components").and_then(Value::as_array_mut) {
        for component in components.iter_mut() {
            if let Some(root) = component.get_mut("root") {
                if visit_node(root, f) {
                    return true;
                }
            }
        }
    }
    false
}

fn visit_node(node: &mut Value, f: &mut NodeVisitor<'_>) -> bool {
    if f(&mut *node) {
        return true;
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children.iter_mut() {
            if visit_node(child, f) {
                return true;
            }
        }
    }
    false
}

/// Menambah daftar `children` (atau `frames` untuk halaman) bila belum ada.
fn ensure_list(doc: &mut Value, owner: &str) {
    if let Some(pages) = doc.get_mut("pages").and_then(Value::as_array_mut) {
        for page in pages.iter_mut() {
            if str_of(page, "id") == Some(owner) {
                if let Some(object) = page.as_object_mut() {
                    object
                        .entry("frames")
                        .or_insert_with(|| Value::Array(Vec::new()));
                }
                return;
            }
        }
    }
    visit_nodes(doc, &mut |node: &mut Value| {
        if str_of(node, "id") != Some(owner) {
            return false;
        }
        if let Some(object) = node.as_object_mut() {
            object
                .entry("children")
                .or_insert_with(|| Value::Array(Vec::new()));
        }
        true
    });
}

fn insert_node(doc: &mut Value, owner: &str, index: usize, node: Value) -> Result<(), EditError> {
    let mut pending = Some(node);
    let mut outcome = Err(EditError::NotFound(owner.to_string()));
    visit_lists(doc, &mut |list_owner: &str, list: &mut Vec<Value>| {
        if list_owner != owner {
            return false;
        }
        outcome = if index > list.len() {
            Err(EditError::IndexOutOfRange {
                index,
                max: list.len(),
            })
        } else {
            if let Some(value) = pending.take() {
                list.insert(index, value);
            }
            Ok(())
        };
        true
    });
    outcome
}

/// Melepas node `id` dari daftarnya. Mengembalikan induk, indeks lama, dan node.
fn take_node(doc: &mut Value, id: &str) -> Result<(String, usize, Value), EditError> {
    let mut found: Option<(String, usize, Value)> = None;
    visit_lists(doc, &mut |owner: &str, list: &mut Vec<Value>| {
        match list.iter().position(|node| str_of(node, "id") == Some(id)) {
            Some(position) => {
                let node = list.remove(position);
                found = Some((owner.to_string(), position, node));
                true
            }
            None => false,
        }
    });
    found.ok_or_else(|| EditError::NotFound(id.to_string()))
}

#[cfg(test)]
#[path = "edit_test.rs"]
mod edit_test;
