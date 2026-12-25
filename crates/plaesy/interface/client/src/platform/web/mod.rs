//! Renderer web untuk klien Plaesy.
//!
//! Di sini hanya glue browser dan state Dioxus: shell (navigasi dan guard), daftar flow, dan
//! editor. Aturan editor ada di `features::flow` (reducer, validasi, dokumen, inspect) dan
//! penyimpanan sesi di `features::store`. Penyimpanan bisa dari HTTP server (lewat /v1/documents)
//! atau fallback ke MemoryStore.

use crate::adapter::http::document_path;
use crate::adapter::http::web::{
    configured_api_base_url, get_json, is_server_available, put_json, validate_document,
};
use crate::features::flow::document::patch_document;
use crate::features::flow::inspect::{connect_candidates, flagged_modules, source_expression};
use crate::features::flow::layout::{
    canvas_size, grid_positions, layout, screen_origin, Position, CARD_HEIGHT, CARD_WIDTH,
};
use crate::features::flow::messages::{
    self as msg, action_message, describe, error_message, initial_status, palette_label,
    use_http_store,
};
use crate::features::flow::model::{
    edges, modules_from_flow_json, next_module_id, validate, ModuleView,
};
use crate::features::flow::reducer::{apply as apply_action, selection_after, Action};
use crate::features::flow::services::{self, generate_rust, list_flows, load_request, FLOW_KIND};
use crate::features::store::MemoryStore;
use crate::features::tasks::{
    board, decision_body, decisions_for, decode_tasks, needs_you, summary_line, topic_progress,
    Decision, TaskRow,
};
use crate::features::ApiClient;
use crate::shared::canvas::viewport::Viewport;
use crate::shell::{breadcrumb, nav, path_for, route, start_page, Guard, Page};
use crate::ui::components::{MUTED_SM, MUTED_XS, PANEL};
use crate::ui::editor_style::{EXTRA_STYLE, STYLE};
use crate::ui::palette::PALETTE;
mod project_page;
mod skills_page;
use dioxus::prelude::*;
use dioxus_shadcn::{
    badge::{Badge, BadgeVariant},
    card::Card,
};
use plaesy_adapter_codegen_rust::Generated;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::rc::Rc;

const FIXTURE: &str = include_str!("kirim-faktur.json");

/// Membungkus CSS lama dalam layer `legacy`, yang diurutkan paling rendah (lihat `scripts/build-web-css.py`).
/// Dengan begitu utilitas Tailwind menang atas aturan lama yang bertabrakan, dan aturan lama tetap
/// berlaku untuk properti yang tidak disentuh Tailwind.
fn layered(css: &str) -> String {
    format!("@layer legacy {{ {css} }}")
}

/// Token warna aplikasi (navy), menggantikan token ungu-abu shadcn untuk tema gelap. Selektor
/// `.app-shell.dark` lebih spesifik daripada `.dark` dari shadcn, sehingga kartu, tombol, dan
/// input memakai keluarga warna yang sama dengan latar halaman.
const APP_TOKENS: &str = r#"
.app-shell.dark{--background:var(--bg);--foreground:var(--text);--card:var(--surface);--card-foreground:var(--text);--popover:var(--surface);--popover-foreground:var(--text);--primary:var(--text-strong);--primary-foreground:var(--bg);--secondary:var(--surface-2);--secondary-foreground:var(--text);--muted:var(--surface-2);--muted-foreground:var(--text-muted);--accent:var(--surface-3);--accent-foreground:var(--text);--border:var(--line-strong);--input:var(--line-strong);--ring:var(--accent)}
"#;

/// Layout shell gaya libredesk: rail ikon di kiri, lalu area kerja di kanan. Setiap halaman mengisi
/// area kerja dengan sidebar dan panelnya sendiri.
const SHELL_STYLE: &str = r#"
.app-shell{display:flex;min-height:100vh}
.rail{width:72px;flex:none;display:flex;flex-direction:column;align-items:center;gap:6px;padding:14px 0;background:var(--bg);border-right:1px solid var(--line-strong)}
.rail-brand{width:36px;height:36px;margin-bottom:12px;border-radius:9px;background:var(--surface-2);display:grid;place-items:center}
.rail-item{width:60px;display:flex;flex-direction:column;align-items:center;gap:4px;padding:8px 0;border-radius:8px;background:transparent;color:var(--text-muted);font-size:11px;cursor:pointer}
.rail-item:hover{background:var(--surface-2);color:var(--text)}
.rail-item[aria-current="page"]{background:var(--surface-3);color:var(--text)}
.rail-icon{width:20px;height:20px}
.workspace-root{flex:1;min-width:0;display:flex;flex-direction:column}
"#;

/// Ikon rail untuk setiap halaman utama, dipilih dari label agar daftar halaman tidak berubah.
fn rail_icon(label: &str) -> Element {
    let path = match label {
        "Chat" => "M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z",
        "Task" => "M9 11l3 3L22 4M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11",
        "Flow" => "M6 3v12M18 9a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM6 21a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM18 9a9 9 0 0 1-9 9",
        _ => "M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6",
    };
    rsx! {
        svg {
            class: "rail-icon",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "2",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": "true",
            path { d: path }
        }
    }
}

pub fn run() {
    dioxus::launch(App);
}

#[component]
fn App() -> Element {
    // Penyimpanan sesi diisi dengan dokumen contoh sekali saat aplikasi dimuat.
    let store = use_hook(|| Rc::new(seeded_store()));
    // Halaman awal mengikuti path di bilah alamat, sehingga reload membuka halaman yang sama.
    let mut page = use_signal(|| start_page(&current_path()));
    // Setiap perubahan halaman dicatat di riwayat browser, kecuali URL sudah sesuai.
    use_effect(move || {
        let current = page();
        if matches!(current, Page::NotFound) {
            return;
        }
        let target = path_for(&current);
        if current_path() != target {
            push_path(&target);
        }
    });
    // Tombol kembali dan maju mengubah URL. Halaman mengikuti path yang baru.
    use_future(move || async move {
        let mut popped = dioxus::document::eval(
            "window.addEventListener('popstate', () => dioxus.send(window.location.pathname));",
        );
        while let Ok(path) = popped.recv::<String>().await {
            page.set(route(&path));
        }
    });
    // Jawaban probe: `Some(true)` bila server dipakai sebagai penyimpanan. Diisi sekali.
    let mut probe = use_signal(|| None::<bool>);
    let probe_store = store.clone();
    use_future(move || {
        let store = probe_store.clone();
        async move {
            let configured = configured_api_base_url(option_env!("PLAESY_WEB_API_BASE_URL"));
            let answered = match &configured {
                Some(base_url) => is_server_available(base_url).await,
                None => false,
            };
            if let (true, Some(base_url)) = (answered, &configured) {
                load_seed_from_server(base_url, &store).await;
            }
            probe.set(Some(use_http_store(configured.is_some(), answered)));
        }
    });
    // Server diperiksa sekali saat aplikasi dimuat. Bila server menjawab, draf disimpan ke server
    // dan flow contoh dimuat dari sana. Sebelum jawaban probe, halaman belum menampilkan editor.
    let Some(server_available) = probe() else {
        return rsx! { main { class: "error-page", h1 { "Memeriksa server" } } };
    };
    let guard = Guard::new(&[
        "flow:read",
        "data:read",
        "documents:read",
        "tasks:read",
        "chat:read",
        "settings:read",
    ]);
    // Tab navigasi hanya untuk halaman yang punya layar, dan labelnya berasal dari breadcrumb.
    let tabs: Vec<(Page, String)> = nav(&guard)
        .into_iter()
        .map(|tab| {
            let label = breadcrumb(&tab).first().cloned().unwrap_or_default();
            (tab, label)
        })
        .collect();
    let current = page();
    let current_section = breadcrumb(&current).first().cloned().unwrap_or_default();
    let content = if guard.allows(&current) {
        match current {
            Page::FlowList => rsx! {
                FlowList {
                    store: store.clone(),
                    on_open: move |id: String| page.set(Page::FlowEditor(id)),
                    on_create: {
                        let store = store.clone();
                        move |_| {
                            let id = create_flow(&store);
                            page.set(Page::FlowEditor(id));
                        }
                    },
                }
            },
            Page::FlowEditor(id) => {
                let key_text = id.clone();
                rsx! {
                    FlowEditor { key: "{key_text}", store: store.clone(), flow_id: id, server_available }
                }
            }
            Page::DataList | Page::DataEditor(_) => rsx! {
                main { class: "error-page", h1 { "Data" }, p { "Belum tersedia di klien web." } }
            },
            Page::TaskList => rsx! { TaskBoard {} },
            Page::Chat => rsx! { crate::platform::web_chat::ChatApp {} },
            Page::Skills => rsx! { skills_page::SkillsPage {} },
            Page::Project => rsx! { project_page::ProjectPage {} },
            Page::Settings => rsx! { SettingsPage {} },
            Page::Document { .. } | Page::NotFound => rsx! {
                main { class: "error-page", h1 { "Halaman tidak ditemukan" } }
            },
        }
    } else {
        rsx! { main { class: "error-page", h1 { "Akses ditolak" } } }
    };

    rsx! {
        // Tailwind (token dioxus-shadcn + utilitas), dibangun oleh scripts/build-web-css.py.
        document::Stylesheet { href: asset!("/assets/tailwind.css") }
        style { {layered(STYLE)} } style { {layered(EXTRA_STYLE)} }
        style { {PALETTE} } style { {APP_TOKENS} } style { {SHELL_STYLE} }
        div { class: "app-shell dark",
            nav { class: "rail", "aria-label": "Navigasi utama",
                div { class: "rail-brand", "aria-hidden": "true", span { class: "brand-mark" } }
                for (tab, label) in tabs {
                    button {
                        class: "rail-item",
                        title: "{label}",
                        "aria-label": "{label}",
                        "aria-current": if breadcrumb(&tab).first() == Some(&current_section) { "page" } else { "false" },
                        onclick: move |_| page.set(tab.clone()),
                        {rail_icon(&label)}
                        span { "{label}" }
                    }
                }
            }
            div { class: "workspace-root", {content} }
        }
    }
}

