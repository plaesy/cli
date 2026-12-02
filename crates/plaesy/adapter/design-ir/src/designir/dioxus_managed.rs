//! Managed Dioxus block with a source map, read-back, and guarded merge (ADR 0010,
//! "Konversi" and "Kebijakan edit: B").
//!
//! [`render_block`] wraps the output of [`generate`] between a `BEGIN` and an `END` marker
//! and appends `SOURCE_MAP`: one `(node ID, start line, end line)` entry per element, with
//! line numbers counted inside the block (the `BEGIN` line is line 1). [`parse_managed`]
//! reads the block back from text: IDs, parents, kinds, scopes, and spans. [`check`]
//! compares that read-back with the IR. [`merge`] rewrites the block only when it still
//! matches the last generated block; text outside the block is kept as it is.
//!
//! The block must stay at the top of the file. The generated module starts with an inner
//! attribute (`#![allow(...)]`), which must come first. Text after `END` is free.

use std::fmt::Write as _;

use serde_json::Value;

use super::codegen::node_rows;
use super::dioxus_codegen::{generate, pascal_case};
use super::roundtrip::parse_literal;
use super::{array, str_of, DesignError, Loss};

/// Prefix of the marker line. The design ID follows it.
pub const BEGIN_PREFIX: &str = "// BEGIN plaesy design-ir/1 ";
/// The marker line that closes the block.
pub const END_MARK: &str = "// END plaesy design-ir/1";

/// Style keys that [`generate`] turns into inline CSS. Every other key is a loss.
const MAPPED_STYLE: &[&str] = &["fill", "text_color", "radius"];

/// One element read back from the generated code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub parent: Option<String>,
    pub kind: String,
    /// Name of the enclosing component or page function, for example `CpButton`.
    pub scope: String,
    pub component: Option<String>,
    /// Block-relative line of the element's opening line (1-based).
    pub start: usize,
    /// Block-relative line of the element's closing brace (1-based).
    pub end: usize,
}

/// A managed block read back from text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Managed {
    pub design_id: String,
    /// Elements in document order.
    pub nodes: Vec<Node>,
    /// The `SOURCE_MAP` entries as written: `(node ID, start line, end line)`.
    pub source_map: Vec<(String, usize, usize)>,
}

/// Result of [`check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub design_id: String,
    /// Number of IR nodes compared.
    pub nodes: usize,
    /// Human-readable differences. Empty means the read-back matches the IR exactly.
    pub mismatches: Vec<String>,
    /// Constructs the Dioxus target does not carry. Each one is reported, none is dropped.
    pub losses: Vec<Loss>,
}

/// Failure of [`merge`]. In every case the caller's file is not written.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum MergeError {
    #[error("blok plaesy design-ir tidak ditemukan di berkas")]
    NoManagedBlock,
    #[error(
        "blok yang dikelola diedit di luar generator (baris blok: {changed_lines:?}); berkas tidak ditulis"
    )]
    ManagedEdited { changed_lines: Vec<usize> },
    #[error(transparent)]
    Design(#[from] DesignError),
}

fn malformed(what: impl Into<String>) -> DesignError {
    DesignError::Malformed(what.into())
}

/// Generates the managed block for a valid document: marker, module text, source map, and
/// closing marker. Every line of the result belongs to the block.
pub fn render_block(doc: &Value) -> Result<String, DesignError> {
    let body = generate(doc)?;
    let design_id = str_of(doc, "id").unwrap_or("");
    // Body line i (0-based) is block line i + 2, because line 1 is the BEGIN marker.
    let numbered: Vec<(usize, &str)> = body
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 2, line))
        .collect();
    let nodes = parse_elements(&numbered)?;

    let mut out = format!("{BEGIN_PREFIX}{design_id}\n");
    out.push_str(&body);
    out.push_str("pub const SOURCE_MAP: &[(&str, usize, usize)] = &[\n");
    for node in &nodes {
        let _ = writeln!(out, "    ({:?}, {}, {}),", node.id, node.start, node.end);
    }
    out.push_str("];\n");
    out.push_str(END_MARK);
    out.push('\n');
    Ok(out)
}

/// Reads a managed block from `text`. Only the lines between the markers are read.
pub fn parse_managed(text: &str) -> Result<Managed, DesignError> {
    let lines: Vec<&str> = text.lines().collect();
    let begin = lines
        .iter()
        .position(|line| line.starts_with(BEGIN_PREFIX))
        .ok_or_else(|| malformed("baris BEGIN tidak ada"))?;
    let end = lines
        .iter()
        .rposition(|line| *line == END_MARK)
        .ok_or_else(|| malformed("baris END tidak ada"))?;
    if end <= begin {
        return Err(malformed("baris END ada sebelum BEGIN"));
    }
    let design_id = lines[begin][BEGIN_PREFIX.len()..].trim().to_string();

    // inner[i] is block line i + 2.
    let inner = &lines[begin + 1..end];
    let source_start = inner
        .iter()
        .position(|line| line.trim_start().starts_with("pub const SOURCE_MAP"))
        .ok_or_else(|| malformed("SOURCE_MAP tidak ada"))?;
    let body: Vec<(usize, &str)> = inner[..source_start]
        .iter()
        .enumerate()
        .map(|(i, line)| (i + 2, *line))
        .collect();
    let nodes = parse_elements(&body)?;

    let mut source_map = Vec::new();
    for raw in &inner[source_start + 1..] {
        let line = raw.trim();
        if line == "];" {
            break;
        }
        source_map.push(parse_entry(line)?);
    }
    Ok(Managed {
        design_id,
        nodes,
        source_map,
    })
}

