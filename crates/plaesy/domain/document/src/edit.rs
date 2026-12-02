//! Perintah edit dan riwayat undo/redo untuk [`Document`].
//!
//! Perintah memakai indeks blok, bukan id, karena model dokumen tidak punya id.
//! Setiap perintah dijalankan pada salinan. Hasilnya harus lolos [`validate`].
//! Bila gagal, dokumen asal tetap utuh. Perintah yang berhasil mengembalikan
//! kebalikannya untuk undo.

use serde_json::Value;
use thiserror::Error;

use crate::{validate, Block, Cell, Document, Paragraph, ParagraphStyle, Run, Table};

/// Satu perintah edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Op {
    /// Menyisipkan `block` pada `index`. `index` boleh sama dengan jumlah blok (tambah di akhir).
    InsertBlock { index: usize, block: Block },
    /// Menghapus blok pada `index`.
    RemoveBlock { index: usize },
    /// Mengubah gaya paragraf pada `index`.
    SetStyle { index: usize, style: ParagraphStyle },
    /// Mengganti isi paragraf pada `index`.
    SetRuns { index: usize, runs: Vec<Run> },
    /// Mengganti isi sel (`row`, `col`) pada tabel di `index`.
    SetCell {
        index: usize,
        row: usize,
        col: usize,
        runs: Vec<Run>,
    },
}

/// Galat perintah edit.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum EditError {
    /// Nama perintah tidak dikenal.
    #[error("perintah tidak dikenal: {0}")]
    Unknown(String),
    /// Bentuk JSON perintah tidak sesuai.
    #[error("perintah tidak valid: {0}")]
    BadOp(String),
    /// Indeks blok di luar rentang.
    #[error("indeks blok {index} di luar rentang 0..={max}")]
    IndexOutOfRange { index: usize, max: usize },
    /// Blok pada indeks itu bukan paragraf.
    #[error("blok {0} bukan paragraf")]
    NotParagraph(usize),
    /// Blok pada indeks itu bukan tabel.
    #[error("blok {0} bukan tabel")]
    NotTable(usize),
    /// Sel di luar ukuran tabel.
    #[error("sel {row}:{col} di luar tabel")]
    CellOutOfRange { row: usize, col: usize },
    /// Hasil perintah melanggar aturan model.
    #[error("perintah membuat dokumen tidak valid: {0:?}")]
    Invalid(Vec<String>),
    /// Tidak ada langkah undo.
    #[error("tidak ada yang bisa di-undo")]
    NothingToUndo,
    /// Tidak ada langkah redo.
    #[error("tidak ada yang bisa di-redo")]
    NothingToRedo,
}

/// Menerapkan `op` pada `doc` dan mengembalikan kebalikannya.
///
/// # Errors
///
/// Indeks salah, jenis blok tidak cocok, atau hasilnya melanggar [`validate`].
pub fn apply(doc: &mut Document, op: &Op) -> Result<Op, EditError> {
    let mut next = doc.clone();
    let inverse = apply_unchecked(&mut next, op)?;
    let errors = validate(&next);
    if !errors.is_empty() {
        return Err(EditError::Invalid(errors));
    }
    *doc = next;
    Ok(inverse)
}

fn apply_unchecked(doc: &mut Document, op: &Op) -> Result<Op, EditError> {
    let len = doc.blocks.len();
    match op {
        Op::InsertBlock { index, block } => {
            if *index > len {
                return Err(EditError::IndexOutOfRange {
                    index: *index,
                    max: len,
                });
            }
            doc.blocks.insert(*index, block.clone());
            Ok(Op::RemoveBlock { index: *index })
        }
        Op::RemoveBlock { index } => {
            let block = doc
                .blocks
                .get(*index)
                .cloned()
                .ok_or(EditError::IndexOutOfRange {
                    index: *index,
                    max: len.saturating_sub(1),
                })?;
            doc.blocks.remove(*index);
            Ok(Op::InsertBlock {
                index: *index,
                block,
            })
        }
        Op::SetStyle { index, style } => {
            let paragraph = paragraph_mut(doc, *index)?;
            let old = paragraph.style;
            paragraph.style = *style;
            Ok(Op::SetStyle {
                index: *index,
                style: old,
            })
        }
        Op::SetRuns { index, runs } => {
            let paragraph = paragraph_mut(doc, *index)?;
            let old = std::mem::replace(&mut paragraph.runs, runs.clone());
            Ok(Op::SetRuns {
                index: *index,
                runs: old,
            })
        }
        Op::SetCell {
            index,
            row,
            col,
            runs,
        } => {
            let cell = cell_mut(doc, *index, *row, *col)?;
            let old = std::mem::replace(&mut cell.runs, runs.clone());
            Ok(Op::SetCell {
                index: *index,
                row: *row,
                col: *col,
                runs: old,
            })
        }
    }
}

