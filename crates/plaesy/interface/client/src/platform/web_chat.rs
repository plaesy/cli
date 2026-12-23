//! Layar chat web di atas JSON-RPC 2.0 WebSocket (`GET /v1/ws`, lihat
//! `docs/platform/realtime-ws-rpc.md`).
//!
//! Aturan protokol ada di `features::chat::state` dan `adapter::ws::rpc`. File ini hanya menjalankan
//! sambungan dan menampilkan state.
//!
//! Jalur dipilih dari `GET /auth/session` (lihat [`Route`]). Dengan sesi, sambungan memakai `/bff/ws`
//! dan tab Task memakai `/bff/api/v1/tasks`. Browser hanya membawa cookie sesi; server menambahkan
//! bearer sendiri, jadi tidak ada token di browser. Tanpa sign-in di server, sambungan memakai
//! `/v1/ws` dan tab Task memakai `/v1/tasks` di host yang sama. Bila belum ada sesi, layar
//! menampilkan tombol Masuk.

use crate::adapter::http::web::{bff_get, bff_session, read_json_response, FetchError};
use crate::adapter::ws::rpc::{self, reconnect_delay};
use crate::features::chat::model_prefs::{self, ModelPrefs};
use crate::features::chat::state::{
    title as thread_title, ChatState, Outbound, Reload, ReplyChoice,
};
use crate::ui::ai_elements::{MessageTurn, PromptInput, Suggestions, SUGGESTIONS};
use crate::ui::components::{MUTED_SM, MUTED_XS};
use crate::ui::model_picker::ModelPicker;
use dioxus::hooks::UnboundedReceiver;
use dioxus::prelude::*;
use dioxus_shadcn::{
    badge::{Badge, BadgeVariant},
    button::{Button, ButtonSize, ButtonVariant},
};
use futures_util::future::{select, Either};
use futures_util::{SinkExt, StreamExt};
use gloo_net::websocket::{futures::WebSocket, Message};
use gloo_timers::future::TimeoutFuture;
use std::time::Duration;

/// Alamat `ws://` atau `wss://` override dari build (`PLAESY_CHAT_WS_URL`). Tanpa nilai ini alamat
/// diambil dari halaman: `/v1/ws` di host tempat halaman dibuka.
const WS_URL_OVERRIDE: Option<&str> = option_env!("PLAESY_CHAT_WS_URL");

/// Origin halaman (`http://host:port`) dari `window.location`.
fn page_origin() -> Option<String> {
    let location = js_sys::Reflect::get(&js_sys::global(), &"location".into()).ok()?;
    js_sys::Reflect::get(&location, &"origin".into())
        .ok()?
        .as_string()
}

/// Awalan `ws://` atau `wss://` untuk host tempat halaman dibuka.
fn socket_base() -> Option<String> {
    let origin = page_origin()?;
    Some(match origin.strip_prefix("https://") {
        Some(host) => format!("wss://{host}"),
        None => format!("ws://{}", origin.strip_prefix("http://")?),
    })
}

/// Alamat WebSocket langsung ke `/v1/ws`, dipakai bila server tanpa sign-in.
fn ws_url() -> Option<String> {
    if let Some(url) = WS_URL_OVERRIDE {
        return Some(url.to_owned());
    }
    Some(format!("{}/v1/ws", socket_base()?))
}

/// Alamat WebSocket lewat BFF, dipakai bila ada sesi. Cookie sesi ikut terkirim oleh browser.
fn bff_ws_url() -> Option<String> {
    Some(format!("{}/bff/ws", socket_base()?))
}

/// Jalur yang dipakai halaman ini, dari probe `GET /auth/session`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    /// Ada sesi: sambungan dan Task lewat BFF.
    Bff,
    /// Server punya sign-in, tetapi belum ada sesi (`401`).
    SignedOut,
    /// Server tanpa sign-in (atau build memakai `PLAESY_CHAT_WS_URL`): langsung ke `/v1/*`.
    Direct,
}

async fn resolve_route() -> Route {
    if WS_URL_OVERRIDE.is_some() {
        return Route::Direct;
    }
    match bff_session().await {
        Ok(_) => Route::Bff,
        Err(FetchError::HttpStatus { status: 401, .. }) => Route::SignedOut,
        Err(_) => Route::Direct,
    }
}

