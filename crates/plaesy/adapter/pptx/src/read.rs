//! Membaca `.pptx` menjadi `Deck`, dengan batas ukuran dan rasio kompresi.

use std::io::{Cursor, Read};

use plaesy_domain_presentation::{validate, Deck, Loss, Slide};
use zip::result::ZipError;
use zip::ZipArchive;

use crate::error::{malformed, PptxError};
use crate::xml::{self, Rel, Shape, SlideXml};
use crate::{MAX_ARCHIVE_BYTES, MAX_ENTRIES, MAX_PART_BYTES, MAX_RATIO, MAX_TOTAL_BYTES};

const PRESENTATION: &str = "ppt/presentation.xml";
const PRESENTATION_RELS: &str = "ppt/_rels/presentation.xml.rels";

/// Membaca `.pptx` dari memori. Bagian yang tidak didukung masuk ke `Deck::lost`.
///
/// # Errors
///
/// [`PptxError::NotZip`] bila bukan ZIP, [`PptxError::MissingPart`] bila bagian inti tidak ada,
/// [`PptxError::Malformed`] bila XML rusak, batas ukuran terlampaui, atau deck melanggar batas model.
pub fn read_pptx(bytes: &[u8]) -> Result<Deck, PptxError> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err(PptxError::TooLarge {
            what: "berkas .pptx".to_owned(),
            limit: MAX_ARCHIVE_BYTES,
        });
    }
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| PptxError::NotZip)?;
    if archive.len() > MAX_ENTRIES {
        return Err(PptxError::TooManyEntries {
            count: archive.len(),
            max: MAX_ENTRIES,
        });
    }
    let mut total = 0usize;

    let presentation = read_part(&mut archive, PRESENTATION, &mut total)?;
    let presentation_rels = parse_rels_part(&mut archive, PRESENTATION_RELS, &mut total)?;
    let slide_ids = xml::slide_relationship_ids(&presentation, PRESENTATION)?;

    let theme = read_theme(&mut archive, &presentation_rels, &mut total)?;
    let mut deck = Deck {
        theme,
        ..Deck::default()
    };

    for (index, rid) in slide_ids.iter().enumerate() {
        let number = index + 1;
        let target = find_rel(&presentation_rels, rid, PRESENTATION)?;
        let slide_part = resolve("ppt/", &target);
        let data = read_part(&mut archive, &slide_part, &mut total)?;
        let parsed = xml::parse_slide(&slide_part, &data)?;
        let slide_rels = read_rels_for(&mut archive, &slide_part, &mut total)?;

        let layout = match related(&slide_rels, &slide_part, "/slideLayout").first() {
            Some(path) => {
                let data = read_part(&mut archive, path, &mut total)?;
                xml::first_attr(&data, path, b"cSld", b"name")?
            }
            None => None,
        };
        let notes = match related(&slide_rels, &slide_part, "/notesSlide").first() {
            Some(path) => {
                let data = read_part(&mut archive, path, &mut total)?;
                notes_text(path, &data)?
            }
            None => None,
        };

        let (slide, losses) = slide_content(parsed, layout, notes);
        deck.lost
            .extend(losses.into_iter().map(|(kind, detail)| Loss {
                slide: Some(number),
                kind: kind.to_owned(),
                detail,
            }));
        deck.slides.push(slide);
    }

    validate(&deck)?;
    Ok(deck)
}

