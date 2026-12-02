//! Importer and exporter for `design-ir/1` documents (ADR 0010, "Konversi"; input limits
//! from ADR 0009).
//!
//! The design source format is the Plaesy JSON form of `design-ir/1`. `import` reads and
//! checks a document from text. `export` writes the canonical text: keys sorted at every
//! level, two-space indent, one trailing newline. Exporting and importing again gives the
//! same document.

use serde_json::{Map, Value};

use super::lenient;
use super::validate::validate;
use super::{array, str_of, DesignError, Loss};

/// Largest accepted input, in bytes (ADR 0009).
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
/// Deepest accepted nesting. The root object counts as depth 1 (ADR 0009).
pub const MAX_DEPTH: usize = 64;

/// A document read from text, with what the reader had to note.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    pub doc: Value,
    /// Unknown fields moved into `extensions` by lenient reading (ADR 0009, section 2).
    pub warnings: Vec<String>,
    /// Opaque nodes in the source. They are kept as-is, but they are not mapped to any
    /// code target (ADR 0010).
    pub losses: Vec<Loss>,
}

/// Reads one `design-ir/1` document from `text`.
///
/// Returns a typed error for input over [`MAX_BYTES`], for nesting over [`MAX_DEPTH`],
/// for text that is not JSON, and for a document that fails validation. It never panics and
/// returns no partial document.
pub fn import(text: &str) -> Result<Imported, DesignError> {
    if text.len() > MAX_BYTES {
        return Err(DesignError::TooLarge { limit: MAX_BYTES });
    }
    let mut doc: Value = serde_json::from_str(text)
        .map_err(|e| DesignError::Malformed(format!("JSON tidak valid: {e}")))?;
    if depth(&doc) > MAX_DEPTH {
        return Err(DesignError::TooDeep { limit: MAX_DEPTH });
    }
    let warnings = lenient::apply(&mut doc);
    let errors = validate(&doc);
    if !errors.is_empty() {
        return Err(DesignError::Invalid(errors));
    }
    let losses = opaque_losses(&doc);
    Ok(Imported {
        doc,
        warnings,
        losses,
    })
}

/// Writes the canonical text of a valid document.
pub fn export(doc: &Value) -> Result<String, DesignError> {
    let errors = validate(doc);
    if !errors.is_empty() {
        return Err(DesignError::Invalid(errors));
    }
    let text = serde_json::to_string_pretty(&canonical(doc))
        .map_err(|e| DesignError::Malformed(format!("gagal menulis JSON: {e}")))?;
    Ok(format!("{text}\n"))
}

/// Nesting depth of containers. A scalar has depth 0; an object or array adds one.
pub fn depth(value: &Value) -> usize {
    match value {
        Value::Object(map) => 1 + map.values().map(depth).max().unwrap_or(0),
        Value::Array(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// Copy of `value` with object keys in sorted order, recursively.
fn canonical(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for key in keys {
                if let Some(child) = map.get(key) {
                    out.insert(key.clone(), canonical(child));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        other => other.clone(),
    }
}

/// One loss per opaque node in the source, with the construct and its source location.
fn opaque_losses(doc: &Value) -> Vec<Loss> {
    let mut out = Vec::new();
    for component in array(doc, "components") {
        if let Some(root) = component.get("root") {
            collect_opaque(root, &mut out);
        }
    }
    for page in array(doc, "pages") {
        for frame in array(page, "frames") {
            collect_opaque(frame, &mut out);
        }
    }
    out
}

fn collect_opaque(node: &Value, out: &mut Vec<Loss>) {
    let id = str_of(node, "id").unwrap_or("?");
    if str_of(node, "type") == Some("opaque") {
        let construct = str_of(node, "construct").unwrap_or("?");
        let source = str_of(node, "source").unwrap_or("?");
        out.push(Loss {
            node: id.to_string(),
            construct: "opaque".to_string(),
            detail: format!("konstruksi '{construct}' tidak dipetakan (sumber: {source})"),
        });
    }
    for child in array(node, "children") {
        collect_opaque(child, out);
    }
}
