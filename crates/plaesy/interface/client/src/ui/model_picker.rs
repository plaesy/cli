//! Pemilih model di bilah bawah composer (pola Hermes): nama model yang dipilih, tombol penalaran, dan
//! popover dengan pencarian, favorit, dan model yang terakhir dipakai. Daftarnya hanya berisi model yang
//! pernah dipilih atau difavoritkan di perangkat ini; server belum menyediakan katalog model.

use crate::features::chat::model_prefs;
use dioxus::prelude::*;

/// Tombol-tombol di composer. Tanpa label panjang supaya bilah bawah tetap ringkas.
const TRIGGER: &str = "inline-flex h-8 max-w-[16rem] items-center gap-1 rounded-md px-2 text-sm text-muted-foreground hover:bg-accent hover:text-foreground disabled:opacity-50";
/// Tingkat penalaran dan labelnya. Nilainya sama dengan yang diterima server di `chat.send`.
pub const THINKING_LEVELS: [(&str, &str); 4] = [
    ("off", "Tidak"),
    ("low", "Rendah"),
    ("medium", "Sedang"),
    ("high", "Tinggi"),
];
const PICKER_STYLE: &str = ".pk-level{height:2rem;border-radius:0.5rem;padding:0 0.625rem;font-size:0.875rem;line-height:1.25rem;color:var(--text-muted);background:transparent;}.pk-level:hover{color:var(--text);background:var(--surface-2);}.pk-level:disabled{opacity:0.5;}.pk-level-on,.pk-level-on:hover{color:#07141c;background:var(--brand);font-weight:500;}";
const ROW: &str =
    "flex w-full items-center gap-1 rounded-md px-2 py-1.5 text-left text-sm hover:bg-accent";