/// Pesan untuk tab Task bila belum ada sesi.
const SIGNED_OUT_TASKS: &str =
    "Belum masuk. Masuk lewat tombol Masuk, lalu muat ulang halaman ini.";

/// Body `GET /v1/tasks` lewat jalur yang dipilih sesi: BFF bila ada sesi, langsung bila server
/// tanpa sign-in. Dipakai juga oleh halaman Task di klien flow.
///
/// # Errors
///
/// Belum masuk, server tidak menjawab, atau body bukan JSON.
pub async fn fetch_tasks_body() -> Result<serde_json::Value, String> {
    match resolve_route().await {
        Route::Bff => bff_get("/v1/tasks")
            .await
            .map_err(|error| error.to_string()),
        Route::SignedOut => Err(SIGNED_OUT_TASKS.to_owned()),
        Route::Direct => {
            let response = gloo_net::http::Request::get("/v1/tasks")
                .send()
                .await
                .map_err(|error| error.to_string())?;
            read_json_response(response).await
        }
    }
}

async fn fetch_thread_history(thread_id: &str) -> Result<serde_json::Value, String> {
    let path = format!("/v1/chat/history/{thread_id}");
    match resolve_route().await {
        Route::Direct => {
            let response = gloo_net::http::Request::get(&path)
                .send()
                .await
                .map_err(|error| error.to_string())?;
            read_json_response(response).await
        }
        Route::Bff => bff_get(&format!("/v1/chat/history/{thread_id}"))
            .await
            .map_err(|error| error.to_string()),
        Route::SignedOut => Err("Belum masuk. Muat ulang setelah sign-in.".to_owned()),
    }
}

/// Menyimpan favorit dan model terakhir ke server, dan memperbarui tampilan segera.
fn persist_prefs(mut prefs: Signal<ModelPrefs>, next: ModelPrefs) {
    prefs.set(next.clone());
    spawn(async move {
        let _ = save_model_prefs(&next).await;
    });
}

/// Memuat `GET /v1/settings` (server lokal). Respons tidak memuat kunci.
///
/// # Errors
///
/// Server tidak menjawab atau body bukan JSON.
pub async fn fetch_settings() -> Result<serde_json::Value, String> {
    let response = gloo_net::http::Request::get("/v1/settings")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    read_json_response(response).await
}

/// Mengirim `PUT /v1/settings`. Galat dari server berupa pesan aman (`error`).
///
/// # Errors
///
/// Server menolak nilai atau tidak bisa dihubungi.
/// Mengembalikan file yang diubah sebuah balasan ke isi sebelumnya lewat server lokal.
pub async fn restore_checkpoint(id: &str) -> Result<serde_json::Value, String> {
    let response = gloo_net::http::Request::post(&format!("/v1/checkpoints/{id}/restore"))
        .send()
        .await
        .map_err(|error| error.to_string())?;
    read_json_response(response).await
}

pub async fn save_settings(body: serde_json::Value) -> Result<serde_json::Value, String> {
    let response = gloo_net::http::Request::put("/v1/settings")
        .json(&body)
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    read_json_response(response).await
}

/// Memuat favorit dan model terakhir dipakai dari server (`GET /v1/chat/models`).
///
/// # Errors
///
/// Server tidak menjawab atau body bukan JSON yang sesuai.
pub async fn fetch_model_prefs() -> Result<ModelPrefs, String> {
    let response = gloo_net::http::Request::get("/v1/chat/models")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    Ok(model_prefs::prefs_from_json(&body))
}

/// Personality untuk balasan (`GET /v1/chat/personality`).
///
/// # Errors
///
/// Server tidak menjawab atau body tidak sesuai.
pub async fn fetch_personality() -> Result<String, String> {
    let response = gloo_net::http::Request::get("/v1/chat/personality")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    crate::features::settings::parse_personality(&body)
        .ok_or_else(|| "respons tidak valid".to_owned())
}

/// Menyimpan personality (`PUT /v1/chat/personality`). Mengembalikan teks yang tersimpan.
///
/// # Errors
///
/// Teks terlalu panjang atau server tidak bisa dihubungi.
pub async fn save_personality(text: &str) -> Result<String, String> {
    let response = gloo_net::http::Request::put("/v1/chat/personality")
        .json(&crate::features::settings::personality_body(text))
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    crate::features::settings::parse_personality(&body)
        .ok_or_else(|| "respons tidak valid".to_owned())
}

