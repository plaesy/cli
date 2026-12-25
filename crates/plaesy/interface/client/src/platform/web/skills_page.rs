//! Halaman Skills: daftar `SKILL.md` di folder skill Plaesy, dengan editor isi dan hapus.
//! Penghapusan butuh dua klik, karena tidak bisa dibatalkan.

use dioxus::prelude::*;

use crate::adapter::http::web::read_json_response;
use crate::features::skills::{
    parse_content, parse_list, save_body, valid_name, SkillRow, MAX_BYTES,
};
use crate::ui::components::{MUTED_SM, MUTED_XS};
use dioxus_shadcn::button::{Button, ButtonVariant};

async fn fetch_list() -> Result<Vec<SkillRow>, String> {
    let response = gloo_net::http::Request::get("/v1/skills")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body = read_json_response(response).await?;
    Ok(parse_list(&body))
}

async fn fetch_skill(name: &str) -> Result<String, String> {
    let response = gloo_net::http::Request::get(&format!("/v1/skills/{name}"))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body = read_json_response(response).await?;
    parse_content(&body).ok_or_else(|| "respons tidak valid".to_owned())
}

async fn put_skill(name: &str, content: &str) -> Result<(), String> {
    let response = gloo_net::http::Request::put(&format!("/v1/skills/{name}"))
        .json(&save_body(content))
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    read_json_response(response).await.map(|_| ())
}

async fn delete_skill(name: &str) -> Result<(), String> {
    let response = gloo_net::http::Request::delete(&format!("/v1/skills/{name}"))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    read_json_response(response).await.map(|_| ())
}