/// Path di bilah alamat browser. Bila tidak bisa dibaca, dipakai "/".
fn current_path() -> String {
    js_sys::eval("window.location.pathname")
        .ok()
        .and_then(|value| value.as_string())
        .unwrap_or_else(|| "/".to_owned())
}

/// Menambah entri riwayat browser untuk `path`. Path di-encode sebagai literal JavaScript.
fn push_path(path: &str) {
    if let Ok(literal) = serde_json::to_string(path) {
        let _ = js_sys::eval(&format!("history.pushState(null, '', {literal})"));
    }
}

/// Menyalin flow contoh dari server ke penyimpanan sesi, bila server punya salinannya. Kalau
/// server belum punya, flow contoh tetap dari fixture dan disimpan ke server saat draf disimpan.
async fn load_seed_from_server(base_url: &str, store: &MemoryStore) {
    let id = seed_flow_id();
    let url = format!("{base_url}{}", services::flow_path(&id));
    if let Ok(document) = get_json(&url).await {
        let _ = services::save(store, &id, &document.to_string());
    }
}

/// Id flow dari dokumen contoh. Dipakai sebagai halaman pertama.
fn seed_flow_id() -> String {
    serde_json::from_str::<Value>(FIXTURE)
        .ok()
        .and_then(|doc| doc.get("id").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| "flw_seed".to_owned())
}

fn seeded_store() -> MemoryStore {
    let store = MemoryStore::default();
    let _ = services::save(&store, &seed_flow_id(), FIXTURE);
    store
}

/// Membuat flow kosong dengan id yang belum dipakai, menyimpannya, dan mengembalikan id-nya.
fn create_flow(store: &MemoryStore) -> String {
    let mut n = 1;
    let id = loop {
        let candidate = format!("flw_baru_{n}");
        if store.send(load_request(&candidate)).is_err() {
            break candidate;
        }
        n += 1;
    };
    let doc = json!({
        "ir": "flow-ir/1",
        "id": id,
        "version": 1,
        "name": "Flow baru",
        "inputs": {},
        "outputs": {},
        "scope": [],
        "modules": [],
        "failure_handler": null,
        "early_return": null
    });
    let _ = services::save(store, &id, &doc.to_string());
    id
}

