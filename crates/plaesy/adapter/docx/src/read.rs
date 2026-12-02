//! Impor DOCX ke model `document/1`.

use std::collections::{BTreeMap, HashMap};
use std::io::{Cursor, Read, Seek};

use plaesy_domain_document::{
    validate, Block, Cell, Document, Paragraph, ParagraphStyle, Run, Table, MAX_BLOCKS,
    MAX_LIST_LEVEL,
};
use zip::result::ZipError;
use zip::ZipArchive;

use crate::dom::{self, Element};
use crate::{DocxError, Limits};

/// Hasil impor: dokumen dan laporan kehilangan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// Dokumen yang sudah lolos [`validate`].
    pub document: Document,
    /// Konstruksi yang tidak dimodelkan, dengan jumlah kejadian. Urutan kunci deterministik.
    pub losses: BTreeMap<String, u32>,
}

/// Membaca paket DOCX dengan batas default.
///
/// # Errors
///
/// Lihat [`read_with`].
pub fn read(bytes: &[u8]) -> Result<Imported, DocxError> {
    read_with(bytes, Limits::default())
}

/// Membaca paket DOCX dengan batas `limits`.
///
/// # Errors
///
/// Paket bukan ZIP, part wajib hilang, melebihi batas, XML tidak valid, memuat DTD,
/// atau hasilnya melanggar aturan model.
pub fn read_with(bytes: &[u8], limits: Limits) -> Result<Imported, DocxError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| DocxError::NotZip(error.to_string()))?;
    if archive.len() > limits.max_entries {
        return Err(DocxError::TooManyEntries(archive.len(), limits.max_entries));
    }
    let numbering = match read_part(&mut archive, "word/numbering.xml", limits)? {
        Some(text) => Numbering::from_root(&dom::parse(&text, limits)?),
        None => Numbering::default(),
    };
    let text = read_part(&mut archive, "word/document.xml", limits)?
        .ok_or(DocxError::MissingPart("word/document.xml"))?;
    let root = dom::parse(&text, limits)?;
    let body = root
        .child("body")
        .ok_or_else(|| DocxError::Xml("elemen w:body tidak ada".into()))?;

    let mut ctx = Ctx {
        numbering,
        losses: BTreeMap::new(),
    };
    let mut blocks = Vec::new();
    for child in body.elements() {
        match child.name.as_str() {
            "p" => blocks.push(Block::Paragraph(read_paragraph(child, &mut ctx))),
            "tbl" => {
                if let Some(table) = read_table(child, &mut ctx) {
                    blocks.push(Block::Table(table));
                }
            }
            "sectPr" => ctx.loss("sectPr"),
            other => ctx.loss(format!("unsupported:body/{other}")),
        }
    }
    if blocks.len() > MAX_BLOCKS {
        return Err(DocxError::Model(vec![format!(
            "dokumen punya {} blok, batasnya {MAX_BLOCKS}",
            blocks.len()
        )]));
    }
    let document = Document { blocks };
    let errors = validate(&document);
    if !errors.is_empty() {
        return Err(DocxError::Model(errors));
    }
    Ok(Imported {
        document,
        losses: ctx.losses,
    })
}

fn read_part<R: Read + Seek>(
    archive: &mut ZipArchive<R>,
    name: &'static str,
    limits: Limits,
) -> Result<Option<String>, DocxError> {
    let mut file = match archive.by_name(name) {
        Ok(file) => file,
        Err(ZipError::FileNotFound) => return Ok(None),
        Err(error) => return Err(DocxError::NotZip(error.to_string())),
    };
    if file.size() > limits.max_part_bytes {
        return Err(DocxError::PartTooLarge {
            name: name.to_string(),
            limit: limits.max_part_bytes,
        });
    }
    // Ukuran dari header bisa berbohong. Baca dibatasi juga.
    let mut buffer = Vec::new();
    (&mut file)
        .take(limits.max_part_bytes + 1)
        .read_to_end(&mut buffer)
        .map_err(|error| DocxError::Xml(error.to_string()))?;
    if buffer.len() as u64 > limits.max_part_bytes {
        return Err(DocxError::PartTooLarge {
            name: name.to_string(),
            limit: limits.max_part_bytes,
        });
    }
    String::from_utf8(buffer)
        .map(Some)
        .map_err(|_| DocxError::Xml(format!("{name} bukan UTF-8")))
}