/// Path file konteks proyek (`GET /v1/chat/context`).
///
/// # Errors
///
/// Server tidak menjawab atau body tidak sesuai.
pub async fn fetch_context() -> Result<String, String> {
    let response = gloo_net::http::Request::get("/v1/chat/context")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    crate::features::settings::parse_context(&body).ok_or_else(|| "respons tidak valid".to_owned())
}

/// Menyimpan path file konteks (`PUT /v1/chat/context`). Mengembalikan path yang tersimpan.
///
/// # Errors
///
/// Path ditolak server atau server tidak bisa dihubungi.
pub async fn save_context(path: &str) -> Result<String, String> {
    let response = gloo_net::http::Request::put("/v1/chat/context")
        .json(&crate::features::settings::context_body(path))
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    crate::features::settings::parse_context(&body).ok_or_else(|| "respons tidak valid".to_owned())
}

/// Masa simpan riwayat chat dalam hari (`GET /v1/chat/retention`).
///
/// # Errors
///
/// Server tidak menjawab atau body tidak sesuai.
pub async fn fetch_retention() -> Result<u32, String> {
    let response = gloo_net::http::Request::get("/v1/chat/retention")
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    crate::features::settings::parse_retention(&body)
        .ok_or_else(|| "respons tidak valid".to_owned())
}

/// Menyimpan masa simpan riwayat chat (`PUT /v1/chat/retention`). Mengembalikan nilai yang tersimpan.
///
/// # Errors
///
/// Server menolak nilai (di luar batas) atau tidak bisa dihubungi.
pub async fn save_retention(days: u32) -> Result<u32, String> {
    let response = gloo_net::http::Request::put("/v1/chat/retention")
        .json(&crate::features::settings::retention_body(days))
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    crate::features::settings::parse_retention(&body)
        .ok_or_else(|| "respons tidak valid".to_owned())
}

/// Menyimpan favorit dan model terakhir dipakai (`PUT /v1/chat/models`).
///
/// # Errors
///
/// Server menolak daftar (nama tidak valid, terlalu panjang) atau tidak bisa dihubungi.
pub async fn save_model_prefs(prefs: &ModelPrefs) -> Result<ModelPrefs, String> {
    let response = gloo_net::http::Request::put("/v1/chat/models")
        .json(&model_prefs::prefs_to_json(prefs))
        .map_err(|error| error.to_string())?
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = read_json_response(response).await?;
    Ok(model_prefs::prefs_from_json(&body))
}

/// Pesan yang ditampilkan saat `session.resync_required` berarti state thread harus dimuat lewat REST.
const SNAPSHOT_UNAVAILABLE: &str =
    "Server belum punya endpoint REST untuk memuat state thread. Muat ulang belum bisa dilakukan.";

/// Sambungan berhenti mencoba setelah sekian kali gagal sebelum frame pertama.
const MAX_FAILED_ATTEMPTS: u32 = 3;

/// Keadaan sambungan yang ditampilkan di layar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// `PLAESY_CHAT_WS_URL` tidak diatur saat build.
    Unconfigured,
    Connecting,
    /// Frame pertama dari server sudah diterima.
    Online,
    /// Terputus; akan dicoba lagi.
    Offline(String),
    /// Sambungan ditolak sebelum frame apa pun. Tidak dicoba lagi sampai halaman dimuat ulang.
    Blocked(String),
    /// Server punya sign-in, tetapi belum ada sesi. Tidak ada sambungan sampai user masuk.
    SignedOut,
}

/// Perintah dari UI ke coroutine sambungan. Perubahan state dilakukan di coroutine, karena
/// balasannya harus langsung dikirim lewat socket.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Send {
        thread_id: String,
        client_msg_id: String,
        text: String,
        model: Option<String>,
        thinking: Option<String>,
    },
    Cancel(String),
    /// Membuka thread dari riwayat server.
    Open(String),
    /// Menghapus thread dari server.
    Delete(String),
    /// Mencari riwayat dengan kata kunci.
    Search(String),
    /// Meminta ulang daftar riwayat.
    Refresh,
    Approve {
        thread_id: String,
        approval_id: String,
        approved: bool,
    },
}

