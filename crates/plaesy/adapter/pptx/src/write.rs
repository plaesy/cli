//! Menulis `Deck` menjadi paket `.pptx` minimal.
//!
//! Setiap nama layout berbeda menjadi satu `slideLayout`. Slide tanpa layout memakai
//! [`DEFAULT_LAYOUT`]. Deck tanpa tema memakai [`DEFAULT_THEME`]. Karena itu, membaca hasil
//! tulis memberi nama tersebut, bukan `None`. Baris kosong pada catatan tidak dipertahankan.

use std::io::{Cursor, Write};

use plaesy_domain_presentation::{validate, Deck, Slide};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::PptxError;

/// Nama layout untuk slide yang tidak punya layout.
pub const DEFAULT_LAYOUT: &str = "Kosong";
/// Nama tema untuk deck yang tidak punya tema.
pub const DEFAULT_THEME: &str = "Plaesy";

const NS: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main""#;
const REL_NS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const REL_BASE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMPTY_TREE: &str =
    r#"<p:nvGrpSpPr><p:cNvPr id="1" name=""/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr/>"#;
const CLR_MAP: &str = r#"<p:clrMap bg1="lt1" tx1="dk1" bg2="lt2" tx2="dk2" accent1="accent1" accent2="accent2" accent3="accent3" accent4="accent4" accent5="accent5" accent6="accent6" hlink="hlink" folHlink="folHlink"/>"#;

/// Menulis deck menjadi bytes `.pptx`.
///
/// # Errors
///
/// [`PptxError::Model`] bila deck melanggar batas model, [`PptxError::Zip`] atau
/// [`PptxError::Io`] bila paket gagal ditulis.
pub fn write_pptx(deck: &Deck) -> Result<Vec<u8>, PptxError> {
    validate(deck)?;
    let theme = deck.theme.as_deref().unwrap_or(DEFAULT_THEME);
    let layouts = layout_names(&deck.slides);

    let mut parts: Vec<(String, String)> = Vec::new();
    parts.push(("[Content_Types].xml".into(), content_types(deck)));
    parts.push((
        "_rels/.rels".into(),
        relationships(&[("rId1", "officeDocument", "ppt/presentation.xml")]),
    ));
    parts.push(("ppt/presentation.xml".into(), presentation_xml(deck)));
    parts.push((
        "ppt/_rels/presentation.xml.rels".into(),
        presentation_rels(deck),
    ));

    parts.push((
        "ppt/slideMasters/slideMaster1.xml".into(),
        master_xml(&layouts),
    ));
    let master_targets: Vec<(String, String, String)> = layouts
        .iter()
        .enumerate()
        .map(|(i, _)| {
            (
                format!("rId{}", i + 1),
                "slideLayout".to_owned(),
                format!("../slideLayouts/slideLayout{}.xml", i + 1),
            )
        })
        .chain(std::iter::once((
            format!("rId{}", layouts.len() + 1),
            "theme".to_owned(),
            "../theme/theme1.xml".to_owned(),
        )))
        .collect();
    parts.push((
        "ppt/slideMasters/_rels/slideMaster1.xml.rels".into(),
        relationships_owned(&master_targets),
    ));
    for (i, name) in layouts.iter().enumerate() {
        let number = i + 1;
        parts.push((
            format!("ppt/slideLayouts/slideLayout{number}.xml"),
            layout_xml(name),
        ));
        parts.push((
            format!("ppt/slideLayouts/_rels/slideLayout{number}.xml.rels"),
            relationships(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]),
        ));
    }
    parts.push(("ppt/theme/theme1.xml".into(), theme_xml(theme)));
    parts.push(("ppt/theme/theme2.xml".into(), theme_xml(theme)));
    parts.push((
        "ppt/notesMasters/notesMaster1.xml".into(),
        notes_master_xml(),
    ));
    parts.push((
        "ppt/notesMasters/_rels/notesMaster1.xml.rels".into(),
        relationships(&[("rId1", "theme", "../theme/theme2.xml")]),
    ));

    for (index, slide) in deck.slides.iter().enumerate() {
        let number = index + 1;
        let layout_index = layouts
            .iter()
            .position(|name| name == slide_layout(slide))
            .unwrap_or(0);
        parts.push((format!("ppt/slides/slide{number}.xml"), slide_xml(slide)));
        let mut slide_rels = vec![(
            "rId1".to_owned(),
            "slideLayout".to_owned(),
            format!("../slideLayouts/slideLayout{}.xml", layout_index + 1),
        )];
        if let Some(notes) = slide.notes.as_deref() {
            parts.push((
                format!("ppt/notesSlides/notesSlide{number}.xml"),
                notes_xml(notes),
            ));
            parts.push((
                format!("ppt/notesSlides/_rels/notesSlide{number}.xml.rels"),
                relationships(&[
                    ("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"),
                    ("rId2", "slide", &format!("../slides/slide{number}.xml")),
                ]),
            ));
            slide_rels.push((
                "rId2".to_owned(),
                "notesSlide".to_owned(),
                format!("../notesSlides/notesSlide{number}.xml"),
            ));
        }
        parts.push((
            format!("ppt/slides/_rels/slide{number}.xml.rels"),
            relationships_owned(&slide_rels),
        ));
    }

    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in &parts {
        writer.start_file(name.as_str(), options)?;
        writer.write_all(body.as_bytes())?;
    }
    let cursor = writer.finish()?;
    Ok(cursor.into_inner())
}