/// Reads the element attributes `data-plaesy-id`, `data-plaesy-kind`, and
/// `data-plaesy-component`, and the nesting of `div`, `span`, and `img` elements.
fn parse_elements(lines: &[(usize, &str)]) -> Result<Vec<Node>, DesignError> {
    let mut nodes: Vec<Node> = Vec::new();
    // (index into nodes, indentation of the opening line)
    let mut open: Vec<(usize, usize)> = Vec::new();
    let mut scope = String::new();
    for &(number, raw) in lines {
        let trimmed = raw.trim();
        let indent = raw.len() - raw.trim_start().len();
        if let Some(rest) = trimmed.strip_prefix("pub fn ") {
            scope = rest.split('(').next().unwrap_or_default().to_string();
        } else if matches!(trimmed, "div {" | "span {" | "img {") {
            let parent = open.last().map(|&(i, _)| nodes[i].id.clone());
            nodes.push(Node {
                id: String::new(),
                parent,
                kind: String::new(),
                scope: scope.clone(),
                component: None,
                start: number,
                end: number,
            });
            open.push((nodes.len() - 1, indent));
        } else if trimmed == "}" {
            if open.last().is_some_and(|&(_, ind)| ind == indent) {
                if let Some((i, _)) = open.pop() {
                    nodes[i].end = number;
                }
            }
        } else if let Some(&(i, _)) = open.last() {
            if let Some(v) = trimmed.strip_prefix("\"data-plaesy-id\": ") {
                nodes[i].id = literal(v)?;
            } else if let Some(v) = trimmed.strip_prefix("\"data-plaesy-kind\": ") {
                nodes[i].kind = literal(v)?;
            } else if let Some(v) = trimmed.strip_prefix("\"data-plaesy-component\": ") {
                nodes[i].component = Some(literal(v)?);
            }
        }
    }
    if !open.is_empty() {
        return Err(malformed("elemen tidak tertutup"));
    }
    if nodes.iter().any(|n| n.id.is_empty()) {
        return Err(malformed("elemen tanpa data-plaesy-id"));
    }
    Ok(nodes)
}

fn literal(text: &str) -> Result<String, DesignError> {
    parse_literal(text).map(|(value, _)| value)
}

/// Reads one `SOURCE_MAP` entry such as `("nd_root", 3, 9),`.
fn parse_entry(line: &str) -> Result<(String, usize, usize), DesignError> {
    let rest = line
        .strip_prefix('(')
        .ok_or_else(|| malformed(format!("entri source map: {line}")))?;
    let (id, after) = parse_literal(rest)?;
    let tail = after
        .trim()
        .strip_prefix(',')
        .and_then(|s| s.trim().strip_suffix("),"))
        .ok_or_else(|| malformed(format!("entri source map: {line}")))?;
    let mut numbers = tail.split(',').map(|n| n.trim().parse::<usize>());
    match (numbers.next(), numbers.next(), numbers.next()) {
        (Some(Ok(start)), Some(Ok(end)), None) => Ok((id, start, end)),
        _ => Err(malformed(format!("angka source map: {line}"))),
    }
}

/// Round trip for one document: IR -> managed block -> read-back -> compare with the IR.
///
/// Compares the design ID, and for every node its ID, parent, kind, and enclosing scope,
/// in document order. It also checks that `SOURCE_MAP` has exactly one entry per node and
/// that each entry's span matches the element's lines.
pub fn check(doc: &Value) -> Result<Check, DesignError> {
    let block = render_block(doc)?;
    let managed = parse_managed(&block)?;
    let mut mismatches = Vec::new();

    let expected_id = str_of(doc, "id").unwrap_or("");
    if managed.design_id != expected_id {
        mismatches.push(format!("design id: {expected_id} != {}", managed.design_id));
    }

    let expected = node_rows(doc);
    if expected.len() != managed.nodes.len() {
        mismatches.push(format!(
            "jumlah node: {} != {}",
            expected.len(),
            managed.nodes.len()
        ));
    }
    for (i, (e, a)) in expected.iter().zip(&managed.nodes).enumerate() {
        let scope_fn = e
            .scope
            .split_once(':')
            .map(|(_, id)| pascal_case(id))
            .unwrap_or_default();
        let want = (
            e.id.as_str(),
            e.parent.as_deref(),
            e.kind.as_str(),
            scope_fn.as_str(),
        );
        let got = (
            a.id.as_str(),
            a.parent.as_deref(),
            a.kind.as_str(),
            a.scope.as_str(),
        );
        if want != got {
            mismatches.push(format!("node ke-{i}: {want:?} != {got:?}"));
        }
    }

    if managed.source_map.len() != managed.nodes.len() {
        mismatches.push(format!(
            "jumlah entri source map: {} != {}",
            managed.source_map.len(),
            managed.nodes.len()
        ));
    }
    for node in &managed.nodes {
        let entries: Vec<&(String, usize, usize)> = managed
            .source_map
            .iter()
            .filter(|(id, _, _)| *id == node.id)
            .collect();
        match entries.as_slice() {
            [(_, start, end)] => {
                if *start != node.start || *end != node.end {
                    mismatches.push(format!(
                        "source map {}: ({start}, {end}) != ({}, {})",
                        node.id, node.start, node.end
                    ));
                }
            }
            [] => mismatches.push(format!("source map {}: tidak ada entri", node.id)),
            _ => mismatches.push(format!("source map {}: entri ganda", node.id)),
        }
    }

    Ok(Check {
        design_id: managed.design_id,
        nodes: expected.len(),
        mismatches,
        losses: losses(doc),
    })
}