#[component]
pub fn SkillsPage() -> Element {
    let mut version = use_signal(|| 0u32);
    let mut selected = use_signal(|| None::<String>);
    let mut draft = use_signal(String::new);
    let mut new_name = use_signal(String::new);
    let mut status = use_signal(String::new);
    let mut armed = use_signal(|| false);
    let skills = use_resource(move || async move {
        let _ = version();
        fetch_list().await
    });

    let list_view: Element = match &*skills.read() {
        None => rsx! { p { class: MUTED_SM, "Memuat skill..." } },
        Some(Err(error)) => {
            rsx! { p { class: MUTED_SM, role: "alert", "Gagal memuat skill: {error}" } }
        }
        Some(Ok(items)) if items.is_empty() => rsx! {
            p { class: "py-6 text-center text-sm text-muted-foreground", "Belum ada skill. Buat yang baru di atas." }
        },
        Some(Ok(items)) => {
            let rows = items.clone();
            rsx! {
                ul { class: "grid gap-1",
                    for item in rows {
                        li { key: "{item.name}",
                            button {
                                r#type: "button",
                                class: "grid w-full gap-0.5 rounded-md px-3 py-2 text-left hover:bg-accent",
                                onclick: {
                                    let name = item.name.clone();
                                    move |_| {
                                        selected.set(Some(name.clone()));
                                        armed.set(false);
                                        status.set(String::new());
                                        draft.set(String::new());
                                        let name = name.clone();
                                        spawn(async move {
                                            match fetch_skill(&name).await {
                                                Ok(text) => draft.set(text),
                                                Err(error) => status.set(format!("Gagal membuka: {error}")),
                                            }
                                        });
                                    }
                                },
                                span { class: "truncate text-sm font-medium", "{item.name}" }
                                if !item.description.is_empty() {
                                    span { class: "truncate {MUTED_XS}", "{item.description}" }
                                }
                            }
                        }
                    }
                }
            }
        }
    };

    let editor: Element = match selected() {
        None => rsx! {
            div { class: "grid place-items-center gap-1 py-16 text-center",
                p { class: "text-sm font-medium", "Belum ada skill dipilih" }
                p { class: MUTED_SM, "Pilih skill di daftar, atau buat yang baru." }
            }
        },
        Some(name) => {
            let save_name = name.clone();
            let delete_name = name.clone();
            rsx! {
                h2 { class: "text-lg font-medium", "{name}" }
                textarea {
                    id: "skill-content",
                    rows: "18",
                    class: "w-full rounded-md border border-input bg-background px-3 py-2 font-mono text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring",
                    value: "{draft}",
                    oninput: move |event| draft.set(event.value()),
                }
                div { class: "flex flex-wrap items-center gap-2",
                    button {
                        r#type: "button",
                        id: "skill-save",
                        class: "h-9 rounded-md border border-border px-3 text-sm hover:bg-accent",
                        onclick: move |_| {
                            let content = draft();
                            let name = save_name.clone();
                            spawn(async move {
                                match put_skill(&name, &content).await {
                                    Ok(()) => {
                                        status.set(format!("Tersimpan: {name}"));
                                        version.set(version() + 1);
                                    }
                                    Err(error) => status.set(format!("Gagal menyimpan: {error}")),
                                }
                            });
                        },
                        "Simpan"
                    }
                    button {
                        r#type: "button",
                        id: "skill-delete",
                        class: "h-9 rounded-md border border-border px-3 text-sm text-destructive hover:bg-accent",
                        onclick: move |_| {
                            if !armed() {
                                armed.set(true);
                                status.set("Klik Hapus sekali lagi untuk menghapus skill ini.".to_owned());
                                return;
                            }
                            let name = delete_name.clone();
                            spawn(async move {
                                match delete_skill(&name).await {
                                    Ok(()) => {
                                        selected.set(None);
                                        draft.set(String::new());
                                        armed.set(false);
                                        status.set(format!("Dihapus: {name}"));
                                        version.set(version() + 1);
                                    }
                                    Err(error) => status.set(format!("Gagal menghapus: {error}")),
                                }
                            });
                        },
                        if armed() { "Konfirmasi hapus" } else { "Hapus" }
                    }
                    span { role: "status", class: MUTED_SM, "{status}" }
                }
                p { class: MUTED_XS, "Maks {MAX_BYTES} byte. Nama dan deskripsi skill ikut dalam instruksi chat; isinya tidak dikirim otomatis." }
            }
        }
    };

    rsx! {
            main { class: "mx-auto flex w-full max-w-5xl flex-col gap-6 p-6",
                header { class: "grid gap-1",
                    h1 { class: "text-2xl font-semibold tracking-tight", "Skills" }
                    p { class: MUTED_SM, "Instruksi tetap yang disimpan sebagai SKILL.md. Nama dan deskripsinya ikut dalam setiap balasan chat." }
                }
                div { class: "grid gap-6 md:grid-cols-[16rem_1fr]",
                    section { class: "grid content-start gap-3 rounded-xl border border-border bg-card p-4 shadow-sm",
                        div { class: "flex gap-2",
                            input {
                                id: "skill-new-name",
                                r#type: "text",
                                placeholder: "nama-skill",
                                "aria-label": "Nama skill baru",
                                class: "h-9 w-full min-w-0 rounded-md border border-input bg-background px-3 text-sm outline-none focus-visible:ring-2 focus-visible:ring-ring",
                                value: "{new_name}",
                                oninput: move |event| new_name.set(event.value()),
                            }
                            Button {
        variant: ButtonVariant::Primary,
        class: "h-9 shrink-0 rounded-lg px-4 font-medium",
        onclick: move |_| {
                                    let name = new_name().trim().to_owned();
                                    if !valid_name(&name) {
                                        status.set("Nama hanya huruf kecil, angka, - dan _ (maks 64 karakter).".to_owned());
                                        return;
                                    }
                                    selected.set(Some(name.clone()));
                                    draft.set(String::new());
                                    armed.set(false);
                                    new_name.set(String::new());
                                    status.set(format!("Skill baru {name}: isi lalu simpan."));
                                },
        "Buat"
    }
                        }
                        {list_view}
                    }
                    section { class: "grid content-start gap-3 rounded-xl border border-border bg-card p-5 shadow-sm", {editor} }
                }
            }
        }
}