struct Ctx {
    numbering: Numbering,
    losses: BTreeMap<String, u32>,
}

impl Ctx {
    fn loss(&mut self, key: impl Into<String>) {
        *self.losses.entry(key.into()).or_insert(0) += 1;
    }
}

/// Peta numbering: `numId` ke `abstractNumId`, dan abstract ke "bernomor atau tidak".
#[derive(Default)]
struct Numbering {
    num_to_abstract: HashMap<String, String>,
    abstract_ordered: HashMap<String, bool>,
}

impl Numbering {
    fn from_root(root: &Element) -> Self {
        let mut numbering = Self::default();
        for abstract_num in root.elements().filter(|e| e.name == "abstractNum") {
            let Some(id) = abstract_num.attr("abstractNumId") else {
                continue;
            };
            let format = abstract_num
                .elements()
                .find(|lvl| lvl.name == "lvl" && lvl.attr("ilvl") == Some("0"))
                .and_then(|lvl| lvl.child("numFmt"))
                .and_then(|fmt| fmt.attr("val"))
                .unwrap_or("bullet");
            numbering
                .abstract_ordered
                .insert(id.to_string(), format != "bullet");
        }
        for num in root.elements().filter(|e| e.name == "num") {
            let (Some(id), Some(abstract_id)) = (
                num.attr("numId"),
                num.child("abstractNumId").and_then(|a| a.attr("val")),
            ) else {
                continue;
            };
            numbering
                .num_to_abstract
                .insert(id.to_string(), abstract_id.to_string());
        }
        numbering
    }

    /// `Some(ordered)` bila `numId` dikenal, `None` bila tidak.
    fn ordered(&self, num_id: &str) -> Option<bool> {
        let abstract_id = self.num_to_abstract.get(num_id)?;
        self.abstract_ordered.get(abstract_id).copied()
    }
}

fn read_paragraph(paragraph: &Element, ctx: &mut Ctx) -> Paragraph {
    let mut style = ParagraphStyle::Normal;
    let mut list: Option<(bool, u32)> = None;
    if let Some(ppr) = paragraph.child("pPr") {
        for prop in ppr.elements() {
            match prop.name.as_str() {
                "pStyle" => {
                    style = paragraph_style(prop.attr("val").unwrap_or(""), ctx);
                }
                "numPr" => {
                    let level = prop
                        .child("ilvl")
                        .and_then(|e| e.attr("val"))
                        .and_then(|v| v.parse::<u32>().ok())
                        .unwrap_or(0);
                    match prop.child("numId").and_then(|e| e.attr("val")) {
                        None | Some("0") => {}
                        Some(id) => match ctx.numbering.ordered(id) {
                            Some(ordered) => list = Some((ordered, level)),
                            None => {
                                ctx.loss("numbering-missing");
                                list = Some((false, level));
                            }
                        },
                    }
                }
                other => ctx.loss(format!("ppr:{other}")),
            }
        }
    }
    if let Some((ordered, level)) = list {
        let level = u8::try_from(level).unwrap_or(u8::MAX);
        if level > MAX_LIST_LEVEL {
            ctx.loss("list-level-clamped");
        }
        style = ParagraphStyle::List {
            ordered,
            level: level.min(MAX_LIST_LEVEL),
        };
    }
    let mut runs = Vec::new();
    collect_runs(paragraph, &mut runs, ctx);
    Paragraph { style, runs }
}

fn paragraph_style(name: &str, ctx: &mut Ctx) -> ParagraphStyle {
    if let Some(level) = name
        .strip_prefix("Heading")
        .and_then(|digits| digits.parse::<u8>().ok())
        .filter(|level| (1..=6).contains(level))
    {
        return ParagraphStyle::Heading(level);
    }
    match name {
        "Normal" | "" => ParagraphStyle::Normal,
        "Title" => {
            ctx.loss("style-mapped:Title");
            ParagraphStyle::Heading(1)
        }
        other => {
            ctx.loss(format!("style:{other}"));
            ParagraphStyle::Normal
        }
    }
}