fn paragraph_mut(doc: &mut Document, index: usize) -> Result<&mut Paragraph, EditError> {
    let len = doc.blocks.len();
    match doc.blocks.get_mut(index) {
        Some(Block::Paragraph(paragraph)) => Ok(paragraph),
        Some(Block::Table(_)) => Err(EditError::NotParagraph(index)),
        None => Err(EditError::IndexOutOfRange {
            index,
            max: len.saturating_sub(1),
        }),
    }
}

fn cell_mut(
    doc: &mut Document,
    index: usize,
    row: usize,
    col: usize,
) -> Result<&mut Cell, EditError> {
    let len = doc.blocks.len();
    let table: &mut Table = match doc.blocks.get_mut(index) {
        Some(Block::Table(table)) => table,
        Some(Block::Paragraph(_)) => return Err(EditError::NotTable(index)),
        None => {
            return Err(EditError::IndexOutOfRange {
                index,
                max: len.saturating_sub(1),
            })
        }
    };
    table
        .rows
        .get_mut(row)
        .and_then(|cells| cells.get_mut(col))
        .ok_or(EditError::CellOutOfRange { row, col })
}

/// Riwayat edit dengan undo dan redo. Dokumen awal harus valid.
#[derive(Debug, Clone)]
pub struct History {
    doc: Document,
    undo: Vec<Op>,
    redo: Vec<Op>,
}

