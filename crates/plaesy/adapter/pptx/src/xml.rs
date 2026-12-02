//! Pembaca XML kecil untuk bagian OOXML yang dibutuhkan. Nama elemen dicocokkan lewat local name.

use quick_xml::events::{BytesEnd, BytesStart, BytesText, Event};
use quick_xml::Reader;

use crate::error::{malformed, PptxError};

/// Relasi dari `.rels`.
#[derive(Debug, Clone)]
pub(crate) struct Rel {
    pub id: String,
    pub kind: String,
    pub target: String,
}

/// Satu bentuk teks di dalam slide atau catatan.
#[derive(Debug, Default, Clone)]
pub(crate) struct Shape {
    /// Tipe placeholder (`title`, `ctrTitle`, `body`, `obj`, ...). `None` untuk kotak teks biasa.
    pub ph: Option<String>,
    pub paragraphs: Vec<String>,
}

/// Hasil membaca satu slide.
#[derive(Debug, Default)]
pub(crate) struct SlideXml {
    pub shapes: Vec<Shape>,
    /// Jenis bagian yang tidak didukung, sesuai urutan kemunculan.
    pub losses: Vec<&'static str>,
}

/// Menjalankan `visit` untuk setiap event XML sampai akhir dokumen.
pub(crate) fn walk<F>(part: &str, data: &[u8], mut visit: F) -> Result<(), PptxError>
where
    F: FnMut(Event<'_>) -> Result<(), PptxError>,
{
    let mut reader = Reader::from_reader(data);
    let mut buf = Vec::new();
    loop {
        let event = reader
            .read_event_into(&mut buf)
            .map_err(|e| malformed(part, e))?;
        if matches!(event, Event::Eof) {
            break;
        }
        visit(event)?;
        buf.clear();
    }
    Ok(())
}

/// Nilai atribut pertama yang namanya lolos `wanted`.
pub(crate) fn attr_value<F>(
    start: &BytesStart<'_>,
    part: &str,
    wanted: F,
) -> Result<Option<String>, PptxError>
where
    F: Fn(&[u8]) -> bool,
{
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|e| malformed(part, e))?;
        if wanted(attribute.key.as_ref()) {
            let value = attribute.unescape_value().map_err(|e| malformed(part, e))?;
            return Ok(Some(value.into_owned()));
        }
    }
    Ok(None)
}

/// Atribut `name` pada elemen pertama bernama `element`, bila ada.
pub(crate) fn first_attr(
    data: &[u8],
    part: &str,
    element: &[u8],
    name: &[u8],
) -> Result<Option<String>, PptxError> {
    let mut found = None;
    walk(part, data, |event| {
        if found.is_none() {
            if let Event::Start(e) | Event::Empty(e) = &event {
                if e.local_name().as_ref() == element {
                    found = attr_value(e, part, |k| k == name)?;
                }
            }
        }
        Ok(())
    })?;
    Ok(found)
}

/// Semua relasi dalam `.rels`.
pub(crate) fn parse_rels(data: &[u8], part: &str) -> Result<Vec<Rel>, PptxError> {
    let mut rels = Vec::new();
    walk(part, data, |event| {
        if let Event::Start(e) | Event::Empty(e) = &event {
            if e.local_name().as_ref() == b"Relationship" {
                let id = attr_value(e, part, |k| k == b"Id")?;
                let kind = attr_value(e, part, |k| k == b"Type")?;
                let target = attr_value(e, part, |k| k == b"Target")?;
                if let (Some(id), Some(kind), Some(target)) = (id, kind, target) {
                    rels.push(Rel { id, kind, target });
                }
            }
        }
        Ok(())
    })?;
    Ok(rels)
}

/// Nilai `r:id` untuk setiap `sldId`, sesuai urutan.
pub(crate) fn slide_relationship_ids(data: &[u8], part: &str) -> Result<Vec<String>, PptxError> {
    let mut ids = Vec::new();
    walk(part, data, |event| {
        if let Event::Start(e) | Event::Empty(e) = &event {
            if e.local_name().as_ref() == b"sldId" {
                if let Some(id) = attr_value(e, part, |k| k.ends_with(b":id"))? {
                    ids.push(id);
                }
            }
        }
        Ok(())
    })?;
    Ok(ids)
}

/// Mengurai satu slide atau catatan menjadi bentuk teks dan daftar bagian yang hilang.
pub(crate) fn parse_slide(part: &str, data: &[u8]) -> Result<SlideXml, PptxError> {
    let mut parser = SlideParser {
        part: part.to_owned(),
        out: SlideXml::default(),
        shape: None,
        in_p: false,
        in_t: false,
        para: String::new(),
    };
    walk(part, data, |event| match event {
        Event::Start(e) => parser.start(&e, true),
        Event::Empty(e) => parser.start(&e, false),
        Event::End(e) => {
            parser.end(&e);
            Ok(())
        }
        Event::Text(t) => parser.text(&t),
        _ => Ok(()),
    })?;
    Ok(parser.out)
}

struct SlideParser {
    part: String,
    out: SlideXml,
    shape: Option<Shape>,
    in_p: bool,
    in_t: bool,
    para: String,
}

impl SlideParser {
    fn start(&mut self, e: &BytesStart<'_>, is_start: bool) -> Result<(), PptxError> {
        match e.local_name().as_ref() {
            b"sp" if is_start => self.shape = Some(Shape::default()),
            b"ph" => {
                let kind = attr_value(e, &self.part, |k| k == b"type")?
                    .unwrap_or_else(|| "obj".to_owned());
                if let Some(shape) = self.shape.as_mut() {
                    shape.ph = Some(kind);
                }
            }
            b"p" if is_start && self.shape.is_some() => {
                self.in_p = true;
                self.para.clear();
            }
            b"t" if self.in_p => self.in_t = true,
            b"graphicData" => {
                let uri = attr_value(e, &self.part, |k| k == b"uri")?.unwrap_or_default();
                let kind = if uri.contains("chart") {
                    "chart"
                } else if uri.contains("table") {
                    "table"
                } else {
                    "graphic"
                };
                self.out.losses.push(kind);
            }
            b"pic" => self.out.losses.push("picture"),
            b"grpSp" => self.out.losses.push("group"),
            b"cxnSp" => self.out.losses.push("connector"),
            b"oleObj" => self.out.losses.push("embedded"),
            b"timing" => self.out.losses.push("animation"),
            b"transition" => self.out.losses.push("transition"),
            _ => {}
        }
        Ok(())
    }

    fn end(&mut self, e: &BytesEnd<'_>) {
        match e.local_name().as_ref() {
            b"t" => self.in_t = false,
            b"p" if self.in_p => {
                self.in_p = false;
                if !self.para.trim().is_empty() {
                    if let Some(shape) = self.shape.as_mut() {
                        shape.paragraphs.push(self.para.clone());
                    }
                }
            }
            b"sp" => {
                if let Some(shape) = self.shape.take() {
                    self.out.shapes.push(shape);
                }
            }
            _ => {}
        }
    }

    fn text(&mut self, t: &BytesText<'_>) -> Result<(), PptxError> {
        if self.in_t {
            let value = t.unescape().map_err(|e| malformed(&self.part, e))?;
            self.para.push_str(&value);
        }
        Ok(())
    }
}
