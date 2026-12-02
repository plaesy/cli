//! Render `design-ir/1` ke SVG yang deterministik (ADR 0010).
//!
//! Cakupan: frame dengan layout `none` (posisi `x`/`y` per anak) dan `auto`
//! (arah, padding, dan gap), `rect`, `text`, serta placeholder untuk tipe lain.
//! Lebar teks adalah perkiraan (jumlah karakter x 0,6 x ukuran font), bukan metrik
//! font. Bayangan dan gambar tidak di-render. Setiap yang dilewati dicatat di
//! [`Rendered::notes`] agar kehilangan tampak, tidak diam-diam.

use std::collections::BTreeMap;

use serde_json::Value;

use super::validate::{is_token_ref, validate};
use super::{array, flatten_tokens, str_of, DesignError};

/// Jarak antar frame di halaman yang tidak memakai `x`.
const PAGE_GAP: f64 = 48.0;
/// Perkiraan lebar rata-rata glyph sebagai rasio ukuran font.
const CHAR_WIDTH_RATIO: f64 = 0.6;
/// Tinggi baris sebagai rasio ukuran font.
const LINE_HEIGHT_RATIO: f64 = 1.2;

/// Hasil render: dokumen SVG dan catatan tentang yang tidak di-render.
#[derive(Debug, Clone, PartialEq)]
pub struct Rendered {
    /// SVG lengkap, diakhiri newline.
    pub svg: String,
    /// Satu catatan per kekhususan yang dilewati, tanpa duplikat, dalam urutan kemunculan.
    pub notes: Vec<String>,
}

struct Ctx {
    tokens: BTreeMap<String, Value>,
    out: Vec<String>,
    notes: Vec<String>,
    width: f64,
    height: f64,
}

impl Ctx {
    fn note(&mut self, message: String) {
        if !self.notes.contains(&message) {
            self.notes.push(message);
        }
    }
}

/// Merender halaman `page_id` (atau halaman pertama bila `None`).
///
/// # Errors
///
/// Dokumen tidak lolos validasi, atau halaman yang diminta tidak ada.
pub fn render_svg(doc: &Value, page_id: Option<&str>) -> Result<Rendered, DesignError> {
    let errors = validate(doc);
    if !errors.is_empty() {
        return Err(DesignError::Invalid(errors));
    }
    let pages = array(doc, "pages");
    let page = match page_id {
        Some(id) => pages.iter().find(|p| str_of(p, "id") == Some(id)),
        None => pages.first(),
    }
    .ok_or_else(|| {
        DesignError::Malformed(format!(
            "halaman tidak ditemukan: {}",
            page_id.unwrap_or("(pertama)")
        ))
    })?;

    let mut ctx = Ctx {
        tokens: flatten_tokens(doc)
            .into_iter()
            .map(|(name, token)| {
                let value = token.get("$value").cloned().unwrap_or(Value::Null);
                (name, value)
            })
            .collect(),
        out: Vec::new(),
        notes: Vec::new(),
        width: 0.0,
        height: 0.0,
    };

    let mut cursor = 0.0;
    for frame in array(page, "frames") {
        let x = number(frame.get("x")).unwrap_or(cursor);
        let y = number(frame.get("y")).unwrap_or(0.0);
        let (w, _) = place(frame, x, y, &mut ctx);
        cursor = x + w + PAGE_GAP;
    }

    let w = ctx.width;
    let h = ctx.height;
    let body: String = ctx.out.concat();
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.2}\" height=\"{h:.2}\" viewBox=\"0 0 {w:.2} {h:.2}\">\n{body}</svg>\n"
    );
    Ok(Rendered {
        svg,
        notes: ctx.notes,
    })
}

/// Menempatkan `node` di (`x`, `y`) dan mengembalikan ukurannya (lebar, tinggi).
fn place(node: &Value, x: f64, y: f64, ctx: &mut Ctx) -> (f64, f64) {
    let kind = str_of(node, "type").unwrap_or("");
    let size = match kind {
        "frame" => place_frame(node, x, y, ctx),
        "rect" => {
            let w = number(node.get("width")).unwrap_or(0.0);
            let h = number(node.get("height")).unwrap_or(0.0);
            let fill = color(ctx, style(node, "fill"));
            if style(node, "shadow").is_some() {
                ctx.note("bayangan (shadow) dilewati".to_string());
            }
            let radius = dimension(ctx, style(node, "radius")).unwrap_or(0.0);
            ctx.out.push(rect_svg(x, y, w, h, fill.as_deref(), radius));
            (w, h)
        }
        "text" => place_text(node, x, y, ctx),
        other => {
            let w = number(node.get("width")).unwrap_or(0.0);
            let h = number(node.get("height")).unwrap_or(0.0);
            ctx.note(format!("tipe {other} dirender sebagai placeholder"));
            ctx.out.push(format!(
                "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" fill=\"none\" stroke=\"#94a3b8\" stroke-dasharray=\"4 2\" data-type=\"{}\"/>\n",
                escape(other)
            ));
            (w, h)
        }
    };
    ctx.width = ctx.width.max(x + size.0);
    ctx.height = ctx.height.max(y + size.1);
    size
}