#[component]
pub fn ModelPicker(
    model: String,
    thinking: String,
    favorites: Vec<String>,
    recent: Vec<String>,
    disabled: bool,
    on_pick: EventHandler<String>,
    on_favorite: EventHandler<String>,
    on_thinking: EventHandler<String>,
) -> Element {
    let mut open = use_signal(|| false);
    let mut query = use_signal(String::new);
    let label = if model.trim().is_empty() {
        "Pilih model".to_owned()
    } else {
        model.clone()
    };
    let needle = query();
    let trimmed = needle.trim().to_owned();
    let typed = trimmed.clone();
    let exact = favorites.iter().chain(recent.iter()).any(|m| *m == trimmed) || model == trimmed;
    let shown_favorites: Vec<String> = favorites
        .iter()
        .filter(|m| model_prefs::matches(m, &needle))
        .cloned()
        .collect();
    let shown_recent: Vec<String> = recent
        .iter()
        .filter(|m| !favorites.contains(m) && model_prefs::matches(m, &needle))
        .cloned()
        .collect();
    let nothing = shown_favorites.is_empty() && shown_recent.is_empty();

    rsx! {
        div { class: "flex items-center gap-1",
            div { class: "relative",
                button {
                    r#type: "button",
                    class: TRIGGER,
                    "aria-haspopup": "listbox",
                    "aria-expanded": "{open()}",
                    disabled,
                    title: "Model untuk pesan berikutnya",
                    onclick: move |_| open.set(!open()),
                    span { class: "truncate", "{label}" }
                    span { class: "text-xs", "aria-hidden": "true", "▾" }
                }
                if open() {
                    // Lapisan transparan di belakang popover: klik di luar menutupnya.
                    div { class: "fixed inset-0 z-10", onclick: move |_| open.set(false) }
                    div {
                        role: "listbox",
                        "aria-label": "Pilih model",
                        class: "absolute bottom-full left-0 z-20 mb-2 flex max-h-80 w-72 flex-col gap-1 overflow-y-auto rounded-md border border-border bg-card p-1 shadow-lg",
                        input {
                            class: "h-8 rounded-md border border-input bg-background px-2 text-sm outline-none placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring",
                            placeholder: "Cari atau ketik nama model",
                            "aria-label": "Cari model",
                            value: "{needle}",
                            autofocus: true,
                            oninput: move |event| query.set(event.value()),
                            onkeydown: move |event| {
                                if event.key() == Key::Escape {
                                    open.set(false);
                                }
                            },
                        }
                        if !shown_favorites.is_empty() {
                            p { class: "px-2 pt-1 text-xs font-medium text-muted-foreground", "Favorit" }
                            for name in shown_favorites.iter() {
                                ModelRow {
                                    key: "f-{name}",
                                    name: name.clone(),
                                    selected: *name == model,
                                    favorite: true,
                                    on_pick: move |m: String| {
                                        on_pick.call(m);
                                        open.set(false);
                                    },
                                    on_favorite: move |m: String| on_favorite.call(m),
                                }
                            }
                        }
                        if !shown_recent.is_empty() {
                            p { class: "px-2 pt-1 text-xs font-medium text-muted-foreground", "Terakhir dipakai" }
                            for name in shown_recent.iter() {
                                ModelRow {
                                    key: "r-{name}",
                                    name: name.clone(),
                                    selected: *name == model,
                                    favorite: false,
                                    on_pick: move |m: String| {
                                        on_pick.call(m);
                                        open.set(false);
                                    },
                                    on_favorite: move |m: String| on_favorite.call(m),
                                }
                            }
                        }
                        if !trimmed.is_empty() && !exact && model_prefs::is_valid_name(&trimmed) {
                            button {
                                r#type: "button",
                                class: ROW,
                                onclick: move |_| {
                                    on_pick.call(typed.clone());
                                    open.set(false);
                                    query.set(String::new());
                                },
                                "Pakai \"{needle.trim()}\""
                            }
                        }
                        if nothing && trimmed.is_empty() {
                            p { class: "px-2 py-2 text-sm text-muted-foreground", "Belum ada model. Ketik nama model lalu pilih Pakai." }
                        }
                    }
                }
            }
            // Tingkat penalaran (pola Hermes: Tidak / Rendah / Sedang / Tinggi). Satu pilihan aktif.
            // Keadaan aktif memakai kelas, bukan atribut style: atribut style dinamis tidak diperbarui andal oleh Dioxus.
            style { {PICKER_STYLE} }
            div { class: "inline-flex items-center gap-2",
            span { class: "hidden text-xs text-muted-foreground md:inline", "Penalaran" }
            div {
                class: "inline-flex h-10 items-center gap-0.5 rounded-lg border border-border bg-background p-1",
                role: "radiogroup",
                "aria-label": "Tingkat penalaran",
                for (value, label) in THINKING_LEVELS.iter() {
                    button {
                        key: "{value}",
                        r#type: "button",
                        role: "radio",
                        "aria-checked": "{thinking == *value}",
                        disabled,
                        class: if thinking == *value { "pk-level pk-level-on" } else { "pk-level" },
                        title: "Penalaran: {label}",
                        onclick: {
                            let value = value.to_string();
                            move |_| on_thinking.call(value.clone())
                        },
                        "{label}"
                    }
                }
            }
            }
        }
    }
}

/// Satu baris model: pilih, dan bintang untuk favorit. Model yang dipilih diberi tanda centang.
#[component]
fn ModelRow(
    name: String,
    selected: bool,
    favorite: bool,
    on_pick: EventHandler<String>,
    on_favorite: EventHandler<String>,
) -> Element {
    let pick = name.clone();
    let star = name.clone();
    rsx! {
        div { class: "flex items-center gap-1",
            button {
                r#type: "button",
                role: "option",
                "aria-selected": "{selected}",
                class: ROW,
                onclick: move |_| on_pick.call(pick.clone()),
                span { class: "w-4", style: "color: var(--brand);", "aria-hidden": "true", if selected { "✓" } }
                span { class: "truncate", "{name}" }
            }
            button {
                r#type: "button",
                class: "h-7 w-7 shrink-0 rounded-md text-muted-foreground hover:bg-accent hover:text-foreground",
                "aria-label": if favorite { "Hapus dari favorit" } else { "Tambah ke favorit" },
                "aria-pressed": "{favorite}",
                onclick: move |_| on_favorite.call(star.clone()),
                if favorite { "★" } else { "☆" }
            }
        }
    }
}
