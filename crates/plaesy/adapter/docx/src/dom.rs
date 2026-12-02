//! DOM kecil di atas event quick-xml. Dipakai pembaca agar logikanya sederhana.

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::{DocxError, Limits};

#[derive(Debug, Default)]
pub(crate) struct Element {
    pub(crate) name: String,
    pub(crate) attrs: Vec<(String, String)>,
    pub(crate) children: Vec<Node>,
}

#[derive(Debug)]
pub(crate) enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Elemen anak langsung, dalam urutan dokumen.
    pub(crate) fn elements(&self) -> impl Iterator<Item = &Element> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            Node::Text(_) => None,
        })
    }

    pub(crate) fn child(&self, name: &str) -> Option<&Element> {
        self.elements().find(|element| element.name == name)
    }

    /// Teks langsung di dalam elemen ini (tidak rekursif).
    pub(crate) fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Text(text) => Some(text.as_str()),
                Node::Element(_) => None,
            })
            .collect()
    }
}

/// Mengurai teks XML menjadi satu elemen akar. Menolak DTD dan kedalaman di atas batas.
pub(crate) fn parse(text: &str, limits: Limits) -> Result<Element, DocxError> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut stack: Vec<Element> = Vec::new();
    let mut root: Option<Element> = None;

    loop {
        let event = reader
            .read_event()
            .map_err(|error| DocxError::Xml(error.to_string()))?;
        match event {
            Event::Start(start) => {
                if stack.len() >= limits.max_depth {
                    return Err(DocxError::TooDeep(limits.max_depth));
                }
                stack.push(element_from(&start)?);
            }
            Event::Empty(start) => {
                if stack.len() >= limits.max_depth {
                    return Err(DocxError::TooDeep(limits.max_depth));
                }
                let element = element_from(&start)?;
                attach(&mut stack, &mut root, Node::Element(element))?;
            }
            Event::End(_) => {
                let element = stack
                    .pop()
                    .ok_or_else(|| DocxError::Xml("tag penutup tanpa pembuka".into()))?;
                attach(&mut stack, &mut root, Node::Element(element))?;
            }
            Event::Text(text) => {
                let value = text
                    .unescape()
                    .map_err(|error| DocxError::Xml(error.to_string()))?;
                if !stack.is_empty() {
                    attach(&mut stack, &mut root, Node::Text(value.into_owned()))?;
                }
            }
            Event::CData(data) => {
                if !stack.is_empty() {
                    let value = String::from_utf8_lossy(&data.into_inner()).into_owned();
                    attach(&mut stack, &mut root, Node::Text(value))?;
                }
            }
            Event::DocType(_) => return Err(DocxError::Dtd),
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err(DocxError::Xml("elemen belum ditutup".into()));
    }
    root.ok_or_else(|| DocxError::Xml("dokumen XML kosong".into()))
}

fn element_from(start: &quick_xml::events::BytesStart<'_>) -> Result<Element, DocxError> {
    let name = String::from_utf8_lossy(start.local_name().as_ref()).into_owned();
    let mut attrs = Vec::new();
    for attribute in start.attributes() {
        let attribute = attribute.map_err(|error| DocxError::Xml(error.to_string()))?;
        let key = String::from_utf8_lossy(attribute.key.local_name().as_ref()).into_owned();
        let value = attribute
            .unescape_value()
            .map_err(|error| DocxError::Xml(error.to_string()))?
            .into_owned();
        attrs.push((key, value));
    }
    Ok(Element {
        name,
        attrs,
        children: Vec::new(),
    })
}

fn attach(stack: &mut [Element], root: &mut Option<Element>, node: Node) -> Result<(), DocxError> {
    match stack.last_mut() {
        Some(parent) => {
            parent.children.push(node);
            Ok(())
        }
        None => match node {
            Node::Element(element) => {
                if root.is_some() {
                    return Err(DocxError::Xml("lebih dari satu elemen akar".into()));
                }
                *root = Some(element);
                Ok(())
            }
            // Teks di luar elemen akar diabaikan.
            Node::Text(_) => Ok(()),
        },
    }
}