fn slide_layout(slide: &Slide) -> &str {
    slide.layout.as_deref().unwrap_or(DEFAULT_LAYOUT)
}

/// Nama layout berbeda sesuai urutan kemunculan, minimal satu entri.
fn layout_names(slides: &[Slide]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for slide in slides {
        let name = slide_layout(slide);
        if !names.iter().any(|existing| existing == name) {
            names.push(name.to_owned());
        }
    }
    if names.is_empty() {
        names.push(DEFAULT_LAYOUT.to_owned());
    }
    names
}

fn content_types(deck: &Deck) -> String {
    let mut overrides = vec![
        ("/ppt/presentation.xml", "presentation.main+xml"),
        ("/ppt/slideMasters/slideMaster1.xml", "slideMaster+xml"),
        ("/ppt/theme/theme1.xml", "theme+xml"),
        ("/ppt/theme/theme2.xml", "theme+xml"),
        ("/ppt/notesMasters/notesMaster1.xml", "notesMaster+xml"),
    ];
    let layouts = layout_names(&deck.slides);
    let mut dynamic: Vec<String> = Vec::new();
    for index in 1..=layouts.len() {
        dynamic.push(format!("/ppt/slideLayouts/slideLayout{index}.xml"));
    }
    for (index, slide) in deck.slides.iter().enumerate() {
        let number = index + 1;
        dynamic.push(format!("/ppt/slides/slide{number}.xml"));
        if slide.notes.is_some() {
            dynamic.push(format!("/ppt/notesSlides/notesSlide{number}.xml"));
        }
    }
    let mut body = String::new();
    body.push_str(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    body.push_str(
        r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">"#,
    );
    body.push_str(r#"<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>"#);
    body.push_str(r#"<Default Extension="xml" ContentType="application/xml"/>"#);
    for (part, kind) in overrides.drain(..) {
        body.push_str(&format!(
            r#"<Override PartName="{part}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.{kind}"/>"#
        ));
    }
    for part in dynamic {
        let kind = if part.contains("/slideLayouts/") {
            "slideLayout+xml"
        } else if part.contains("/notesSlides/") {
            "notesSlide+xml"
        } else {
            "slide+xml"
        };
        body.push_str(&format!(
            r#"<Override PartName="{part}" ContentType="application/vnd.openxmlformats-officedocument.presentationml.{kind}"/>"#
        ));
    }
    body.push_str("</Types>");
    body
}

fn relationships(items: &[(&str, &str, &str)]) -> String {
    let owned: Vec<(String, String, String)> = items
        .iter()
        .map(|(id, kind, target)| ((*id).to_owned(), (*kind).to_owned(), (*target).to_owned()))
        .collect();
    relationships_owned(&owned)
}

fn relationships_owned(items: &[(String, String, String)]) -> String {
    let mut body = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#);
    body.push_str(&format!(r#"<Relationships xmlns="{REL_NS}">"#));
    for (id, kind, target) in items {
        let kind_url = if kind == "officeDocument" {
            format!("{REL_BASE}/officeDocument")
        } else {
            format!("{REL_BASE}/{kind}")
        };
        body.push_str(&format!(
            r#"<Relationship Id="{id}" Type="{kind_url}" Target="{}"/>"#,
            escape(target)
        ));
    }
    body.push_str("</Relationships>");
    body
}

fn presentation_rels(deck: &Deck) -> String {
    let mut items = vec![
        (
            "rId1".to_owned(),
            "slideMaster".to_owned(),
            "slideMasters/slideMaster1.xml".to_owned(),
        ),
        (
            "rId2".to_owned(),
            "notesMaster".to_owned(),
            "notesMasters/notesMaster1.xml".to_owned(),
        ),
    ];
    for index in 0..deck.slides.len() {
        items.push((
            format!("rId{}", index + 3),
            "slide".to_owned(),
            format!("slides/slide{}.xml", index + 1),
        ));
    }
    relationships_owned(&items)
}

fn presentation_xml(deck: &Deck) -> String {
    let mut slide_ids = String::new();
    for index in 0..deck.slides.len() {
        slide_ids.push_str(&format!(
            r#"<p:sldId id="{}" r:id="rId{}"/>"#,
            256 + index,
            index + 3
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id="2147483648" r:id="rId1"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id="rId2"/></p:notesMasterIdLst><p:sldIdLst>{slide_ids}</p:sldIdLst><p:sldSz cx="9144000" cy="6858000" type="screen4x3"/><p:notesSz cx="6858000" cy="9144000"/></p:presentation>"#
    )
}

fn master_xml(layouts: &[String]) -> String {
    let mut ids = String::new();
    for index in 0..layouts.len() {
        ids.push_str(&format!(
            r#"<p:sldLayoutId id="{}" r:id="rId{}"/>"#,
            2147483649u64 + index as u64,
            index + 1
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldMaster {NS}><p:cSld><p:spTree>{EMPTY_TREE}</p:spTree></p:cSld>{CLR_MAP}<p:sldLayoutIdLst>{ids}</p:sldLayoutIdLst></p:sldMaster>"#
    )
}

fn layout_xml(name: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sldLayout {NS}><p:cSld name="{}"><p:spTree>{EMPTY_TREE}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>"#,
        escape(name)
    )
}

fn notes_master_xml() -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notesMaster {NS}><p:cSld><p:spTree>{EMPTY_TREE}</p:spTree></p:cSld>{CLR_MAP}</p:notesMaster>"#
    )
}

fn theme_xml(name: &str) -> String {
    let colors = [
        ("dk1", "000000"),
        ("lt1", "FFFFFF"),
        ("dk2", "1F2937"),
        ("lt2", "E5E7EB"),
        ("accent1", "2563EB"),
        ("accent2", "7C3AED"),
        ("accent3", "059669"),
        ("accent4", "D97706"),
        ("accent5", "DC2626"),
        ("accent6", "0891B2"),
        ("hlink", "1D4ED8"),
        ("folHlink", "6D28D9"),
    ];
    let mut clr = String::new();
    for (slot, value) in colors {
        clr.push_str(&format!(
            r#"<a:{slot}><a:srgbClr val="{value}"/></a:{slot}>"#
        ));
    }
    let fill = r#"<a:solidFill><a:schemeClr val="phClr"/></a:solidFill>"#;
    let font = r#"<a:latin typeface="Calibri"/><a:ea typeface=""/><a:cs typeface=""/>"#;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><a:theme xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" name="{}"><a:themeElements><a:clrScheme name="Plaesy">{clr}</a:clrScheme><a:fontScheme name="Plaesy"><a:majorFont>{font}</a:majorFont><a:minorFont>{font}</a:minorFont></a:fontScheme><a:fmtScheme name="Plaesy"><a:fillStyleLst>{fill}{fill}{fill}</a:fillStyleLst><a:lnStyleLst><a:ln w="6350">{fill}</a:ln><a:ln w="12700">{fill}</a:ln><a:ln w="19050">{fill}</a:ln></a:lnStyleLst><a:effectStyleLst><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle><a:effectStyle><a:effectLst/></a:effectStyle></a:effectStyleLst><a:bgFillStyleLst>{fill}{fill}{fill}</a:bgFillStyleLst></a:fmtScheme></a:themeElements><a:objectDefaults/><a:extraClrSchemeLst/></a:theme>"#,
        escape(name)
    )
}

fn slide_xml(slide: &Slide) -> String {
    let mut shapes = String::new();
    let mut next_id = 2;
    if let Some(title) = &slide.title {
        shapes.push_str(&text_shape(
            next_id,
            "Judul",
            Some("title"),
            &[title.as_str()],
        ));
        next_id += 1;
    }
    if !slide.body.is_empty() {
        let paragraphs: Vec<&str> = slide.body.iter().map(String::as_str).collect();
        shapes.push_str(&text_shape(next_id, "Isi", Some("body-idx"), &paragraphs));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:sld {NS}><p:cSld><p:spTree>{EMPTY_TREE}{shapes}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sld>"#
    )
}

fn notes_xml(notes: &str) -> String {
    let paragraphs: Vec<&str> = notes.split('\n').collect();
    let shape = text_shape(2, "Catatan", Some("notes-body"), &paragraphs);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><p:notes {NS}><p:cSld><p:spTree>{EMPTY_TREE}{shape}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>"#
    )
}

/// Bentuk teks dengan placeholder. `kind` memakai `title`, `body-idx` (isi slide), atau
/// `notes-body` (catatan, `ph type="body"`).
fn text_shape(id: u32, name: &str, kind: Option<&str>, paragraphs: &[&str]) -> String {
    let ph = match kind {
        Some("title") => r#"<p:ph type="title"/>"#,
        Some("notes-body") => r#"<p:ph type="body" idx="1"/>"#,
        _ => r#"<p:ph idx="1"/>"#,
    };
    let mut body = String::new();
    for paragraph in paragraphs {
        body.push_str(&format!(
            r#"<a:p><a:r><a:rPr lang="id-ID"/><a:t>{}</a:t></a:r></a:p>"#,
            escape(paragraph)
        ));
    }
    format!(
        r#"<p:sp><p:nvSpPr><p:cNvPr id="{id}" name="{name}"/><p:cNvSpPr><a:spLocks noGrp="1"/></p:cNvSpPr><p:nvPr>{ph}</p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{body}</p:txBody></p:sp>"#
    )
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}