/// Constructs of a valid document that the Dioxus target does not carry.
///
/// `opaque` and `vector` nodes, `layout` (auto layout), the position fields (`x`, `y`,
/// `width`, `height`), and every style key other than `fill`, `text_color`, and `radius`.
pub fn losses(doc: &Value) -> Vec<Loss> {
    let mut out = Vec::new();
    for component in array(doc, "components") {
        if let Some(root) = component.get("root") {
            walk_losses(root, &mut out);
        }
    }
    for page in array(doc, "pages") {
        for frame in array(page, "frames") {
            walk_losses(frame, &mut out);
        }
    }
    out
}

fn walk_losses(node: &Value, out: &mut Vec<Loss>) {
    let id = str_of(node, "id").unwrap_or("?").to_string();
    let mut found: Vec<(String, String)> = Vec::new();
    match str_of(node, "type").unwrap_or("") {
        "opaque" => found.push((
            "opaque".to_string(),
            format!(
                "konstruksi '{}' tidak dipetakan",
                str_of(node, "construct").unwrap_or("?")
            ),
        )),
        "vector" => found.push((
            "vector".to_string(),
            "data path vektor tidak dibawa ke kode".to_string(),
        )),
        _ => {}
    }
    if node.get("layout").is_some() {
        found.push((
            "layout".to_string(),
            "auto layout belum dipetakan ke kode Dioxus".to_string(),
        ));
    }
    let positions: Vec<&str> = ["x", "y", "width", "height"]
        .into_iter()
        .filter(|key| node.get(*key).is_some())
        .collect();
    if !positions.is_empty() {
        found.push((
            "position".to_string(),
            format!(
                "{} tidak dibawa; kode memakai alur dokumen",
                positions.join(", ")
            ),
        ));
    }
    if let Some(style) = node.get("style").and_then(Value::as_object) {
        for key in style.keys().filter(|k| !MAPPED_STYLE.contains(&k.as_str())) {
            found.push((
                format!("style.{key}"),
                "properti style ini belum dipetakan".to_string(),
            ));
        }
    }
    for (construct, detail) in found {
        out.push(Loss {
            node: id.clone(),
            construct,
            detail,
        });
    }
    for child in array(node, "children") {
        walk_losses(child, out);
    }
}

/// Rewrites the managed block of `current` with the block for `doc`.
///
/// `last_block` is the block the generator wrote last time (the caller keeps it). If the
/// block in `current` differs from `last_block`, someone edited generated code. The merge
/// then fails with the changed block-relative lines and writes nothing. Text before and
/// after the block is kept unchanged.
pub fn merge(current: &str, last_block: &str, doc: &Value) -> Result<String, MergeError> {
    let lines: Vec<&str> = current.lines().collect();
    let begin = lines
        .iter()
        .position(|line| line.starts_with(BEGIN_PREFIX))
        .ok_or(MergeError::NoManagedBlock)?;
    let end = begin
        + lines[begin..]
            .iter()
            .position(|line| *line == END_MARK)
            .ok_or(MergeError::NoManagedBlock)?;

    let block = &lines[begin..=end];
    let last: Vec<&str> = last_block.lines().collect();
    if block != last.as_slice() {
        return Err(MergeError::ManagedEdited {
            changed_lines: changed_lines(block, &last),
        });
    }

    let new_block = render_block(doc)?;
    let mut out = String::new();
    for line in &lines[..begin] {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str(&new_block);
    for line in &lines[end + 1..] {
        out.push_str(line);
        out.push('\n');
    }
    Ok(out)
}

/// Block-relative line numbers (1-based) where `current` and `last` differ.
fn changed_lines(current: &[&str], last: &[&str]) -> Vec<usize> {
    let longest = current.len().max(last.len());
    (0..longest)
        .filter(|&i| current.get(i) != last.get(i))
        .map(|i| i + 1)
        .collect()
}