/// Menjalankan `ws_url` sampai coroutine dihentikan. Setiap koneksi baru: `session.resume` untuk
/// tiap thread, lalu `chat.send` untuk pesan yang belum diakui (lihat `ChatState::on_connected`).
async fn run_link(
    ws_url: String,
    mut state: Signal<ChatState>,
    mut link: Signal<Link>,
    mut notice: Signal<Option<String>>,
    mut commands: UnboundedReceiver<Command>,
) {
    let mut failed_attempts: u32 = 0;
    loop {
        link.set(Link::Connecting);
        let socket = match WebSocket::open(&ws_url) {
            Ok(socket) => socket,
            Err(error) => {
                link.set(Link::Offline(error.to_string()));
                failed_attempts += 1;
                if failed_attempts >= MAX_FAILED_ATTEMPTS {
                    link.set(Link::Blocked(blocked_reason(&error.to_string())));
                    return;
                }
                backoff(failed_attempts).await;
                continue;
            }
        };
        let (mut write, mut read) = socket.split();
        let mut initial = state.with_mut(|s| s.on_connected());
        initial.extend(state.with_mut(|s| s.request_history()));
        let mut first_frame = false;
        let mut reason = String::from("koneksi terputus");

        if write_all(&mut write, state, initial).await.is_ok() {
            loop {
                match select(read.next(), commands.next()).await {
                    Either::Left((frame, _)) => match frame {
                        Some(Ok(Message::Text(text))) => {
                            if !first_frame {
                                first_frame = true;
                                failed_attempts = 0;
                                link.set(Link::Online);
                            }
                            let outbound = match rpc::parse(&text) {
                                Ok(frame) => state.with_mut(|s| s.on_frame(frame)),
                                Err(_) => Vec::new(),
                            };
                            if write_all(&mut write, state, outbound).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Bytes(_))) => {}
                        Some(Err(error)) => {
                            reason = error.to_string();
                            break;
                        }
                        None => break,
                    },
                    Either::Right((command, _)) => {
                        let Some(command) = command else {
                            // UI sudah tidak ada: hentikan coroutine.
                            return;
                        };
                        let outbound = apply_command(&mut state, &mut notice, command);
                        if write_all(&mut write, state, outbound).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }

        state.with_mut(|s| s.on_disconnected());
        if !first_frame {
            failed_attempts += 1;
            if failed_attempts >= MAX_FAILED_ATTEMPTS {
                link.set(Link::Blocked(blocked_reason(&reason)));
                return;
            }
        }
        link.set(Link::Offline(reason));
        backoff(failed_attempts.max(1)).await;
    }
}

fn apply_command(
    state: &mut Signal<ChatState>,
    notice: &mut Signal<Option<String>>,
    command: Command,
) -> Vec<Outbound> {
    match command {
        Command::Send {
            thread_id,
            client_msg_id,
            text,
            model,
            thinking,
        } => match state.with_mut(|s| {
            s.send_with(
                &thread_id,
                &client_msg_id,
                &text,
                ReplyChoice { model, thinking },
            )
        }) {
            Ok(mut outbound) => {
                notice.set(None);
                // Riwayat ikut diperbarui setelah setiap pesan, supaya thread baru langsung muncul.
                outbound.extend(state.with_mut(|s| s.request_history()));
                outbound
            }
            Err(error) => {
                notice.set(Some(format!("Pesan tidak dikirim: {error:?}")));
                Vec::new()
            }
        },
        Command::Cancel(thread_id) => state.with_mut(|s| s.cancel(&thread_id)),
        Command::Open(thread_id) => state.with_mut(|s| s.open_thread(&thread_id)),
        Command::Delete(thread_id) => state.with_mut(|s| s.delete_thread(&thread_id)),
        Command::Search(query) => state.with_mut(|s| s.search(&query)),
        Command::Refresh => state.with_mut(|s| s.request_history()),
        Command::Approve {
            thread_id,
            approval_id,
            approved,
        } => state.with_mut(|s| s.approve(&thread_id, &approval_id, approved)),
    }
}

/// Mengirim semua `Outbound::Send` dan memuat snapshot transcript bila buffer WebSocket sudah hilang.
async fn write_all<W>(
    write: &mut W,
    mut state: Signal<ChatState>,
    outbound: Vec<Outbound>,
) -> Result<(), ()>
where
    W: SinkExt<Message> + Unpin,
{
    for item in outbound {
        match item {
            Outbound::Send(line) => {
                write.send(Message::Text(line)).await.map_err(|_| ())?;
            }
            Outbound::LoadSnapshot { thread_id } => match fetch_thread_history(&thread_id).await {
                Ok(snapshot) => state.with_mut(|s| s.restore_snapshot(&thread_id, &snapshot)),
                Err(error) => state.with_mut(|s| s.snapshot_failed(&thread_id, &error)),
            },
        }
    }
    Ok(())
}

fn blocked_reason(detail: &str) -> String {
    // Galat WebSocket sebelum frame pertama. Penyebab paling umum: sesi sudah habis (server menolak
    // dengan 401), atau origin halaman tidak ada di daftar origin server (403).
    format!(
        "Sambungan chat gagal sebelum terhubung ({detail}). Jika sesi sudah habis, masuk ulang lewat \
         tombol Masuk. Jika server menolak origin, tambahkan origin halaman ini ke daftar origin server."
    )
}

async fn backoff(attempt: u32) {
    let delay = reconnect_delay(
        attempt.saturating_sub(1),
        Duration::from_millis(500),
        Duration::from_secs(10),
        0.5,
    );
    TimeoutFuture::new(delay.as_millis().min(u32::MAX as u128) as u32).await;
}

/// Titik masuk web untuk layar chat.
pub fn run() {
    dioxus::launch(ChatApp);
}

#[component]
pub fn ChatApp() -> Element {
    let mut state = use_signal(ChatState::new);
    // Pengaturan model untuk pemilih di header. Dimuat ulang setelah disimpan.
    let settings = use_resource(|| async move {
        let body = fetch_settings().await?;
        crate::features::settings::decode(&body)
    });
    let link = use_signal(|| {
        if ws_url().is_some() {
            Link::Connecting
        } else {
            Link::Unconfigured
        }
    });
    let mut notice = use_signal(|| None::<String>);
    let mut selected = use_signal(|| None::<String>);
    let mut draft = use_signal(String::new);
    let mut history_query = use_signal(String::new);
    // Pilihan model di composer, awalnya dari pengaturan tersimpan. Berlaku untuk pesan berikutnya.
    let mut composer_model = use_signal(String::new);
    let mut composer_thinking = use_signal(|| "medium".to_owned());
    let mut composer_seeded = use_signal(|| false);
    // Favorit dan model terakhir dipakai, dimuat dari server. Perubahan langsung disimpan.
    let prefs_loaded = use_resource(|| async move { fetch_model_prefs().await });
    let mut prefs = use_signal(ModelPrefs::default);
    let mut prefs_seeded = use_signal(|| false);
    use_effect(move || {
        if !composer_seeded() {
            if let Some(Ok(view)) = &*settings.read() {
                composer_model.set(view.model.clone());
                composer_thinking.set(if view.thinking {
                    "medium".to_owned()
                } else {
                    "off".to_owned()
                });
                composer_seeded.set(true);
            }
        }
        if !prefs_seeded() {
            if let Some(Ok(loaded)) = &*prefs_loaded.read() {
                prefs.set(loaded.clone());
                prefs_seeded.set(true);
            }
        }
    });

    let commands = use_coroutine(move |rx: UnboundedReceiver<Command>| async move {
        let mut link = link;
        match resolve_route().await {
            Route::Bff => {
                if let Some(url) = bff_ws_url() {
                    run_link(url, state, link, notice, rx).await;
                }
            }
            Route::Direct => {
                if let Some(url) = ws_url() {
                    run_link(url, state, link, notice, rx).await;
                }
            }
            Route::SignedOut => link.set(Link::SignedOut),
        }
    });

    let link_text = match link() {
        Link::Unconfigured => {
            "PLAESY_CHAT_WS_URL belum diatur saat build. Sambungan tidak dicoba.".to_owned()
        }
        Link::Connecting => "Menyambung...".to_owned(),
        Link::Online => "Terhubung.".to_owned(),
        Link::Offline(reason) => format!("Terputus ({reason}). Mencoba lagi..."),
        Link::Blocked(reason) => reason,
        Link::SignedOut => "Belum masuk. Chat memerlukan sesi.".to_owned(),
    };
    let online = link() == Link::Online;
    let thread_ids: Vec<String> = state().threads().map(|t| t.id.clone()).collect();
    let history_rows: Vec<(String, String)> = {
        let searching = !history_query().trim().is_empty();
        let items = if searching {
            state().search_hits().to_vec()
        } else {
            state().history().to_vec()
        };
        items
            .into_iter()
            .map(|item| {
                let label = if item.title.is_empty() {
                    "Tanpa judul".to_owned()
                } else {
                    item.title
                };
                (item.id, label)
            })
            .collect()
    };
    // Daftar thread menampilkan judul dari pesan pertama; id asli tetap di atribut `title` sebagai tooltip.
    let thread_rows: Vec<(String, String)> = state()
        .threads()
        .map(|t| (t.id.clone(), thread_title(&t.messages)))
        .collect();
    let active = selected().filter(|id| thread_ids.contains(id));
    let active_thread = active.as_ref().and_then(|id| state().thread(id).cloned());
    let busy = active_thread.as_ref().is_some_and(|t| t.busy());
    let message_total = active_thread.as_ref().map_or(0, |t| t.messages.len());
    let tool_total = active_thread.as_ref().map_or(0, |t| {
        t.messages.iter().map(|m| m.steps.len()).sum::<usize>()
    });
    let tool_running = active_thread.as_ref().map_or(0, |t| {
        t.messages
            .iter()
            .flat_map(|m| m.steps.iter())
            .filter(|s| s.result.is_none())
            .count()
    });
    let can_send = active_thread.is_some() && !draft().trim().is_empty() && !busy;
    // Message Scroller: saat balasan mengalir atau pesan baru masuk, log ikut turun ke pesan terbaru.
    // Efek ini membaca isi thread aktif, jadi ia dijalankan ulang tiap ada perubahan.
    use_effect(move || {
        let growth: usize = selected()
            .and_then(|id| state().thread(&id).cloned())
            .map_or(0, |t| {
                t.messages
                    .iter()
                    .map(|m| m.reply.len() + m.reasoning.len() + m.steps.len())
                    .sum()
            });
        let _ = growth;
        let _ = dioxus::document::eval(
            "const el = document.getElementById('chat-log'); if (el) el.scrollTop = el.scrollHeight;",
        );
    });

    rsx! {
        div { class: "flex h-screen w-full min-h-0",
            aside { class: "hidden w-56 shrink-0 flex-col gap-3 overflow-y-auto border-r border-border bg-card p-4 sm:flex xl:w-72",
                div { class: "flex items-center justify-between gap-2",
                    h2 { class: "text-sm font-semibold", "Thread" }
                    Button {
                        variant: ButtonVariant::Secondary,
                        size: ButtonSize::Sm,
                        onclick: move |_| {
                            let id = new_unique_id("thread");
                            state.with_mut(|s| s.create_thread(&id));
                            selected.set(Some(id));
                        },
                        "Thread baru"
                    }
                }
                p { class: "{MUTED_XS} leading-5",
                    "Riwayat disimpan di server dan tetap ada setelah halaman dimuat ulang."
                }
                input {
                    r#type: "search",
                    class: "h-8 w-full rounded-md border border-input bg-background px-2 text-sm outline-none placeholder:text-muted-foreground focus-visible:ring-2 focus-visible:ring-ring",
                    placeholder: "Cari riwayat",
                    "aria-label": "Cari riwayat thread",
                    value: "{history_query()}",
                    oninput: move |event| {
                        let text = event.value();
                        history_query.set(text.clone());
                        commands.send(Command::Search(text));
                    },
                }
                if !history_query().trim().is_empty() || !state().history().is_empty() {
                    p { class: "{MUTED_XS}", "Riwayat" }
                }
                for (id, label) in history_rows.clone() {
                    div { key: "h-{id}", class: "flex items-center gap-1",
                        button {
                            r#type: "button",
                            title: "{id}",
                            class: "flex min-w-0 flex-1 items-center gap-2 truncate rounded-md px-3 py-2 text-left text-sm {MUTED_SM} hover:bg-accent hover:text-accent-foreground",
                            onclick: {
                                let open_id = id.clone();
                                move |_| {
                                    selected.set(Some(open_id.clone()));
                                    commands.send(Command::Open(open_id.clone()));
                                }
                            },
                            span { class: "truncate", "{label}" }
                        }
                        button {
                            r#type: "button",
                            class: "h-7 w-7 shrink-0 rounded-md text-muted-foreground hover:bg-accent hover:text-foreground",
                            "aria-label": "Hapus thread dari riwayat",
                            onclick: {
                                let delete_id = id.clone();
                                move |_| {
                                    if selected() == Some(delete_id.clone()) {
                                        selected.set(None);
                                    }
                                    commands.send(Command::Delete(delete_id.clone()));
                                }
                            },
                            "×"
                        }
                    }
                }
                for (id, label) in thread_rows.clone() {
                    button {
                        key: "{id}",
                        title: "{id}",
                        class: if active.as_deref() == Some(id.as_str()) {
                            "flex w-full items-center gap-2 truncate rounded-md bg-accent px-3 py-2 text-left text-sm text-accent-foreground"
                        } else {
                            "flex w-full items-center gap-2 truncate rounded-md px-3 py-2 text-left {MUTED_SM} hover:bg-accent hover:text-accent-foreground"
                        },
                        "aria-current": "{active.as_deref() == Some(id.as_str())}",
                        onclick: {
                            let click_id = id.clone();
                            move |_| selected.set(Some(click_id.clone()))
                        },
                        span { class: "size-2 shrink-0 rounded-full bg-primary/60", "aria-hidden": "true" }
                        span { class: "truncate", "{label}" }
                    }
                }
            }
            section { class: "flex min-w-0 flex-1 flex-col",
                header { class: "flex flex-col gap-2 border-b border-border px-6 py-3",
                    div { class: "flex items-center justify-between gap-3",
                        h1 { class: "text-base font-semibold tracking-tight", "Chat" }
                        span {
                            class: "inline-flex items-center gap-1.5 text-xs",
                            class: if online { "text-muted-foreground" } else { "text-muted-foreground/80" },
                            role: "status",
                            "aria-live": "polite",
                            span { class: if online { "size-1.5 rounded-full bg-primary" } else { "size-1.5 rounded-full bg-muted-foreground/50" }, "aria-hidden": "true" }
                            "{link_text}"
                        }
                    }
                    div { class: "flex flex-wrap items-center gap-2",
                        if link() == Link::SignedOut {
                            a { class: "text-sm font-medium text-primary underline-offset-4 hover:underline", href: "/auth/login", "Masuk" }
                        }
                    }
                }
                match active_thread.clone() {
                    None => rsx! {
                        div { class: "m-auto {MUTED_SM}", "Pilih atau buat thread." }
                    },
                    Some(thread) => rsx! {
                        if let Reload::Failed(message) = &thread.reload {
                            p { class: "px-6 pt-4 text-sm text-destructive", "Muat ulang thread gagal: {message}" }
                        } else if thread.reload == Reload::Needed {
                            p { class: "px-6 pt-4 text-sm text-destructive", "Thread perlu dimuat ulang. {SNAPSHOT_UNAVAILABLE}" }
                        }
                        div { id: "chat-log", class: "mx-auto flex w-full max-w-3xl flex-1 flex-col gap-8 overflow-y-auto px-6 py-8", role: "log", "aria-live": "polite",
                            for message in thread.messages.iter() {
                                MessageTurn {
                                    key: "{message.client_msg_id}",
                                    message: message.clone(),
                                    on_restore: move |id: String| {
                                        spawn(async move {
                                            let notice_text = match restore_checkpoint(&id).await {
                                                Ok(_) => format!("Checkpoint {id} dikembalikan."),
                                                Err(error) => format!("Checkpoint {id} gagal dikembalikan: {error}"),
                                            };
                                            notice.set(Some(notice_text));
                                        });
                                    },
                                    on_decide: {
                                        let thread_id = thread.id.clone();
                                        move |(approval_id, approved): (String, bool)| {
                                            commands.send(Command::Approve { thread_id: thread_id.clone(), approval_id, approved });
                                        }
                                    },
                                }
                            }
                        }
                        if let Some(text) = notice() {
                            p {
                                class: if text.contains("gagal") { "px-6 pb-2 text-sm text-destructive" } else { "px-6 pb-2 text-sm text-muted-foreground" },
                                role: "status",
                                "{text}"
                            }
                        }
                        if thread.messages.is_empty() {
                            Suggestions {
                                items: SUGGESTIONS.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                                on_pick: move |text: String| draft.set(text),
                            }
                        }
                        PromptInput {
                            value: draft(),
                            toolbar: rsx! {
                                ModelPicker {
                                    model: composer_model(),
                                    thinking: composer_thinking(),
                                    favorites: prefs().favorites,
                                    recent: prefs().recent,
                                    disabled: false,
                                    on_pick: move |model: String| {
                                        composer_model.set(model.clone());
                                        let mut next = prefs();
                                        model_prefs::remember_recent(&mut next.recent, &model);
                                        persist_prefs(prefs, next);
                                    },
                                    on_favorite: move |model: String| {
                                        let mut next = prefs();
                                        model_prefs::toggle_favorite(&mut next.favorites, &model);
                                        persist_prefs(prefs, next);
                                    },
                                    on_thinking: move |level: String| composer_thinking.set(level),
                                }
                            },
                            can_send,
                            busy,
                            online,
                            on_input: move |text: String| draft.set(text),
                            on_submit: move |_| {
                                let Some(thread_id) = selected() else { return };
                                let text = draft();
                                let client_msg_id = new_client_msg_id();
                                let name = composer_model();
                                let model = model_prefs::is_valid_name(&name).then(|| name.trim().to_owned());
                                let thinking = if composer_seeded() { Some(composer_thinking()) } else { None };
                                if let Some(name) = &model {
                                    let mut next = prefs();
                                    model_prefs::remember_recent(&mut next.recent, name);
                                    persist_prefs(prefs, next);
                                }
                                commands.send(Command::Send { thread_id, client_msg_id, text: text.clone(), model, thinking });
                                draft.set(String::new());
                            },
                            on_cancel: move |_| {
                                if let Some(thread_id) = selected() {
                                    commands.send(Command::Cancel(thread_id));
                                }
                            },
                        }
                    },
                }
            }
            aside { class: "hidden w-72 shrink-0 flex-col gap-4 overflow-y-auto border-l border-border bg-card p-4 xl:flex", "aria-label": "Detail thread",
                h2 { class: "text-sm font-semibold", "Detail" }
                match active_thread.as_ref() {
                    None => rsx! { p { class: MUTED_XS, "Pilih thread untuk melihat detailnya." } },
                    Some(thread) => rsx! {
                        div { class: "grid gap-4 text-sm",
                            div { class: "flex items-center justify-between gap-2",
                                span { class: MUTED_XS, "Status" }
                                Badge { variant: if busy { BadgeVariant::Default } else { BadgeVariant::Secondary },
                                    if busy { "Sedang berjalan" } else { "Siap" } }
                            }
                            dl { class: "grid grid-cols-2 gap-x-3 gap-y-2 rounded-md border border-border p-3",
                                dt { class: MUTED_XS, "Pesan" }
                                dd { class: "text-right font-medium", "{message_total}" }
                                dt { class: MUTED_XS, "Tool" }
                                dd { class: "text-right font-medium", "{tool_total}" }
                                dt { class: MUTED_XS, "Tool berjalan" }
                                dd { class: "text-right font-medium", "{tool_running}" }
                            }
                            div { class: "grid gap-1",
                                span { class: MUTED_XS, "ID thread" }
                                span { class: "break-all font-mono text-xs text-muted-foreground", "{thread.id}" }
                            }
                        }
                    },
                }
            }
        }
    }
}

/// `client_msg_id` unik per pesan. Waktu dan angka acak mencegah tabrakan dengan id dari sesi
/// sebelumnya: server menyimpan 1.000 id terakhir per thread, dan id yang sama dianggap duplikat.
fn new_client_msg_id() -> String {
    new_unique_id("web")
}

/// Id unik yang dibuat di browser: prefix, waktu (ms), dan angka acak. Dipakai untuk id pesan dan id
/// thread. Id dari hitungan lokal dihindari karena bisa bentrok dengan thread lama di server.
fn new_unique_id(prefix: &str) -> String {
    let millis = js_sys::Date::now() as u64;
    let random = (js_sys::Math::random() * 1e9) as u64;
    format!("{prefix}-{millis:x}-{random:x}")
}