fn place_frame(node: &Value, x: f64, y: f64, ctx: &mut Ctx) -> (f64, f64) {
    let layout = node.get("layout");
    let auto = layout.and_then(|l| str_of(l, "mode")) == Some("auto");
    let vertical = layout.and_then(|l| str_of(l, "direction")) != Some("horizontal");
    let padding = dimension(ctx, layout.and_then(|l| l.get("padding"))).unwrap_or(0.0);
    let gap = dimension(ctx, layout.and_then(|l| l.get("gap"))).unwrap_or(0.0);

    if style(node, "shadow").is_some() {
        ctx.note("bayangan (shadow) dilewati".to_string());
    }
    // Latar frame harus digambar sebelum anaknya, jadi slotnya dicadangkan dulu.
    let slot = ctx.out.len();
    ctx.out.push(String::new());

    // Ujung kanan dan bawah konten, relatif ke (x, y) frame.
    let mut extent_w = if auto { padding } else { 0.0 };
    let mut extent_h = if auto { padding } else { 0.0 };
    let mut used = 0.0;
    for child in array(node, "children") {
        let (cx, cy) = if auto {
            if vertical {
                (x + padding, y + padding + used)
            } else {
                (x + padding + used, y + padding)
            }
        } else {
            (
                x + number(child.get("x")).unwrap_or(0.0),
                y + number(child.get("y")).unwrap_or(0.0),
            )
        };
        let (cw, ch) = place(child, cx, cy, ctx);
        if auto {
            let main_len = if vertical { ch } else { cw };
            used += main_len + gap;
        }
        extent_w = extent_w.max(cx - x + cw);
        extent_h = extent_h.max(cy - y + ch);
    }

    let w = number(node.get("width")).unwrap_or(if auto {
        extent_w + padding
    } else {
        extent_w
    });
    let h = number(node.get("height")).unwrap_or(if auto {
        extent_h + padding
    } else {
        extent_h
    });
    let fill = color(ctx, style(node, "fill"));
    let radius = dimension(ctx, style(node, "radius")).unwrap_or(0.0);
    ctx.out[slot] = rect_svg(x, y, w, h, fill.as_deref(), radius);
    (w, h)
}

fn place_text(node: &Value, x: f64, y: f64, ctx: &mut Ctx) -> (f64, f64) {
    let text = str_of(node, "text").unwrap_or("");
    let font = style(node, "font").and_then(Value::as_str);
    let size = font
        .and_then(|name| ctx.tokens.get(name))
        .and_then(|value| str_of(value, "fontSize"))
        .and_then(parse_px)
        .unwrap_or(16.0);
    let fill = color(ctx, style(node, "text_color")).unwrap_or_else(|| "#000000".to_string());
    let w = number(node.get("width")).unwrap_or(text.chars().count() as f64 * size * CHAR_WIDTH_RATIO);
    let h = size * LINE_HEIGHT_RATIO;
    ctx.out.push(format!(
        "<text x=\"{x:.2}\" y=\"{:.2}\" font-size=\"{size:.2}\" fill=\"{}\">{}</text>\n",
        y + size,
        escape(&fill),
        escape(text)
    ));
    (w, h)
}

fn rect_svg(x: f64, y: f64, w: f64, h: f64, fill: Option<&str>, radius: f64) -> String {
    format!(
        "<rect x=\"{x:.2}\" y=\"{y:.2}\" width=\"{w:.2}\" height=\"{h:.2}\" rx=\"{radius:.2}\" fill=\"{}\"/>\n",
        escape(fill.unwrap_or("none"))
    )
}

fn style<'a>(node: &'a Value, key: &str) -> Option<&'a Value> {
    node.get("style").and_then(|style| style.get(key))
}

fn number(value: Option<&Value>) -> Option<f64> {
    value.and_then(Value::as_f64)
}

/// Warna dari referensi token atau nilai langsung. Referensi yang tidak bisa
/// diselesaikan menghasilkan `None`.
fn color(ctx: &Ctx, value: Option<&Value>) -> Option<String> {
    let text = value?.as_str()?;
    if is_token_ref(text) {
        ctx.tokens.get(text)?.as_str().map(str::to_string)
    } else {
        Some(text.to_string())
    }
}

/// Dimensi dari angka, string `Npx`, atau referensi token berkategori `space`/`radius`.
fn dimension(ctx: &Ctx, value: Option<&Value>) -> Option<f64> {
    let value = value?;
    if let Some(n) = value.as_f64() {
        return Some(n);
    }
    let text = value.as_str()?;
    if is_token_ref(text) {
        return ctx.tokens.get(text)?.as_str().and_then(parse_px);
    }
    parse_px(text)
}

fn parse_px(text: &str) -> Option<f64> {
    text.strip_suffix("px")?.parse().ok()
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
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

#[cfg(test)]
#[path = "render_test.rs"]
mod render_test;
