//! Model dokumen teks (`document/1`): paragraf, daftar, tabel, dan run berformat.
//!
//! Crate ini tidak melakukan I/O. Impor dan ekspor DOCX ada di `plaesy-adapter-docx`.
//! Cakupan model sengaja sempit: hanya konstruksi yang punya padanan jelas di DOCX
//! dan bisa diuji. Konstruksi lain (gambar, bidang, catatan kaki, bagian halaman) tidak
//! dimodelkan dan dilaporkan sebagai kehilangan saat impor.

pub mod edit;
pub use edit::parse_style;

/// Batas jumlah blok per dokumen. Melindungi dari dokumen berukuran tidak wajar.
pub const MAX_BLOCKS: usize = 50_000;
/// Batas jumlah baris per tabel.
pub const MAX_TABLE_ROWS: usize = 1_000;
/// Batas jumlah kolom per tabel.
pub const MAX_TABLE_COLS: usize = 100;
/// Batas panjang teks satu run, dalam byte.
pub const MAX_RUN_BYTES: usize = 1 << 20;
/// Level heading tertinggi (`Heading1` sampai `Heading6`).
pub const MAX_HEADING_LEVEL: u8 = 6;
/// Level daftar tertinggi (0 sampai 8).
pub const MAX_LIST_LEVEL: u8 = 8;

/// Potongan teks dengan format yang sama.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Run {
    /// Isi teks. Tab disimpan sebagai `\t`. Baris baru tidak diizinkan di dalam run.
    pub text: String,
    /// Tebal.
    pub bold: bool,
    /// Miring.
    pub italic: bool,
    /// Garis bawah.
    pub underline: bool,
}

impl Run {
    /// Run polos dengan teks `text`.
    #[must_use]
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }
}

/// Gaya paragraf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParagraphStyle {
    /// Isi biasa.
    Normal,
    /// Heading dengan level 1 sampai [`MAX_HEADING_LEVEL`].
    Heading(u8),
    /// Item daftar. `ordered` memilih bernomor atau berpeluru.
    List { ordered: bool, level: u8 },
}

/// Paragraf: gaya dan deretan run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paragraph {
    /// Gaya paragraf.
    pub style: ParagraphStyle,
    /// Isi paragraf. Boleh kosong.
    pub runs: Vec<Run>,
}

/// Sel tabel. Satu sel berisi satu paragraf teks biasa.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cell {
    /// Isi sel.
    pub runs: Vec<Run>,
}

/// Tabel persegi panjang: setiap baris punya jumlah sel yang sama.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Baris tabel, dari atas ke bawah.
    pub rows: Vec<Vec<Cell>>,
}

/// Blok tingkat atas dokumen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// Paragraf.
    Paragraph(Paragraph),
    /// Tabel.
    Table(Table),
}

/// Dokumen: urutan blok dari atas ke bawah.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Document {
    /// Blok dokumen.
    pub blocks: Vec<Block>,
}

/// Semua pelanggaran aturan model. Daftar kosong berarti dokumen valid.
///
/// Pesan dibuat dalam bahasa Indonesia, mengikuti IR lain di Plaesy.
#[must_use]
pub fn validate(doc: &Document) -> Vec<String> {
    let mut errors = Vec::new();
    if doc.blocks.len() > MAX_BLOCKS {
        errors.push(format!(
            "dokumen punya {} blok, batasnya {MAX_BLOCKS}",
            doc.blocks.len()
        ));
    }
    for (index, block) in doc.blocks.iter().enumerate() {
        validate_block(block, index, &mut errors);
    }
    errors
}

fn validate_block(block: &Block, index: usize, errors: &mut Vec<String>) {
    match block {
        Block::Paragraph(paragraph) => {
            validate_style(paragraph.style, index, errors);
            validate_runs(&paragraph.runs, &format!("blok {index}"), errors);
        }
        Block::Table(table) => validate_table(table, index, errors),
    }
}

fn validate_style(style: ParagraphStyle, index: usize, errors: &mut Vec<String>) {
    match style {
        ParagraphStyle::Normal => {}
        ParagraphStyle::Heading(level) => {
            if !(1..=MAX_HEADING_LEVEL).contains(&level) {
                errors.push(format!("blok {index}: level heading {level} di luar 1..=6"));
            }
        }
        ParagraphStyle::List { level, .. } => {
            if level > MAX_LIST_LEVEL {
                errors.push(format!("blok {index}: level daftar {level} di atas 8"));
            }
        }
    }
}

fn validate_table(table: &Table, index: usize, errors: &mut Vec<String>) {
    if table.rows.is_empty() {
        errors.push(format!("blok {index}: tabel tanpa baris"));
        return;
    }
    if table.rows.len() > MAX_TABLE_ROWS {
        errors.push(format!("blok {index}: tabel punya {} baris, batasnya {MAX_TABLE_ROWS}", table.rows.len()));
    }
    let cols = table.rows[0].len();
    if cols == 0 || cols > MAX_TABLE_COLS {
        errors.push(format!("blok {index}: jumlah kolom {cols} tidak valid"));
    }
    for (row_index, row) in table.rows.iter().enumerate() {
        if row.len() != cols {
            errors.push(format!(
                "blok {index}: baris {row_index} punya {} sel, seharusnya {cols}",
                row.len()
            ));
        }
        for (col_index, cell) in row.iter().enumerate() {
            validate_runs(
                &cell.runs,
                &format!("blok {index} sel {row_index}:{col_index}"),
                errors,
            );
        }
    }
}

fn validate_runs(runs: &[Run], location: &str, errors: &mut Vec<String>) {
    for run in runs {
        if run.text.len() > MAX_RUN_BYTES {
            errors.push(format!("{location}: run melebihi {MAX_RUN_BYTES} byte"));
        }
        if run.text.chars().any(|c| c == '\n' || c == '\r') {
            errors.push(format!("{location}: run mengandung baris baru"));
        }
        if run
            .text
            .chars()
            .any(|c| c.is_control() && c != '\t')
        {
            errors.push(format!("{location}: run mengandung karakter kontrol"));
        }
    }
}

#[cfg(test)]
#[path = "lib_test.rs"]
mod lib_test;
