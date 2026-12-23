//! Kutipan sebaris (AI Elements: Inline Citation). Model menulis `[[path]]` di dalam kalimat untuk file
//! yang dibaca; penanda hanya dijadikan kutipan bila path-nya ada di daftar sumber balasan itu. Penanda
//! lain, atau path yang tidak dibaca, tetap tampil sebagai teks biasa, supaya kutipan tidak dibuat-buat.

use dioxus::prelude::*;

/// Potongan teks balasan: teks biasa, atau kutipan ke satu sumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Segment {
    Text(String),
    Cite(String),
}

/// Memecah teks menjadi segmen. `known` berisi path sumber balasan ini.
#[must_use]
pub fn segments(text: &str, known: &[String]) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let after = &rest[open + 2..];
        let Some(close) = after.find("]]") else {
            break;
        };
        let inner = &after[..close];
        let is_path = !inner.is_empty() && !inner.contains('\n') && !inner.contains("[[");
        if is_path && known.iter().any(|path| path == inner) {
            if open > 0 {
                out.push(Segment::Text(rest[..open].to_owned()));
            }
            out.push(Segment::Cite(inner.to_owned()));
            rest = &after[close + 2..];
        } else {
            // Penanda tidak dikenal: teks sampai `[[` tetap biasa, lalu lanjut dari setelah `[[`.
            out.push(Segment::Text(rest[..open + 2].to_owned()));
            rest = after;
        }
    }
    if !rest.is_empty() {
        out.push(Segment::Text(rest.to_owned()));
    }
    merge_text(out)
}

/// Menggabungkan segmen teks yang berurutan, supaya hasilnya ringkas dan mudah diuji.
fn merge_text(parts: Vec<Segment>) -> Vec<Segment> {
    let mut merged: Vec<Segment> = Vec::new();
    for part in parts {
        match (merged.last_mut(), part) {
            (Some(Segment::Text(prev)), Segment::Text(next)) => prev.push_str(&next),
            (_, part) => merged.push(part),
        }
    }
    merged
}

/// Satu kutipan: nama file yang tampil di kalimat, dan keterangan saat disorot.
#[component]
pub fn InlineCitation(path: String) -> Element {
    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
    rsx! {
        span { class: "group relative inline-flex", tabindex: "0",
            span { class: "cursor-help rounded-sm border border-border bg-muted px-1 font-mono text-xs underline decoration-dotted underline-offset-2", "{name}" }
            span {
                role: "tooltip",
                class: "invisible absolute bottom-full left-0 z-10 mb-1 max-w-xs whitespace-normal break-all rounded-md border border-border bg-card px-2 py-1 text-xs text-muted-foreground opacity-0 shadow-md transition-opacity group-hover:visible group-hover:opacity-100 group-focus:visible group-focus:opacity-100",
                "Dibaca: {path}"
            }
        }
    }
}

/// Teks balasan dengan kutipan sebaris di tempat penanda `[[path]]`.
#[component]
pub fn CitedText(text: String, known: Vec<String>) -> Element {
    rsx! {
        p { class: "whitespace-pre-wrap break-words text-sm leading-relaxed",
            for (index, part) in segments(&text, &known).into_iter().enumerate() {
                match part {
                    Segment::Text(value) => rsx! { span { key: "{index}", "{value}" } },
                    Segment::Cite(path) => rsx! { InlineCitation { key: "{index}", path } },
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "citations_test.rs"]
mod citations_test;
