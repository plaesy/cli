//! Ekspor model `document/1` ke paket DOCX minimal.
//!
//! Paket berisi `[Content_Types].xml`, `_rels/.rels`, `word/document.xml`,
//! `word/_rels/document.xml.rels`, dan `word/numbering.xml`. Entri ZIP memakai
//! tanggal tetap, sehingga keluaran sama untuk masukan yang sama.
//!
//! Run kosong tidak ditulis. Tab ditulis sebagai `<w:tab/>`. Impor membaca bentuk
//! yang sama kembali, jadi `read(write(doc))` menghasilkan model yang sama bila
//! `doc` tidak memuat run kosong.

use std::io::{Cursor, Write};

use plaesy_domain_document::{validate, Block, Document, Paragraph, ParagraphStyle, Run, Table};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::DocxError;

const W_NS: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const XML_DECL: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
/// Id numbering untuk daftar berpeluru dan daftar bernomor.
const NUM_BULLET: u8 = 1;
const NUM_ORDERED: u8 = 2;

/// Menulis `doc` sebagai paket DOCX.
///
/// # Errors
///
/// Dokumen melanggar aturan model, atau paket gagal ditulis.
pub fn write(doc: &Document) -> Result<Vec<u8>, DocxError> {
    let errors = validate(doc);
    if !errors.is_empty() {
        return Err(DocxError::Model(errors));
    }
    let mut body = String::new();
    for block in &doc.blocks {
        match block {
            Block::Paragraph(paragraph) => write_paragraph(paragraph, &mut body),
            Block::Table(table) => write_table(table, &mut body),
        }
    }
    let document = format!(
        "{XML_DECL}<w:document xmlns:w=\"{W_NS}\"><w:body>{body}</w:body></w:document>"
    );
    package(&[
        ("[Content_Types].xml", CONTENT_TYPES.to_string()),
        ("_rels/.rels", ROOT_RELS.to_string()),
        ("word/_rels/document.xml.rels", DOCUMENT_RELS.to_string()),
        ("word/document.xml", document),
        ("word/numbering.xml", numbering_xml()),
    ])
}

const CONTENT_TYPES: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\">",
    "<Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/>",
    "<Default Extension=\"xml\" ContentType=\"application/xml\"/>",
    "<Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/>",
    "<Override PartName=\"/word/numbering.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.numbering+xml\"/>",
    "</Types>"
);

const ROOT_RELS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/>",
    "</Relationships>"
);

const DOCUMENT_RELS: &str = concat!(
    "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n",
    "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">",
    "<Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/numbering\" Target=\"numbering.xml\"/>",
    "</Relationships>"
);

fn write_paragraph(paragraph: &Paragraph, out: &mut String) {
    let (style, numbering) = match paragraph.style {
        ParagraphStyle::Normal => (None, None),
        ParagraphStyle::Heading(level) => (Some(format!("Heading{level}")), None),
        ParagraphStyle::List { ordered, level } => (
            None,
            Some(format!(
                "<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{}\"/></w:numPr>",
                if ordered { NUM_ORDERED } else { NUM_BULLET }
            )),
        ),
    };
    out.push_str("<w:p>");
    if style.is_some() || numbering.is_some() {
        out.push_str("<w:pPr>");
        if let Some(style) = style {
            out.push_str(&format!("<w:pStyle w:val=\"{style}\"/>"));
        }
        if let Some(numbering) = numbering {
            out.push_str(&numbering);
        }
        out.push_str("</w:pPr>");
    }
    for run in &paragraph.runs {
        write_run(run, out);
    }
    out.push_str("</w:p>");
}

fn write_run(run: &Run, out: &mut String) {
    if run.text.is_empty() {
        return;
    }
    out.push_str("<w:r>");
    if run.bold || run.italic || run.underline {
        out.push_str("<w:rPr>");
        if run.bold {
            out.push_str("<w:b/>");
        }
        if run.italic {
            out.push_str("<w:i/>");
        }
        if run.underline {
            out.push_str("<w:u w:val=\"single\"/>");
        }
        out.push_str("</w:rPr>");
    }
    for (index, piece) in run.text.split('\t').enumerate() {
        if index > 0 {
            out.push_str("<w:tab/>");
        }
        if !piece.is_empty() {
            out.push_str(&format!(
                "<w:t xml:space=\"preserve\">{}</w:t>",
                escape(piece)
            ));
        }
    }
    out.push_str("</w:r>");
}

fn write_table(table: &Table, out: &mut String) {
    let cols = table.rows.first().map_or(0, Vec::len);
    out.push_str("<w:tbl><w:tblPr/><w:tblGrid>");
    for _ in 0..cols {
        out.push_str("<w:gridCol w:w=\"2000\"/>");
    }
    out.push_str("</w:tblGrid>");
    for row in &table.rows {
        out.push_str("<w:tr>");
        for cell in row {
            out.push_str("<w:tc><w:p>");
            for run in &cell.runs {
                write_run(run, out);
            }
            out.push_str("</w:p></w:tc>");
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
}

/// `numbering.xml` dengan dua abstract: 0 berpeluru, 1 bernomor. Keduanya punya level 0 sampai 8.
fn numbering_xml() -> String {
    let mut out = format!("{XML_DECL}<w:numbering xmlns:w=\"{W_NS}\">");
    for (abstract_id, ordered) in [(0_u8, false), (1_u8, true)] {
        out.push_str(&format!(
            "<w:abstractNum w:abstractNumId=\"{abstract_id}\">"
        ));
        for level in 0..=plaesy_domain_document::MAX_LIST_LEVEL {
            let (format, text) = if ordered {
                ("decimal", format!("%{}.", level + 1))
            } else {
                ("bullet", "\u{2022}".to_string())
            };
            out.push_str(&format!(
                "<w:lvl w:ilvl=\"{level}\"><w:start w:val=\"1\"/><w:numFmt w:val=\"{format}\"/><w:lvlText w:val=\"{text}\"/></w:lvl>"
            ));
        }
        out.push_str("</w:abstractNum>");
    }
    out.push_str(&format!(
        "<w:num w:numId=\"{NUM_BULLET}\"><w:abstractNumId w:val=\"0\"/></w:num>"
    ));
    out.push_str(&format!(
        "<w:num w:numId=\"{NUM_ORDERED}\"><w:abstractNumId w:val=\"1\"/></w:num>"
    ));
    out.push_str("</w:numbering>");
    out
}

fn package(parts: &[(&str, String)]) -> Result<Vec<u8>, DocxError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, contents) in parts {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .last_modified_time(DateTime::default());
        zip.start_file(*name, options)
            .map_err(|error| DocxError::Write(error.to_string()))?;
        zip.write_all(contents.as_bytes())
            .map_err(|error| DocxError::Write(error.to_string()))?;
    }
    let cursor = zip
        .finish()
        .map_err(|error| DocxError::Write(error.to_string()))?;
    Ok(cursor.into_inner())
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            other => out.push(other),
        }
    }
    out
}