/// Papan task baca saja. Memakai jalur yang sama dengan tab Task chat (BFF bila ada sesi, lihat
/// `platform::web_chat`). Tanpa sesi, halaman menjelaskan alasannya alih-alih papan kosong.
#[component]
fn TaskBoard() -> Element {
    // Pesan hasil keputusan, dan penghitung yang dinaikkan agar papan dimuat ulang.
    let notice = use_signal(String::new);
    let refresh = use_signal(|| 0u32);
    let state = use_resource(move || async move {
        let _ = refresh();
        let body = crate::platform::web_chat::fetch_tasks_body().await?;
        decode_tasks(&body)
    });
    // Status yang dipilih di sidebar. Kosong berarti semua kolom ditampilkan.
    let mut only = use_signal(|| None::<String>);
    let body: Element = match &*state.read() {
        None => rsx! { p { class: MUTED_SM, "Memuat task…" } },
        Some(Err(reason)) => rsx! {
            p { class: MUTED_SM, "Task tidak tersedia: {reason}" }
        },
        Some(Ok(rows)) => {
            let summary = summary_line(rows);
            let waiting = needs_you(rows);
            let progress = topic_progress(rows);
            let columns = board(rows);
            let shown: Vec<_> = columns
                .iter()
                .filter(|column| {
                    only()
                        .as_deref()
                        .is_none_or(|status| status == column.status)
                })
                .cloned()
                .collect();
            let counts: Vec<(String, usize)> = columns
                .iter()
                .map(|c| (c.status.clone(), c.tasks.len()))
                .collect();
            rsx! {
                div { class: "flex gap-6",
                    aside { class: "flex w-56 shrink-0 flex-col gap-1", "aria-label": "Filter status",
                        p { class: "px-2 pb-2 text-xs font-medium text-muted-foreground", "Status" }
                        button {
                            class: if only().is_none() { "flex items-center justify-between rounded-md bg-accent px-3 py-2 text-sm text-accent-foreground" } else { "flex items-center justify-between rounded-md px-3 py-2 text-sm text-muted-foreground hover:bg-accent" },
                            style: if only().is_none() { "" } else { "background: transparent;" },
                            "aria-current": "{only().is_none()}",
                            onclick: move |_| only.set(None),
                            span { "Semua" }
                        }
                        for (status, count) in counts {
                            button {
                                key: "{status}",
                                class: if only().as_deref() == Some(status.as_str()) { "flex items-center justify-between rounded-md bg-accent px-3 py-2 text-sm text-accent-foreground capitalize" } else { "flex items-center justify-between rounded-md px-3 py-2 text-sm text-muted-foreground capitalize hover:bg-accent" },
                                style: if only().as_deref() == Some(status.as_str()) { "" } else { "background: transparent;" },
                                "aria-current": "{only().as_deref() == Some(status.as_str())}",
                                onclick: {
                                    let target = status.clone();
                                    move |_| only.set(Some(target.clone()))
                                },
                                span { "{status}" }
                                Badge { variant: BadgeVariant::Secondary, "{count}" }
                            }
                        }
                    }
                    div { class: "flex min-w-0 flex-1 flex-col gap-4",
                        p { class: MUTED_SM, "{summary}" }
                        p { role: "status", class: MUTED_SM, "{notice}" }
                        if !progress.is_empty() {
                            section { "aria-label": "Kemajuan topic", class: "flex flex-col gap-3 rounded-xl border border-border bg-card p-4",
                                h2 { class: "text-sm font-semibold", "Kemajuan per topic" }
                                for item in progress {
                                    div { key: "{item.topic}", class: "flex flex-col gap-1",
                                        div { class: "flex items-center justify-between gap-2 text-xs",
                                            span { class: "truncate font-medium", "{item.topic}" }
                                            span { class: "text-muted-foreground", "{item.done}/{item.total} selesai · {item.percent}%" }
                                        }
                                        div { class: "h-2 w-full overflow-hidden rounded-full bg-muted",
                                            div { class: "h-full bg-primary", style: "width: {item.percent}%;" }
                                        }
                                        if item.blocked > 0 {
                                            span { class: "text-xs", style: "color: #F6C9CE;", "{item.blocked} terblokir" }
                                        }
                                    }
                                }
                            }
                        }
                        if !waiting.is_empty() {
                            section { "aria-label": "Perlu Anda", class: "flex flex-col gap-2 rounded-xl border border-border bg-card p-4",
                                h2 { class: "text-sm font-semibold", "Perlu Anda ({waiting.len()})" }
                                ul { class: "m-0 flex list-none flex-col gap-2 p-0",
                                    for task in waiting {
                                        li { key: "{task.spec}/{task.name}", class: "flex flex-wrap items-center justify-between gap-2",
                                            div { class: "flex min-w-0 flex-col",
                                                strong { class: "truncate text-sm font-medium", "{task.title}" }
                                                span { class: "text-xs", style: "color: var(--text-soft);", "{task.name} · {task.status}" }
                                            }
                                            DecisionButtons { name: task.name.clone(), status: task.status.clone(), notice, refresh }
                                        }
                                    }
                                }
                            }
                        }
                        div { class: "grid gap-4", style: "grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));",
                    for column in shown {
                        Card {
                            key: "{column.status}",
                            class: "gap-3 p-4",
                            section { "aria-label": "{column.status}", class: "flex flex-col gap-3",
                                div { class: "flex items-center justify-between",
                                    h2 { class: "text-sm font-semibold capitalize", "{column.status}" }
                                    Badge { variant: BadgeVariant::Secondary, "{column.tasks.len()}" }
                                }
                                ul { class: "m-0 flex list-none flex-col gap-2 p-0",
                                    if column.tasks.is_empty() {
                                        li { class: "py-6 text-center {MUTED_XS}", "Kosong" }
                                    }
                                    for task in column.tasks {
                                        {task_card(&task, notice, refresh)}
                                    }
                                }
                            }
                        }
                    }
                        }
                    }
                }
            }
        }
    };
    rsx! {
        main { class: "flex w-full flex-col gap-6 p-6",
            h1 { class: "text-2xl font-semibold tracking-tight", "Task" }
            {body}
        }
    }
}