fn collect_runs(container: &Element, out: &mut Vec<Run>, ctx: &mut Ctx) {
    for child in container.elements() {
        match child.name.as_str() {
            "pPr" => {}
            "r" => {
                if let Some(run) = read_run(child, ctx) {
                    out.push(run);
                }
            }
            "hyperlink" => {
                ctx.loss("hyperlink-target");
                collect_runs(child, out, ctx);
            }
            "fldSimple" => {
                ctx.loss("field");
                collect_runs(child, out, ctx);
            }
            "proofErr" | "bookmarkStart" | "bookmarkEnd" | "lastRenderedPageBreak" => {}
            "commentRangeStart" | "commentRangeEnd" | "commentReference" => {
                ctx.loss("comment");
            }
            other => ctx.loss(format!("unsupported:p/{other}")),
        }
    }
}

fn read_run(run_element: &Element, ctx: &mut Ctx) -> Option<Run> {
    let mut run = Run::default();
    for child in run_element.elements() {
        match child.name.as_str() {
            "rPr" => {
                for prop in child.elements() {
                    match prop.name.as_str() {
                        "b" => run.bold = is_on(prop),
                        "i" => run.italic = is_on(prop),
                        "u" => run.underline = prop.attr("val").is_none_or(|v| v != "none"),
                        other => ctx.loss(format!("rpr:{other}")),
                    }
                }
            }
            "t" => run.text.push_str(&child.text()),
            "tab" => run.text.push('\t'),
            "br" | "cr" => {
                ctx.loss("line-break");
                run.text.push(' ');
            }
            "drawing" | "pict" | "object" => ctx.loss(format!("object:{}", child.name)),
            "footnoteReference" | "endnoteReference" => ctx.loss("note-reference"),
            "fldChar" | "instrText" => ctx.loss("field"),
            "sym" => ctx.loss("symbol"),
            other => ctx.loss(format!("unsupported:r/{other}")),
        }
    }
    if run.text.is_empty() {
        None
    } else {
        Some(run)
    }
}

/// Properti on/off WordprocessingML: hadir dan `val` bukan `0`, `false`, atau `off`.
fn is_on(prop: &Element) -> bool {
    !matches!(prop.attr("val"), Some("0" | "false" | "off"))
}

fn read_table(table: &Element, ctx: &mut Ctx) -> Option<Table> {
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for child in table.elements() {
        match child.name.as_str() {
            "tblPr" | "tblGrid" => {}
            "tr" => {
                let mut cells = Vec::new();
                for cell in child.elements() {
                    match cell.name.as_str() {
                        "tc" => cells.push(read_cell(cell, ctx)),
                        "trPr" => {}
                        other => ctx.loss(format!("unsupported:tr/{other}")),
                    }
                }
                rows.push(cells);
            }
            other => ctx.loss(format!("unsupported:tbl/{other}")),
        }
    }
    let cols = rows.iter().map(Vec::len).max().unwrap_or(0);
    if rows.is_empty() || cols == 0 {
        ctx.loss("empty-table");
        return None;
    }
    let mut padded = false;
    for row in &mut rows {
        if row.len() != cols {
            padded = true;
            row.resize_with(cols, Cell::default);
        }
    }
    if padded {
        ctx.loss("table-ragged-padded");
    }
    Some(Table { rows })
}

fn read_cell(cell: &Element, ctx: &mut Ctx) -> Cell {
    let mut runs = Vec::new();
    let mut paragraphs = 0_usize;
    for child in cell.elements() {
        match child.name.as_str() {
            "tcPr" => {
                for prop in child.elements() {
                    match prop.name.as_str() {
                        "tcW" => {}
                        "gridSpan" | "vMerge" | "hMerge" => ctx.loss("table-merge"),
                        other => ctx.loss(format!("tcpr:{other}")),
                    }
                }
            }
            "p" => {
                if paragraphs > 0 {
                    ctx.loss("cell-multiple-paragraphs");
                    runs.push(Run::plain(" "));
                }
                paragraphs += 1;
                let paragraph = read_paragraph(child, ctx);
                if paragraph.style != ParagraphStyle::Normal {
                    ctx.loss("cell-paragraph-style");
                }
                runs.extend(paragraph.runs);
            }
            "tbl" => ctx.loss("nested-table"),
            other => ctx.loss(format!("unsupported:tc/{other}")),
        }
    }
    Cell { runs }
}