fn slide_content(
    parsed: SlideXml,
    layout: Option<String>,
    notes: Option<String>,
) -> (Slide, Vec<(&'static str, String)>) {
    let mut title: Option<String> = None;
    let mut body = Vec::new();
    for shape in &parsed.shapes {
        if is_title(shape) {
            if title.is_none() && !shape.paragraphs.is_empty() {
                title = Some(shape.paragraphs.join(" "));
            }
        } else if !is_footer(shape) {
            body.extend(shape.paragraphs.iter().cloned());
        }
    }
    let losses = parsed
        .losses
        .iter()
        .map(|kind| {
            (
                *kind,
                format!("elemen {kind} tidak didukung dan tidak dibaca"),
            )
        })
        .collect();
    (
        Slide {
            layout,
            title,
            body,
            notes,
        },
        losses,
    )
}

fn is_title(shape: &Shape) -> bool {
    matches!(shape.ph.as_deref(), Some("title" | "ctrTitle"))
}

fn is_footer(shape: &Shape) -> bool {
    matches!(shape.ph.as_deref(), Some("dt" | "ftr" | "sldNum"))
}

/// Teks catatan: paragraf dari placeholder `body`, digabung dengan baris baru.
fn notes_text(part: &str, data: &[u8]) -> Result<Option<String>, PptxError> {
    let parsed = xml::parse_slide(part, data)?;
    let lines: Vec<String> = parsed
        .shapes
        .iter()
        .filter(|shape| shape.ph.as_deref() == Some("body"))
        .flat_map(|shape| shape.paragraphs.iter().cloned())
        .collect();
    if lines.is_empty() {
        Ok(None)
    } else {
        Ok(Some(lines.join("\n")))
    }
}

fn read_theme(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    presentation_rels: &[Rel],
    total: &mut usize,
) -> Result<Option<String>, PptxError> {
    let masters = related(presentation_rels, PRESENTATION, "/slideMaster");
    let Some(master) = masters.first() else {
        return Ok(None);
    };
    let master_rels = read_rels_for(archive, master, total)?;
    let Some(theme_path) = related(&master_rels, master, "/theme").first().cloned() else {
        return Ok(None);
    };
    let data = read_part(archive, &theme_path, total)?;
    xml::first_attr(&data, &theme_path, b"theme", b"name")
}

fn find_rel(rels: &[Rel], id: &str, part: &str) -> Result<String, PptxError> {
    rels.iter()
        .find(|rel| rel.id == id)
        .map(|rel| rel.target.clone())
        .ok_or_else(|| malformed(part, format!("relasi {id} tidak ditemukan")))
}

/// Target relasi yang jenisnya berakhiran `suffix`, sebagai path lengkap.
fn related(rels: &[Rel], source: &str, suffix: &str) -> Vec<String> {
    let base = directory(source);
    rels.iter()
        .filter(|rel| rel.kind.ends_with(suffix))
        .map(|rel| resolve(&base, &rel.target))
        .collect()
}

fn directory(part: &str) -> String {
    match part.rfind('/') {
        Some(index) => part[..=index].to_owned(),
        None => String::new(),
    }
}

/// Path `.rels` untuk sebuah bagian, misalnya `ppt/slides/slide1.xml` menjadi
/// `ppt/slides/_rels/slide1.xml.rels`.
fn rels_path(part: &str) -> String {
    let dir = directory(part);
    let file = &part[dir.len()..];
    format!("{dir}_rels/{file}.rels")
}

fn read_rels_for(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    part: &str,
    total: &mut usize,
) -> Result<Vec<Rel>, PptxError> {
    let path = rels_path(part);
    match read_optional(archive, &path, total)? {
        Some(data) => xml::parse_rels(&data, &path),
        None => Ok(Vec::new()),
    }
}

fn parse_rels_part(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    path: &str,
    total: &mut usize,
) -> Result<Vec<Rel>, PptxError> {
    let data = read_part(archive, path, total)?;
    xml::parse_rels(&data, path)
}

/// Menyelesaikan `target` relatif terhadap `base_dir` (berakhir `/`), termasuk segmen `..`.
fn resolve(base_dir: &str, target: &str) -> String {
    if let Some(absolute) = target.strip_prefix('/') {
        return absolute.to_owned();
    }
    let mut segments: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for segment in target.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                segments.pop();
            }
            other => segments.push(other),
        }
    }
    segments.join("/")
}

fn read_optional(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    total: &mut usize,
) -> Result<Option<Vec<u8>>, PptxError> {
    let exists = match archive.by_name(name) {
        Ok(_) => true,
        Err(ZipError::FileNotFound) => false,
        Err(other) => return Err(malformed(name, other)),
    };
    if exists {
        read_part(archive, name, total).map(Some)
    } else {
        Ok(None)
    }
}

/// Membaca satu bagian dengan batas ukuran, rasio, dan total.
fn read_part(
    archive: &mut ZipArchive<Cursor<&[u8]>>,
    name: &str,
    total: &mut usize,
) -> Result<Vec<u8>, PptxError> {
    let mut entry = archive.by_name(name).map_err(|e| match e {
        ZipError::FileNotFound => PptxError::MissingPart(name.to_owned()),
        other => malformed(name, other),
    })?;
    if entry.size() > MAX_PART_BYTES as u64 {
        return Err(PptxError::TooLarge {
            what: format!("bagian {name}"),
            limit: MAX_PART_BYTES,
        });
    }
    let compressed = entry.compressed_size().max(1);
    if entry.size() / compressed > MAX_RATIO {
        return Err(PptxError::Ratio(name.to_owned()));
    }
    let mut data = Vec::new();
    entry
        .by_ref()
        .take(MAX_PART_BYTES as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| malformed(name, e))?;
    if data.len() > MAX_PART_BYTES {
        return Err(PptxError::TooLarge {
            what: format!("bagian {name}"),
            limit: MAX_PART_BYTES,
        });
    }
    *total += data.len();
    if *total > MAX_TOTAL_BYTES {
        return Err(PptxError::TooLarge {
            what: "seluruh isi arsip".to_owned(),
            limit: MAX_TOTAL_BYTES,
        });
    }
    Ok(data)
}
