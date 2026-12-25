//! Halaman Proyek: ADR, spec, plan, dan registry fitur dari `GET /v1/projects/current/artifacts`.
//! Hanya baca. Tab Task tetap di halaman Task.

use dioxus::prelude::*;
use serde_json::Value;

use crate::adapter::http::web::read_json_response;

async fn fetch_artifacts() -> Result<Value, String> {
    let response = gloo_net::http::Request::get("/v1/projects/current/artifacts")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    read_json_response(response).await
}

/// Ambil array dari kunci JSON; kosong bila kunci tidak ada.
fn rows<'a>(body: &'a Value, key: &str) -> &'a [Value] {
    body.get(key)
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn text(item: &Value, key: &str) -> String {
    item.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Decisions,
    Specs,
    Plans,
    Features,
}

#[component]
fn Tabs(current: Signal<Tab>) -> Element {
    let items = [
        (Tab::Decisions, "ADR"),
        (Tab::Specs, "Spec"),
        (Tab::Plans, "Plan"),
        (Tab::Features, "Registry fitur"),
    ];
    rsx! {
        div { class: "flex flex-wrap gap-2",
            for (tab, label) in items {
                button {
                    key: "{label}",
                    class: if *current.read() == tab {
                        "rounded-md bg-neutral-900 px-3 py-1.5 text-sm font-medium text-white"
                    } else {
                        "rounded-md border border-neutral-300 px-3 py-1.5 text-sm"
                    },
                    onclick: move |_| current.set(tab),
                    "{label}"
                }
            }
        }
    }
}

#[component]
fn DecisionList(body: Value) -> Element {
    let items = rows(&body, "decisions");
    rsx! {
        p { class: "text-sm text-neutral-500", "{items.len()} ADR" }
        ul { class: "divide-y divide-neutral-200",
            for item in items.iter() {
                li { key: "{text(item, \"file\")}", class: "py-2",
                    div { class: "font-medium", "ADR {text(item, \"number\")}: {text(item, \"title\")}" }
                    div { class: "text-xs text-neutral-500",
                        "{text(item, \"status\")} · {text(item, \"file\")}"
                    }
                }
            }
        }
    }
}

#[component]
fn FolderList(body: Value, source: &'static str, label: &'static str) -> Element {
    let items = rows(&body, source);
    rsx! {
        p { class: "text-sm text-neutral-500", "{items.len()} {label}" }
        ul { class: "divide-y divide-neutral-200",
            for item in items.iter() {
                li { key: "{text(item, \"name\")}", class: "py-2",
                    div { class: "font-medium", "{text(item, \"title\")}" }
                    div { class: "text-xs text-neutral-500", "{text(item, \"name\")}" }
                }
            }
        }
    }
}

#[component]
fn FeatureList(body: Value) -> Element {
    let items = rows(&body, "features");
    let count = |status: &str| items.iter().filter(|f| text(f, "status") == status).count();
    rsx! {
        p { class: "text-sm text-neutral-500",
            "{items.len()} baris · selesai {count(\"done\")} · sebagian {count(\"partial\")} · belum {count(\"missing\")} · ditunda {count(\"deferred\")}"
        }
        ul { class: "divide-y divide-neutral-200",
            for item in items.iter() {
                li { key: "{text(item, \"id\")}", class: "py-2",
                    div { class: "font-medium", "{text(item, \"id\")} {text(item, \"capability\")}" }
                    div { class: "text-xs text-neutral-500",
                        "{text(item, \"track\")} · {text(item, \"status\")}"
                    }
                    if !text(item, "notes").is_empty() {
                        div { class: "text-xs text-neutral-600", "{text(item, \"notes\")}" }
                    }
                }
            }
        }
    }
}

#[must_use]
pub fn project_status_summary(body: &Value) -> String {
    format!(
        "ADR {} · spec {} · plan {} · fitur {}",
        rows(body, "decisions").len(),
        rows(body, "specs").len(),
        rows(body, "plans").len(),
        rows(body, "features").len()
    )
}

pub fn ProjectPage() -> Element {
    let artifacts = use_resource(move || async move { fetch_artifacts().await });
    let mut tab = use_signal(|| Tab::Decisions);

    rsx! {
        div { class: "flex flex-col gap-4 p-4",
            h1 { class: "text-2xl font-semibold tracking-tight", "Proyek" }
            match &*artifacts.read_unchecked() {
                None => rsx! { p { class: "text-sm text-neutral-500", "Memuat…" } },
                Some(Err(error)) => rsx! {
                    p { class: "text-sm text-red-700", "Gagal memuat: {error}" }
                },
                Some(Ok(body)) => rsx! {
                    p { class: "text-sm text-neutral-500", "{project_status_summary(body)}" }
                    Tabs { current: tab }
                    match *tab.read() {
                        Tab::Decisions => rsx! { DecisionList { body: body.clone() } },
                        Tab::Specs => rsx! {
                            FolderList { body: body.clone(), source: "specs", label: "spec" }
                        },
                        Tab::Plans => rsx! {
                            FolderList { body: body.clone(), source: "plans", label: "plan" }
                        },
                        Tab::Features => rsx! { FeatureList { body: body.clone() } },
                    }
                },
            }
        }
    }
}