/// Halaman Settings: provider, model, endpoint, dan API key untuk chat. Kunci tidak pernah dibaca
/// balik; kolom kunci selalu kosong, dan kosong berarti kunci yang tersimpan tetap dipakai.
/// File konteks proyek: isi file di folder kerja disisipkan ke setiap balasan yang memakai tool.
#[component]
fn ContextField() -> Element {
    use crate::features::settings::CONTEXT_PATH_MAX;
    let mut path = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut hydrated = use_signal(|| false);
    let loaded = use_resource(|| async move { crate::platform::web_chat::fetch_context().await });
    use_effect(move || {
        if !hydrated() {
            if let Some(Ok(value)) = &*loaded.read() {
                path.set(value.clone());
                hydrated.set(true);
            }
        }
    });
    rsx! {
        div { class: "grid gap-2",
            label { class: "text-sm font-medium", r#for: "context-path", "File konteks proyek" }
            div { class: "flex flex-wrap items-center gap-2",
                input {
                    id: "context-path",
                    r#type: "text",
                    maxlength: "{CONTEXT_PATH_MAX}",
                    placeholder: "AGENTS.md",
                    class: "h-9 w-full max-w-md rounded-md border border-input bg-background px-3 text-sm outline-none placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring",
                    value: "{path}",
                    oninput: move |event| path.set(event.value()),
                }
                button {
                    r#type: "button",
                    class: "h-9 rounded-md border border-border px-3 text-sm hover:bg-accent",
                    onclick: move |_| {
                        let value = path();
                        spawn(async move {
                            let message = match crate::platform::web_chat::save_context(&value).await {
                                Ok(saved) if saved.is_empty() => "Konteks dinonaktifkan.".to_owned(),
                                Ok(saved) => format!("Konteks disimpan: {saved}. Dibaca dari folder kerja pada balasan berikutnya."),
                                Err(error) => format!("Gagal menyimpan: {error}"),
                            };
                            status.set(message);
                        });
                    },
                    "Simpan"
                }
                span { class: MUTED_SM, role: "status", "{status}" }
            }
            p { class: MUTED_XS, "Path relatif terhadap folder kerja. Kosongkan untuk menonaktifkan. Hanya file di dalam folder kerja yang dibaca." }
        }
    }
}

/// Personality: gaya dan peran tambahan untuk setiap balasan. Ditambahkan setelah instruksi dasar.
#[component]
fn PersonalityField() -> Element {
    use crate::features::settings::PERSONALITY_MAX;
    let mut text = use_signal(String::new);
    let mut status = use_signal(String::new);
    // Dimuat sekali. Tanpa penanda ini, nilai kosong (default) membuat efek terus menulis ulang dan
    // membekukan halaman.
    let mut hydrated = use_signal(|| false);
    let loaded =
        use_resource(|| async move { crate::platform::web_chat::fetch_personality().await });
    use_effect(move || {
        if !hydrated() {
            if let Some(Ok(value)) = &*loaded.read() {
                text.set(value.clone());
                hydrated.set(true);
            }
        }
    });
    let count = text().chars().count();
    rsx! {
        div { class: "grid gap-2",
            label { class: "text-sm font-medium", r#for: "personality-text", "Personality" }
            textarea {
                id: "personality-text",
                rows: "4",
                maxlength: "{PERSONALITY_MAX}",
                placeholder: "Contoh: jawab singkat dan gunakan bahasa santai.",
                class: "w-full rounded-md border border-input bg-background px-3 py-2 text-sm outline-none placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring",
                value: "{text}",
                oninput: move |event| text.set(event.value()),
            }
            div { class: "flex flex-wrap items-center gap-2",
                button {
                    r#type: "button",
                    class: "h-9 rounded-md border border-border px-3 text-sm hover:bg-accent",
                    onclick: move |_| {
                        let value = text();
                        spawn(async move {
                            let message = match crate::platform::web_chat::save_personality(&value).await {
                                Ok(_) => "Personality disimpan. Berlaku untuk balasan berikutnya.".to_owned(),
                                Err(error) => format!("Gagal menyimpan: {error}"),
                            };
                            status.set(message);
                        });
                    },
                    "Simpan"
                }
                span { class: MUTED_SM, role: "status", "{status}" }
                span { class: MUTED_XS, "{count}/{PERSONALITY_MAX}" }
            }
            p { class: MUTED_XS, "Ditambahkan di belakang instruksi dasar. Tidak menggantikan aturan pemakaian tool." }
        }
    }
}

/// Masa simpan riwayat chat. Disimpan di server; berlaku saat server dijalankan berikutnya.
#[component]
fn RetentionField() -> Element {
    use crate::features::settings::{retention_valid, RETENTION_MAX, RETENTION_MIN};
    let mut days = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut hydrated = use_signal(|| false);
    let loaded = use_resource(|| async move { crate::platform::web_chat::fetch_retention().await });
    use_effect(move || {
        if !hydrated() {
            if let Some(Ok(value)) = &*loaded.read() {
                days.set(value.to_string());
                hydrated.set(true);
            }
        }
    });
    rsx! {
        div { class: "grid gap-2",
            label { class: "text-sm font-medium", r#for: "retention-days", "Simpan riwayat chat (hari)" }
            div { class: "flex flex-wrap items-center gap-2",
                input {
                    id: "retention-days",
                    r#type: "number",
                    min: "{RETENTION_MIN}",
                    max: "{RETENTION_MAX}",
                    class: "h-9 w-32 rounded-md border border-input bg-background px-3 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    value: "{days}",
                    oninput: move |event| days.set(event.value()),
                }
                button {
                    r#type: "button",
                    class: "h-9 rounded-md border border-border px-3 text-sm hover:bg-accent",
                    onclick: move |_| {
                        let parsed = days().trim().parse::<u32>().ok();
                        match parsed {
                            Some(value) if retention_valid(value) => {
                                spawn(async move {
                                    let message = match crate::platform::web_chat::save_retention(value).await {
                                        Ok(saved) => format!("Disimpan: {saved} hari. Berlaku saat server dijalankan ulang."),
                                        Err(error) => format!("Gagal menyimpan: {error}"),
                                    };
                                    status.set(message);
                                });
                            }
                            _ => status.set(format!("Masukkan {RETENTION_MIN}–{RETENTION_MAX} hari.")),
                        }
                    },
                    "Simpan"
                }
                span { class: MUTED_SM, role: "status", "{status}" }
            }
            p { class: MUTED_XS, "Thread yang tidak dibuka selama masa ini dihapus saat server dijalankan." }
        }
    }
}

#[component]
fn SettingsPage() -> Element {
    use crate::features::settings::{decode, key_badge, key_status, update_body, PROVIDERS};
    use dioxus_shadcn::{
        badge::{Badge, BadgeVariant},
        button::Button,
        card::{Card, CardContent, CardDescription, CardHeader, CardTitle},
        input::Input,
        label::Label,
        native_select::NativeSelect,
    };
    let mut provider = use_signal(|| "anthropic".to_owned());
    let mut model = use_signal(String::new);
    let mut endpoint = use_signal(String::new);
    let mut api_key = use_signal(String::new);
    let mut key_set = use_signal(|| false);
    let mut thinking = use_signal(|| false);
    let mut loaded = use_signal(|| None::<Result<(), String>>);
    let mut notice = use_signal(String::new);

    use_future(move || async move {
        match crate::platform::web_chat::fetch_settings()
            .await
            .and_then(|body| decode(&body))
        {
            Ok(view) => {
                provider.set(view.provider);
                model.set(view.model);
                endpoint.set(view.endpoint);
                key_set.set(view.api_key_set);
                thinking.set(view.thinking);
                loaded.set(Some(Ok(())));
            }
            Err(reason) => loaded.set(Some(Err(reason))),
        }
    });

    let save = move |_| {
        spawn(async move {
            let body = update_body(&provider(), &model(), &endpoint(), &api_key(), thinking());
            match crate::platform::web_chat::save_settings(body)
                .await
                .and_then(|body| decode(&body))
            {
                Ok(view) => {
                    key_set.set(view.api_key_set);
                    api_key.set(String::new());
                    notice.set("Pengaturan tersimpan.".to_owned());
                }
                Err(reason) => notice.set(format!("Gagal menyimpan: {reason}")),
            }
        });
    };

    let body: Element = match &*loaded.read() {
        None => rsx! { p { class: "empty-inspector", "Memuat pengaturan…" } },
        Some(Err(reason)) => rsx! {
            p { class: "empty-inspector", role: "alert", "Pengaturan tidak tersedia: {reason}" }
        },
        Some(Ok(())) => rsx! {
            Card {
                class: "w-full max-w-xl",
                CardHeader {
                    CardTitle { "Chat" }
                    CardDescription { "Provider, model, dan API key yang dipakai chat. Kunci disimpan di .env dan tidak pernah ditampilkan lagi." }
                }
                CardContent {
                    form { class: "flex flex-col gap-5", onsubmit: move |event| { event.prevent_default(); },
                        div { class: "grid gap-2",
                            Label { r#for: "settings-provider", "Provider" }
                            NativeSelect {
                                value: "{provider}",
                                on_value_change: move |value: String| provider.set(value),
                                for name in PROVIDERS {
                                    option { value: "{name}", selected: provider() == name, "{name}" }
                                }
                            }
                        }
                        div { class: "grid gap-2",
                            Label { r#for: "settings-model", "Model" }
                            Input {
                                value: model(),
                                on_value_change: move |value: String| model.set(value),
                            }
                        }
                        div { class: "grid gap-2",
                            Label { r#for: "settings-endpoint", "Endpoint (kosongkan untuk default provider)" }
                            Input {
                                value: endpoint(),
                                on_value_change: move |value: String| endpoint.set(value),
                            }
                        }
                        div { class: "grid gap-2",
                            div { class: "flex items-center justify-between gap-2",
                                Label { r#for: "settings-key", "API key" }
                                Badge { variant: if key_set() { BadgeVariant::Secondary } else { BadgeVariant::Outline },
                                    "{key_badge(&provider(), key_set())}" }
                            }
                            Input {
                                r#type: "password",
                                autocomplete: "off",
                                value: api_key(),
                                on_value_change: move |value: String| api_key.set(value),
                            }
                            span { class: MUTED_XS, "{key_status(&provider(), key_set())}" }
                        }
                        ContextField {}
                        PersonalityField {}
                        RetentionField {}
                        div { class: "flex items-center gap-3",
                            label { class: "flex items-center gap-2 text-sm",
                            input { r#type: "checkbox", style: "width: 16px; height: 16px; accent-color: var(--accent);", checked: thinking(), onchange: move |event| thinking.set(event.checked()) }
                            "Penalaran model (extended thinking). Menambah biaya dan waktu jawaban."
                        }
                        Button { onclick: save, "Simpan" }
                            span { class: MUTED_SM, role: "status", "{notice}" }
                        }
                    }
                }
            }
        },
    };

    rsx! {
        main { class: "mx-auto flex w-full max-w-3xl flex-col gap-6 p-6",
            h1 { class: "text-2xl font-semibold tracking-tight", "Settings" }
            {body}
        }
    }
}

fn task_card(task: &TaskRow, notice: Signal<String>, refresh: Signal<u32>) -> Element {
    let title = task.title.clone();
    let meta = format!("{} · {}", task.spec, task.name);
    let phase = task.phase.clone();
    rsx! {
        li { class: "flex flex-col gap-1 {PANEL}",
            strong { class: "text-sm font-medium leading-snug", "{title}" }
            span { class: "text-xs break-all", style: "color: var(--text-soft);", "{meta}" }
            if !phase.is_empty() {
                div { class: "pt-1",
                    Badge { variant: BadgeVariant::Outline, "{phase}" }
                }
            }
            DecisionButtons { name: task.name.clone(), status: task.status.clone(), notice, refresh }
        }
    }
}

/// Tombol keputusan untuk satu task. Hanya tampil untuk status yang punya keputusan. "Minta
/// revisi" membuka kotak catatan dulu, karena catatan wajib dan dibaca agen saat mengerjakan ulang.
/// Setelah berhasil, pemberitahuan menyebut status baru dan papan dimuat ulang.
#[component]
fn DecisionButtons(
    name: String,
    status: String,
    notice: Signal<String>,
    refresh: Signal<u32>,
) -> Element {
    let options = decisions_for(&status);
    let mut writing = use_signal(|| None::<Decision>);
    let mut note = use_signal(String::new);
    if options.is_empty() {
        return rsx! {};
    }
    let send = {
        let name = name.clone();
        move |decision: Decision, note_text: Option<String>| {
            let name = name.clone();
            let mut notice = notice;
            let mut refresh = refresh;
            let mut writing = writing;
            spawn(async move {
                notice.set(format!("Mengirim: {}…", decision.label()));
                match post_decision(&name, decision, note_text.as_deref()).await {
                    Ok(now) => {
                        notice.set(format!("{name} sekarang di status {now}."));
                        writing.set(None);
                        refresh.set(refresh() + 1);
                    }
                    Err(error) => notice.set(format!("Gagal: {error}")),
                }
            });
        }
    };
    rsx! {
        div { class: "flex flex-col gap-2 pt-1",
            if let Some(decision) = writing() {
                div { class: "flex flex-col gap-2",
                    label { class: "text-xs font-medium", r#for: "review-note-{name}", "{decision.note_prompt().0}" }
                    textarea {
                        id: "review-note-{name}",
                        rows: "3",
                        class: "w-full rounded-md border border-input bg-background px-3 py-2 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring",
                        value: "{note}",
                        oninput: move |event| note.set(event.value()),
                    }
                    div { class: "flex gap-2",
                        button {
                            r#type: "button",
                            class: "h-8 rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground hover:bg-primary/90",
                            disabled: note().trim().is_empty(),
                            onclick: {
                                let send = send.clone();
                                move |_| send(decision, Some(note().trim().to_owned()))
                            },
                            "{decision.note_prompt().1}"
                        }
                        button {
                            r#type: "button",
                            class: "h-8 rounded-md border border-border px-3 text-xs hover:bg-accent",
                            onclick: move |_| writing.set(None),
                            "Batal"
                        }
                    }
                }
            } else {
                div { class: "flex flex-wrap gap-2",
                    for decision in options.iter().copied() {
                        button {
                            key: "{decision.wire()}",
                            r#type: "button",
                            class: if decision == Decision::Approve {
                                "h-8 rounded-md bg-primary px-3 text-xs font-medium text-primary-foreground hover:bg-primary/90"
                            } else {
                                "h-8 rounded-md border border-border px-3 text-xs hover:bg-accent"
                            },
                            onclick: {
                                let send = send.clone();
                                move |_| {
                                    if decision.needs_note() {
                                        note.set(String::new());
                                        writing.set(Some(decision));
                                    } else {
                                        send(decision, None);
                                    }
                                }
                            },
                            "{decision.label()}"
                        }
                    }
                }
            }
        }
    }
}

/// Mengirim keputusan ke server lokal, lalu mengembalikan status baru task. Rute ini hanya ada di
/// mode lokal; lewat sesi masuk server menjawab galat, dan galat itu yang ditampilkan.
async fn post_decision(
    name: &str,
    decision: Decision,
    note: Option<&str>,
) -> Result<String, String> {
    let response = gloo_net::http::Request::post(&format!("/v1/tasks/{name}/action"))
        .json(&decision_body(decision, note))
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body = crate::adapter::http::web::read_json_response(response).await?;
    Ok(body
        .get("status")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("")
        .to_owned())
}

#[component]
fn FlowList(
    store: Rc<MemoryStore>,
    on_open: EventHandler<String>,
    on_create: EventHandler<()>,
) -> Element {
    let prefix = document_path(FLOW_KIND, "");
    let ids: Vec<String> = store
        .paths_with_prefix(&prefix)
        .iter()
        .filter_map(|path| path.strip_prefix(prefix.as_str()).map(str::to_owned))
        .collect();
    let listing = list_flows(&*store, &ids);
    let count_line = msg::flow_count_line(listing.readable.len(), listing.unreadable.len());
    let flows = listing.readable;
    let unreadable = listing.unreadable;
    rsx! {
        main { class: "canvas-panel list-page",
            div { class: "canvas-header",
                div { h1 { "Flow" }, p { "{count_line}" } }
                button { class: "button button-save", onclick: move |_| on_create.call(()), "Flow baru" }
            }
            div { class: "list-body",
                if flows.is_empty() && unreadable.is_empty() {
                    p { class: "empty-inspector", "Belum ada flow." }
                } else {
                    ul { class: "flow-list", "aria-label": "Daftar flow",
                        for (id, name) in flows {
                            li {
                                button { class: "palette-item", onclick: move |_| on_open.call(id.clone()),
                                    span { "{name}" }
                                    small { class: "library-path", "{id}" }
                                }
                            }
                        }
                        for id in unreadable {
                            li { class: "flow-unreadable", style: "padding:12px 14px;border-radius:8px;background:#3A2A2E;color:#F6C9CE;font-size:12px",
                                strong { "{id}" }
                                small { " · {msg::UNREADABLE_FLOW_NOTE}" }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[component]
fn FlowEditor(store: Rc<MemoryStore>, flow_id: String, server_available: bool) -> Element {
    let loaded = use_hook(|| load_flow(&store, &flow_id));
    match loaded {
        Ok(flow) => rsx! {
            FlowWorkspace { store: store.clone(), flow_id: flow_id.clone(), flow, server_available }
        },
        Err(message) => rsx! {
            main { class: "error-page", h1 { "Gagal memuat flow" }, p { "{message}" } }
        },
    }
}

/// Dokumen flow yang sudah dibaca dari penyimpanan.
#[derive(Debug, Clone, PartialEq)]
struct LoadedFlow {
    name: String,
    original: Value,
    modules: Vec<ModuleView>,
}

fn load_flow(store: &MemoryStore, flow_id: &str) -> Result<LoadedFlow, String> {
    let text = store.send(load_request(flow_id))?;
    let original: Value = serde_json::from_str(&text).map_err(|error| error.to_string())?;
    let (name, modules) = modules_from_flow_json(&text)?;
    Ok(LoadedFlow {
        name,
        original,
        modules,
    })
}

/// Keadaan editor. Setiap field adalah signal sehingga struct ini bisa disalin ke handler.
#[derive(Clone, Copy)]
struct Editor {
    modules: Signal<Vec<ModuleView>>,
    original: Signal<Value>,
    selected: Signal<Option<String>>,
    viewport: Signal<Viewport>,
    history: Signal<Vec<Vec<ModuleView>>>,
    redo: Signal<Vec<Vec<ModuleView>>>,
    status: Signal<String>,
    connect_input: Signal<String>,
    connect_module: Signal<String>,
    connect_path: Signal<String>,
    /// Posisi modul yang digeser pengguna. Modul yang tidak ada di sini memakai auto-layout.
    manual: Signal<BTreeMap<String, Position>>,
    /// Geseran yang sedang berjalan, bila pengguna sedang menarik sebuah modul.
    drag: Signal<Option<Drag>>,
}

/// Keadaan satu geseran: modul, posisi penunjuk saat mulai, dan posisi modul saat itu.
#[derive(Debug, Clone, PartialEq)]
struct Drag {
    id: String,
    pointer_x: f64,
    pointer_y: f64,
    origin: Position,
}

impl Editor {
    /// Mulai menggeser `id` dari posisi penunjuk `(x, y)` dalam koordinat layar.
    fn begin_drag(mut self, id: String, x: f64, y: f64, origin: Position) {
        self.drag.set(Some(Drag {
            id,
            pointer_x: x,
            pointer_y: y,
            origin,
        }));
    }

    /// Menggeser modul yang sedang di-drag sesuai penunjuk. Hasil dibagi zoom agar sesuai kanvas.
    /// Posisi tidak boleh negatif.
    fn drag_to(mut self, x: f64, y: f64) {
        let Some(drag) = (self.drag)() else {
            return;
        };
        let zoom = (self.viewport)().zoom.max(0.1);
        let to = Position {
            x: (drag.origin.x as f64 + (x - drag.pointer_x) / zoom)
                .round()
                .max(0.0) as i64,
            y: (drag.origin.y as f64 + (y - drag.pointer_y) / zoom)
                .round()
                .max(0.0) as i64,
        };
        self.manual.write().insert(drag.id, to);
    }

    fn end_drag(mut self) {
        self.drag.set(None);
    }

    /// Menggeser modul sebesar `(dx, dy)` dari `from` lewat keyboard. Posisi tidak negatif.
    fn nudge(mut self, id: String, from: Position, dx: i64, dy: i64) {
        let to = Position {
            x: (from.x + dx).max(0),
            y: (from.y + dy).max(0),
        };
        self.manual.write().insert(id, to);
    }

    fn apply(mut self, action: Action) {
        let current = (self.modules)();
        match apply_action(&current, &action) {
            Ok(next) => {
                let selection = selection_after((self.selected)().as_deref(), &action);
                self.history.write().push(current);
                self.redo.write().clear();
                self.modules.set(next);
                self.selected.set(selection);
                self.status.set(action_message(&action));
            }
            Err(error) => self.status.set(error_message(&error)),
        }
    }

    fn add_module(self, kind: &str) {
        let id = next_module_id(&(self.modules)());
        self.apply(Action::AddModule(ModuleView {
            id,
            kind: kind.to_owned(),
            operation: String::new(),
            inputs: Vec::new(),
        }));
    }

    fn select(mut self, id: String) {
        // BUG-UI-002: the connect draft belongs to the module it was typed for. A source left
        // over from another module could equal the newly selected target.
        self.connect_input.set(String::new());
        self.connect_module.set(String::new());
        self.connect_path.set(String::new());
        self.status.set(format!("Dipilih {id}"));
        self.selected.set(Some(id));
    }

    fn set_connect_input(mut self, value: String) {
        self.connect_input.set(value);
    }

    fn set_connect_module(mut self, value: String) {
        self.connect_module.set(value);
    }

    fn set_connect_path(mut self, value: String) {
        self.connect_path.set(value);
    }

    /// Menyambung input `to` ke `mSUMBER.path`. Memakai isian dari inspector.
    fn connect(mut self, to: &str) {
        let input = (self.connect_input)().trim().to_owned();
        if input.is_empty() {
            self.status
                .set("Isi nama input yang akan disambung".to_owned());
            return;
        }
        let Some(source) = source_expression(&(self.connect_module)(), &(self.connect_path)())
        else {
            self.status
                .set("Pilih modul sumber dan isi path-nya".to_owned());
            return;
        };
        self.apply(Action::Connect {
            to: to.to_owned(),
            input,
            source,
        });
    }

    fn undo_step(mut self) {
        let snapshot = self.history.write().pop();
        match snapshot {
            Some(snap) => {
                let current = (self.modules)();
                self.redo.write().push(current);
                self.restore(snap, msg::UNDO_LABEL);
            }
            None => self.status.set("Tidak ada yang bisa di-undo".to_owned()),
        }
    }

    fn redo_step(mut self) {
        let snapshot = self.redo.write().pop();
        match snapshot {
            Some(snap) => {
                let current = (self.modules)();
                self.history.write().push(current);
                self.restore(snap, msg::REDO_LABEL);
            }
            None => self.status.set("Tidak ada yang bisa di-redo".to_owned()),
        }
    }

    fn restore(mut self, snapshot: Vec<ModuleView>, label: &str) {
        let selection = (self.selected)().filter(|id| snapshot.iter().any(|m| &m.id == id));
        self.modules.set(snapshot);
        self.selected.set(selection);
        self.status.set(format!("{label} berhasil"));
    }

    fn zoom_by(mut self, factor: f64) {
        self.viewport.write().zoom_at(0.0, 0.0, factor);
    }

    #[cfg(not(feature = "web"))]
    fn check(mut self) {
        let issues = validate(&(self.modules)());
        let message = if issues.is_empty() {
            "Validasi lolos: tidak ada masalah lokal"
        } else {
            "Validasi menemukan masalah, lihat panel Masalah"
        };
        self.status.set(message.to_owned());
    }

    /// Validasi lokal, lalu validasi server bila API dikonfigurasi (fitur dari
    /// checkpoint HEAD, dipertahankan saat menggabungkan UX-UI).
    #[cfg(feature = "web")]
    fn check_with_server(mut self) {
        let local_issues = validate(&(self.modules)());
        let local_message = if local_issues.is_empty() {
            "Validasi lolos: tidak ada masalah lokal"
        } else {
            "Validasi menemukan masalah, lihat panel Masalah"
        };
        self.status.set(local_message.to_owned());
        let Some(base_url) = configured_api_base_url(option_env!("PLAESY_WEB_API_BASE_URL")) else {
            return;
        };
        let document = patch_document(&(self.original)(), &(self.modules)());
        let mut status = self.status;
        spawn(async move {
            if let Ok(report) = validate_document(&base_url, &document).await {
                let message = if report.valid {
                    "Validasi server lolos"
                } else {
                    "Validasi server menemukan masalah"
                };
                status.set(message.to_owned());
            }
        });
    }

    fn save(mut self, store: &MemoryStore, flow_id: &str, server_available: bool) {
        let document = patch_document(&(self.original)(), &(self.modules)());
        let body = document.to_string();
        match services::save(store, flow_id, &body) {
            Ok(_) => {
                self.original.set(document.clone());
                if server_available {
                    self.save_to_server(flow_id, document);
                } else {
                    self.status.set(
                        "Tersimpan di penyimpanan sesi (hilang saat halaman dimuat ulang)"
                            .to_owned(),
                    );
                }
            }
            Err(error) => self.status.set(format!("Gagal menyimpan: {error}")),
        }
    }

    /// Mengirim draf ke server HTTP. Status diperbarui setelah jawaban server datang.
    fn save_to_server(mut self, flow_id: &str, document: Value) {
        let Some(base_url) = configured_api_base_url(option_env!("PLAESY_WEB_API_BASE_URL")) else {
            self.status.set(msg::SAVE_TO_SERVER_FAILED.to_owned());
            return;
        };
        let url = format!("{base_url}{}", services::flow_path(flow_id));
        self.status.set("Menyimpan ke server HTTP…".to_owned());
        let mut status = self.status;
        spawn(async move {
            let message = match put_json(&url, &document).await {
                Ok(code) if (200..300).contains(&code) => msg::SAVED_TO_SERVER,
                _ => msg::SAVE_TO_SERVER_FAILED,
            };
            status.set(message.to_owned());
        });
    }
}

#[component]
fn FlowWorkspace(
    store: Rc<MemoryStore>,
    flow_id: String,
    flow: LoadedFlow,
    server_available: bool,
) -> Element {
    let editor = Editor {
        modules: use_signal(|| flow.modules.clone()),
        original: use_signal(|| flow.original.clone()),
        selected: use_signal(|| flow.modules.first().map(|m| m.id.clone())),
        viewport: use_signal(Viewport::default),
        history: use_signal(Vec::new),
        redo: use_signal(Vec::new),
        status: use_signal(move || initial_status(server_available)),
        connect_input: use_signal(String::new),
        connect_module: use_signal(String::new),
        connect_path: use_signal(String::new),
        manual: use_signal(BTreeMap::new),
        drag: use_signal(|| None),
    };

    let modules = (editor.modules)();
    let selected = (editor.selected)();
    let viewport = (editor.viewport)();
    let status = (editor.status)();
    let edge_list = edges(&modules);
    let issues = validate(&modules);
    let flagged = flagged_modules(&issues);
    let ids: Vec<String> = modules.iter().map(|m| m.id.clone()).collect();
    let edge_pairs: Vec<(String, String)> = edge_list
        .iter()
        .map(|e| (e.from.clone(), e.to.clone()))
        .collect();
    let layout_result = layout(&ids, &edge_pairs);
    let layout_notice = layout_result
        .as_ref()
        .err()
        .map(msg::layout_fallback_notice);
    // Auto-layout sebagai dasar, lalu posisi hasil geseran pengguna menimpanya.
    let mut positions = layout_result.unwrap_or_else(|_| grid_positions(&ids));
    for (id, at) in (editor.manual)().iter() {
        if positions.contains_key(id) {
            positions.insert(id.clone(), *at);
        }
    }
    // Kode Rust dihitung dari dokumen yang sudah diedit, sehingga selalu sesuai kanvas.
    let codegen = generate_rust(&patch_document(&(editor.original)(), &modules));
    let selected_module = selected
        .as_deref()
        .and_then(|id| modules.iter().find(|m| m.id == id));
    let candidates = selected
        .as_deref()
        .map(|id| connect_candidates(&modules, id))
        .unwrap_or_default();
    let zoom_percent = (viewport.zoom * 100.0).round() as i64;
    let (stage_width, stage_height) = canvas_size(&positions);
    let stage_style = format!(
        "transform:translate({}px,{}px) scale({});transform-origin:top left;width:{stage_width}px;height:{stage_height}px;",
        viewport.pan_x, viewport.pan_y, viewport.zoom
    );
    // Garis edge dihitung dari posisi layar kartu, sama dengan posisi kartu di `module_card`.
    let edge_lines: Vec<(i64, i64, i64, i64)> = edge_list
        .iter()
        .filter_map(|edge| {
            let from = screen_origin(positions.get(&edge.from)?);
            let to = screen_origin(positions.get(&edge.to)?);
            Some((
                from.0 + CARD_WIDTH,
                from.1 + CARD_HEIGHT / 2,
                to.0,
                to.1 + CARD_HEIGHT / 2,
            ))
        })
        .collect();
    let module_count = modules.len();
    let edge_count = edge_list.len();
    let title = flow.name.clone();
    let save_store = store.clone();
    let save_id = flow_id.clone();

    rsx! { div { class: "workspace",
        aside { class: "palette",
            div { class: "eyebrow", "{msg::PALETTE_HEADING}" }
            for (kind, color) in [
                ("action", "#7BA7FF"),
                ("branch_one", "#C6A9FF"),
                ("approval", "#F7C879"),
                ("for_each", "#71E6C1"),
                ("subflow", "#F29D9D"),
            ] {
                button { class: "palette-item", onclick: move |_| editor.add_module(kind),
                    span { class: "palette-dot", style: "background:{color}" }
                    span { "{palette_label(kind)}" }
                }
            }
            div { class: "palette-separator" }
            div { class: "eyebrow", "FLOW" }
            div { class: "library-name", "{title}" }
            div { class: "library-path", "{flow_id}" }
        }
        main { class: "canvas-panel",
            div { class: "canvas-header",
                div { h1 { "{title}" }, p { "{module_count} modul · {edge_count} alur" } }
                div { class: "top-actions",
                    div { class: "zoom-controls",
                        button { "aria-label": msg::ZOOM_OUT_LABEL, onclick: move |_| editor.zoom_by(1.0 / 1.1), "−" }
                        span { "{zoom_percent}%" }
                        button { "aria-label": msg::ZOOM_IN_LABEL, onclick: move |_| editor.zoom_by(1.1), "+" }
                    }
                    button { class: "button button-save", onclick: move |_| editor.undo_step(), "{msg::UNDO_LABEL}" }
                    button { class: "button button-save", onclick: move |_| editor.redo_step(), "{msg::REDO_LABEL}" }
                    button { class: "button button-validate", onclick: move |_| {
                        #[cfg(feature = "web")]
                        editor.check_with_server();
                        #[cfg(not(feature = "web"))]
                        editor.check();
                    }, "{msg::VALIDATE_LABEL}" }
                    button { class: "button button-save", onclick: move |_| editor.save(&save_store, &save_id, server_available), "{msg::SAVE_DRAFT_LABEL}" }
                }
            }
            section { class: "canvas-section", "aria-label": "Modul",
                h2 { "Modul" }
                if let Some(notice) = &layout_notice {
                    p { class: "layout-notice", role: "status", style: "margin:8px 26px 0;color:#F7C879;font-size:12px", "{notice}" }
                }
                div { class: "canvas-viewport",
                    onmousemove: move |evt| {
                        let at = evt.client_coordinates();
                        editor.drag_to(at.x, at.y);
                    },
                    onmouseup: move |_| editor.end_drag(),
                    onmouseleave: move |_| editor.end_drag(),
                    div { class: "canvas-stage", style: "{stage_style}",
                        svg { class: "edge-layer", width: "{stage_width}", height: "{stage_height}", view_box: "0 0 {stage_width} {stage_height}", "aria-hidden": "true",
                            defs { marker { id: "arrow", marker_width: "8", marker_height: "8", ref_x: "6", ref_y: "3", orient: "auto", marker_units: "strokeWidth", path { d: "M0,0 L0,6 L6,3 z", fill: "#718CA0" } } }
                            for (x1, y1, x2, y2) in edge_lines {
                                line { x1: "{x1}", y1: "{y1}", x2: "{x2}", y2: "{y2}", stroke: "#718CA0", stroke_width: "2", marker_end: "url(#arrow)" }
                            }
                        }
                        for module in modules.iter() { {module_card(module, positions.get(&module.id), editor, selected.as_deref(), flagged.contains(&module.id))} }
                    }
                }
            }
            section { class: "flow-edges", "aria-label": "Alur",
                h2 { "Alur" }
                if edge_list.is_empty() {
                    p { class: "empty-inspector", "Belum ada alur antar modul." }
                } else {
                    ul { class: "edge-list",
                        for edge in edge_list.iter() {
                            li { "{edge.from} → {edge.to}" }
                        }
                    }
                }
            }
            section { class: "codegen-panel", "aria-label": "Kode Rust",
                h2 { "Kode Rust" }
                {codegen_view(&codegen)}
            }
            div { class: "status-line", role: msg::STATUS_LINE_ROLE, "aria-live": msg::STATUS_LINE_LIVE, "{status}" }
        }
        aside { class: "inspector",
            h2 { "{msg::INSPECTOR_HEADING}" }
            div { class: "inspector-divider" }
            div { class: "eyebrow", "{msg::SELECTED_HEADING}" }
            if let Some(module) = selected_module {
                {inspector(module, editor, &candidates)}
            } else {
                p { class: "empty-inspector", "Pilih modul untuk melihat operasi dan input." }
            }
            section { class: "validation-card", "aria-label": "Masalah",
                h2 { "Masalah" }
                if issues.is_empty() {
                    p { "✓ Tidak ada masalah lokal" }
                } else {
                    for issue in issues.iter() { p { "• {describe(issue)}" } }
                }
            }
        }
    } }
}

/// Tampilan hasil codegen: kode Rust, jumlah modul, dan daftar kehilangan. Galat codegen tampil
/// sebagai pesan, bukan kode kosong.
fn codegen_view(codegen: &Result<Generated, String>) -> Element {
    match codegen {
        Ok(generated) => {
            let mapped = generated.report.mapped.len();
            let lost = generated.report.lost.clone();
            let summary = format!("{mapped} modul diterjemahkan · {} hilang", lost.len());
            rsx! {
                p { class: "codegen-summary", "{summary}" }
                if !lost.is_empty() {
                    ul { class: "codegen-losses", "aria-label": "Modul yang hilang",
                        for loss in lost {
                            li { "{loss.module} ({loss.kind}): {loss.reason}" }
                        }
                    }
                }
                pre { class: "codegen-source", "{generated.source}" }
            }
        }
        Err(message) => rsx! {
            p { class: "layout-notice", role: "status", "Kode belum bisa dibuat: {message}" }
        },
    }
}

fn module_card(
    module: &ModuleView,
    position: Option<&Position>,
    editor: Editor,
    selected: Option<&str>,
    flagged: bool,
) -> Element {
    let position = position.copied().unwrap_or(Position { x: 0, y: 0 });
    let (left, top) = screen_origin(&position);
    let module_id = module.id.clone();
    let is_selected = selected == Some(module.id.as_str());
    let class = match (is_selected, flagged) {
        (true, true) => "module-card selected flagged",
        (true, false) => "module-card selected",
        (false, true) => "module-card flagged",
        (false, false) => "module-card",
    };
    let style = format!(
        "left:{}px;top:{}px;border-top-color:{}",
        left,
        top,
        kind_color(&module.kind)
    );
    let title = operation_label(module);
    let detail = input_summary(module);
    let drag_id = module_id.clone();
    let nudge_id = module_id.clone();
    rsx! { button { class: class, style: "{style}", onclick: move |_| editor.select(module_id.clone()),
        onmousedown: move |evt| {
            let at = evt.client_coordinates();
            editor.begin_drag(drag_id.clone(), at.x, at.y, position);
        },
        // Alternatif keyboard untuk menggeser modul: panah menggeser 8 px.
        onkeydown: move |evt| {
            let step = match evt.key().to_string().as_str() {
                "ArrowLeft" => (-8, 0),
                "ArrowRight" => (8, 0),
                "ArrowUp" => (0, -8),
                "ArrowDown" => (0, 8),
                _ => return,
            };
            evt.prevent_default();
            editor.nudge(nudge_id.clone(), position, step.0, step.1);
        },
        span { class: "module-kind", style: "color:{kind_color(&module.kind)}", "{module.id} · {module.kind}" }
        strong { "{title}" }
        small { "{detail}" }
    } }
}

fn inspector(module: &ModuleView, editor: Editor, candidates: &[String]) -> Element {
    let module_id = module.id.clone();
    let rename_from = module_id.clone();
    let remove_id = module_id.clone();
    let connect_to = module_id.clone();
    let operation = operation_label(module);
    let inputs = input_summary(module);
    let connect_input = (editor.connect_input)();
    let connect_module = (editor.connect_module)();
    let connect_path = (editor.connect_path)();
    rsx! {
        div { class: "selected-module",
            span { class: "selected-dot", style: "background:{kind_color(&module.kind)}" }
            strong { "{module.id} · {module.kind}" }
        }
        div { class: "field",
            label { class: "field-label", "for": "module-id", "Id modul" }
            input { id: "module-id", class: "field-input", value: "{module_id}",
                onchange: move |event| editor.apply(Action::RenameModule { from: rename_from.clone(), to: event.value() }),
            }
        }
        Field { label: "Operasi", value: operation }
        Field { label: "Input", value: inputs }
        div { class: "connect-form",
            span { class: "field-label", "Hubungkan input" }
            input { id: "connect-input", class: "field-input", placeholder: "nama input", "aria-label": "Nama input", value: "{connect_input}",
                oninput: move |event| editor.set_connect_input(event.value()),
            }
            select { id: "connect-module", class: "field-input", "aria-label": "Modul sumber", value: "{connect_module}",
                onchange: move |event| editor.set_connect_module(event.value()),
                option { value: "", "Pilih modul sumber" }
                for candidate in candidates.iter() {
                    option { value: "{candidate}", "{candidate}" }
                }
            }
            input { id: "connect-path", class: "field-input", placeholder: "path, mis. invoice.id", "aria-label": "Path sumber", value: "{connect_path}",
                oninput: move |event| editor.set_connect_path(event.value()),
            }
            button { class: "button button-save", onclick: move |_| editor.connect(&connect_to), "Sambungkan" }
        }
        button { class: "button button-danger", onclick: move |_| editor.apply(Action::RemoveModule(remove_id.clone())), "Hapus modul" }
    }
}

#[component]
fn Field(label: &'static str, value: String) -> Element {
    rsx! { div { class: "field", span { class: "field-label", "{label}" }, div { class: "field-value", "{value}" } } }
}

/// Label operasi dari dokumen. Bila dokumen tidak punya `operation`, pakai `kind`.
fn operation_label(m: &ModuleView) -> String {
    if m.operation.is_empty() {
        m.kind.clone()
    } else {
        m.operation.clone()
    }
}
fn input_summary(m: &ModuleView) -> String {
    if m.inputs.is_empty() {
        "Tanpa input".to_owned()
    } else {
        m.inputs
            .iter()
            .map(|(name, source)| format!("{name} ← {source}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}
fn kind_color(kind: &str) -> &'static str {
    match kind {
        "action" => "#7BA7FF",
        "branch_one" => "#C6A9FF",
        "approval" => "#F7C879",
        "for_each" => "#71E6C1",
        "subflow" => "#F29D9D",
        _ => "#9EB0C1",
    }
}
#[cfg(test)]
#[allow(clippy::items_after_test_module)]
mod tests {
    use super::*;

    #[test]
    fn seed_flow_id_mengambil_id_dari_fixture() {
        assert_eq!(seed_flow_id(), "flw_01J9Z3K8");
    }

    #[test]
    fn operation_label_gunakan_operasi_atau_kind() {
        let tanpa_operasi = ModuleView {
            id: "m1".into(),
            kind: "approval".into(),
            operation: String::new(),
            inputs: vec![],
        };
        assert_eq!(operation_label(&tanpa_operasi), "approval");

        let dengan_operasi = ModuleView {
            id: "m1".into(),
            kind: "action".into(),
            operation: "billing.get_invoice".into(),
            inputs: vec![],
        };
        assert_eq!(operation_label(&dengan_operasi), "billing.get_invoice");
    }

    #[test]
    fn input_summary_tampilkan_input_atau_kosong() {
        let kosong = ModuleView {
            id: "m1".into(),
            kind: "action".into(),
            operation: String::new(),
            inputs: vec![],
        };
        assert_eq!(input_summary(&kosong), "Tanpa input");

        let dengan_input = ModuleView {
            id: "m1".into(),
            kind: "action".into(),
            operation: String::new(),
            inputs: vec![("id".into(), "m0.invoice".into())],
        };
        assert_eq!(input_summary(&dengan_input), "id ← m0.invoice");
    }

    #[test]
    fn kind_color_kembalikan_warna_dan_fallback() {
        assert_eq!(kind_color("action"), "#7BA7FF");
        assert_eq!(kind_color("approval"), "#F7C879");
        assert_eq!(kind_color("tidak_dikenal"), "#9EB0C1");
    }

    #[test]
    fn load_flow_membaca_dokumen_yang_disimpan() {
        let store = MemoryStore::default();
        let id = seed_flow_id();
        services::save(&store, &id, FIXTURE).expect("simpan dokumen contoh");
        let loaded = load_flow(&store, &id).expect("muat dokumen contoh");
        assert_eq!(loaded.name, "kirim-faktur");
        assert!(!loaded.modules.is_empty());
    }

    #[test]
    fn load_flow_laporkan_dokumen_hilang() {
        let store = MemoryStore::default();
        let err = load_flow(&store, "tidak_ada").expect_err("dokumen hilang harus galat");
        assert!(!err.is_empty());
    }
}