impl History {
    /// Membungkus dokumen valid dengan riwayat kosong.
    ///
    /// # Errors
    ///
    /// Dokumen tidak lolos [`validate`].
    pub fn new(doc: Document) -> Result<Self, EditError> {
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
    pub fn doc(&self) -> &Document {
        &self.doc
    }

    /// Mengambil dokumen dan membuang riwayatnya.
    #[must_use]
    pub fn into_doc(self) -> Document {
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

/// Membaca daftar perintah (JSON array). Format per perintah:
///
/// - `{"op":"insert_block","index":0,"block":BLOK}`
/// - `{"op":"remove_block","index":0}`
/// - `{"op":"set_style","index":0,"style":"normal"|"heading:1".."heading:6"|"list:bullet:0".."list:number:8"}`
/// - `{"op":"set_runs","index":0,"runs":[RUN,..]}`
/// - `{"op":"set_cell","index":0,"row":0,"col":0,"runs":[RUN,..]}`
///
/// `RUN` adalah `{"text":"..","bold":false,"italic":false,"underline":false}` (flag opsional).
/// `BLOK` adalah `{"type":"paragraph","style":GAYA,"runs":[..]}` atau
/// `{"type":"table","rows":[[{"runs":[..]}, ..], ..]}`.
///
/// # Errors
///
/// Array bukan JSON array, atau salah satu perintah tidak valid.
pub fn parse_ops(value: &Value) -> Result<Vec<Op>, EditError> {
    value
        .as_array()
        .ok_or_else(|| EditError::BadOp("daftar perintah harus array".into()))?
        .iter()
        .map(parse_op)
        .collect()
}

fn parse_op(value: &Value) -> Result<Op, EditError> {
    let kind = value
        .get("op")
        .and_then(Value::as_str)
        .ok_or_else(|| EditError::BadOp("field op wajib berupa string".into()))?;
    match kind {
        "insert_block" => Ok(Op::InsertBlock {
            index: index_field(value, kind)?,
            block: parse_block(
                value
                    .get("block")
                    .ok_or_else(|| EditError::BadOp("insert_block: field block wajib".into()))?,
            )?,
        }),
        "remove_block" => Ok(Op::RemoveBlock {
            index: index_field(value, kind)?,
        }),
        "set_style" => Ok(Op::SetStyle {
            index: index_field(value, kind)?,
            style: parse_style(
                value
                    .get("style")
                    .and_then(Value::as_str)
                    .ok_or_else(|| EditError::BadOp("set_style: field style wajib".into()))?,
            )?,
        }),
        "set_runs" => Ok(Op::SetRuns {
            index: index_field(value, kind)?,
            runs: parse_runs(value.get("runs"))?,
        }),
        "set_cell" => Ok(Op::SetCell {
            index: index_field(value, kind)?,
            row: index_named(value, kind, "row")?,
            col: index_named(value, kind, "col")?,
            runs: parse_runs(value.get("runs"))?,
        }),
        other => Err(EditError::Unknown(other.to_string())),
    }
}

fn index_field(value: &Value, kind: &str) -> Result<usize, EditError> {
    index_named(value, kind, "index")
}

fn index_named(value: &Value, kind: &str, key: &str) -> Result<usize, EditError> {
    value
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or_else(|| EditError::BadOp(format!("{kind}: field {key} wajib bilangan bulat")))
}

/// Membaca gaya paragraf dari string (lihat [`parse_ops`]).
///
/// # Errors
///
/// String bukan gaya yang dikenal, atau level di luar batas.
pub fn parse_style(text: &str) -> Result<ParagraphStyle, EditError> {
    let bad = || EditError::BadOp(format!("gaya tidak dikenal: {text}"));
    let parts: Vec<&str> = text.split(':').collect();
    match parts.as_slice() {
        ["normal"] => Ok(ParagraphStyle::Normal),
        ["heading", level] => level
            .parse::<u8>()
            .ok()
            .filter(|l| (1..=crate::MAX_HEADING_LEVEL).contains(l))
            .map(ParagraphStyle::Heading)
            .ok_or_else(bad),
        ["list", kind, level] => {
            let ordered = match *kind {
                "bullet" => false,
                "number" => true,
                _ => return Err(bad()),
            };
            level
                .parse::<u8>()
                .ok()
                .filter(|l| *l <= crate::MAX_LIST_LEVEL)
                .map(|level| ParagraphStyle::List { ordered, level })
                .ok_or_else(bad)
        }
        _ => Err(bad()),
    }
}

fn parse_block(value: &Value) -> Result<Block, EditError> {
    match value.get("type").and_then(Value::as_str) {
        Some("paragraph") => {
            let style = value
                .get("style")
                .and_then(Value::as_str)
                .map_or(Ok(ParagraphStyle::Normal), parse_style)?;
            Ok(Block::Paragraph(Paragraph {
                style,
                runs: parse_runs(value.get("runs"))?,
            }))
        }
        Some("table") => {
            let rows = value
                .get("rows")
                .and_then(Value::as_array)
                .ok_or_else(|| EditError::BadOp("tabel: field rows wajib array".into()))?
                .iter()
                .map(|row| -> Result<Vec<Cell>, EditError> {
                    row.as_array()
                        .ok_or_else(|| EditError::BadOp("tabel: baris harus array".into()))?
                        .iter()
                        .map(|cell| -> Result<Cell, EditError> {
                            Ok(Cell {
                                runs: parse_runs(cell.get("runs"))?,
                            })
                        })
                        .collect::<Result<Vec<Cell>, EditError>>()
                })
                .collect::<Result<Vec<Vec<Cell>>, EditError>>()?;
            Ok(Block::Table(Table { rows }))
        }
        _ => Err(EditError::BadOp(
            "blok: type harus paragraph atau table".into(),
        )),
    }
}

fn parse_runs(value: Option<&Value>) -> Result<Vec<Run>, EditError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    value
        .as_array()
        .ok_or_else(|| EditError::BadOp("runs harus array".into()))?
        .iter()
        .map(|run| -> Result<Run, EditError> {
            let text = run
                .get("text")
                .and_then(Value::as_str)
                .ok_or_else(|| EditError::BadOp("run: field text wajib string".into()))?;
            let flag = |key: &str| run.get(key).and_then(Value::as_bool).unwrap_or(false);
            Ok(Run {
                text: text.to_string(),
                bold: flag("bold"),
                italic: flag("italic"),
                underline: flag("underline"),
            })
        })
        .collect()
}

#[cfg(test)]
#[path = "edit_test.rs"]
mod edit_test;
