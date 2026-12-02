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

use crate::adapter::http::web::{bff_get, bff_session, FetchError};
use crate::adapter::ws::rpc::{self, reconnect_delay};
use crate::features::chat::state::{ChatState, Outbound, Reload, Status};
use dioxus::hooks::UnboundedReceiver;
use dioxus::prelude::*;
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

/// Satu baris tabel task dari `GET /v1/tasks`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskRow {
    pub status: String,
    pub name: String,
    pub title: String,
    pub phase: String,
}

/// Memuat daftar task: lewat `GET /bff/api/v1/tasks` bila ada sesi, atau `GET /v1/tasks` bila server
/// tanpa sign-in.
async fn fetch_tasks() -> Result<Vec<TaskRow>, String> {
    let body: serde_json::Value = match resolve_route().await {
        Route::Bff => bff_get("/v1/tasks")
            .await
            .map_err(|error| error.to_string())?,
        Route::SignedOut => return Err(SIGNED_OUT_TASKS.to_owned()),
        Route::Direct => {
            let response = gloo_net::http::Request::get("/v1/tasks")
                .send()
                .await
                .map_err(|error| error.to_string())?;
            if !response.ok() {
                return Err(format!("server menjawab HTTP {}", response.status()));
            }
            response.json().await.map_err(|error| error.to_string())?
        }
    };
    let rows = body["tasks"]
        .as_array()
        .ok_or("respons tidak punya daftar tasks")?;
    Ok(rows
        .iter()
        .map(|task| TaskRow {
            status: text_field(task, "status"),
            name: text_field(task, "name"),
            title: text_field(task, "title"),
            phase: text_field(task, "phase"),
        })
        .collect())
}

fn text_field(task: &serde_json::Value, key: &str) -> String {
    task[key].as_str().unwrap_or_default().to_owned()
}

/// Pesan yang ditampilkan saat `session.resync_required` berarti state thread harus dimuat lewat REST.
const SNAPSHOT_UNAVAILABLE: &str =
    "Server belum punya endpoint REST untuk memuat state thread. Muat ulang belum bisa dilakukan.";

/// Sambungan berhenti mencoba setelah sekian kali gagal sebelum frame pertama.
const MAX_FAILED_ATTEMPTS: u32 = 3;

const STYLE: &str = "
:root { --fg: #0F172A; --muted: #475569; --bg: #FFFFFF; --surface: #F1F5FD; --border: #E4ECFC; --primary: #2563EB; --danger: #DC2626; }
* { box-sizing: border-box; }
body { margin: 0; font-family: system-ui, -apple-system, 'Segoe UI', sans-serif; font-size: 16px; line-height: 1.5; color: var(--fg); background: var(--bg); }
button, textarea { font: inherit; }
button { min-height: 44px; min-width: 44px; padding: 0 14px; border: 1px solid var(--border); border-radius: 8px; background: var(--bg); color: var(--fg); cursor: pointer; transition: background-color 200ms ease, border-color 200ms ease; }
button:hover:not(:disabled) { background: var(--surface); }
button:disabled { color: var(--muted); cursor: not-allowed; }
button[aria-pressed='true'], .chat-thread[aria-current='true'] { border-color: var(--primary); color: var(--primary); font-weight: 600; }
button:focus-visible, textarea:focus-visible { outline: 2px solid var(--primary); outline-offset: 2px; }
textarea { width: 100%; min-height: 48px; padding: 10px 12px; border: 1px solid var(--border); border-radius: 8px; resize: vertical; }
.chat-header { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 8px 16px; border-bottom: 1px solid var(--border); }
.chat-status { font-size: 14px; color: var(--muted); }
.chat-shell { display: grid; grid-template-columns: minmax(200px, 260px) 1fr; height: calc(100vh - 57px); }
.chat-side { border-right: 1px solid var(--border); padding: 12px; overflow: auto; display: flex; flex-direction: column; gap: 8px; }
.chat-side .chat-thread { text-align: left; width: 100%; }
.chat-main { display: flex; flex-direction: column; gap: 12px; padding: 16px; min-width: 0; }
.chat-messages { flex: 1; overflow: auto; display: flex; flex-direction: column; gap: 8px; }
.chat-msg { max-width: 72ch; padding: 10px 12px; border-radius: 12px; background: var(--surface); }
.chat-msg .who { font-size: 13px; color: var(--muted); }
.chat-msg .chat-status { font-size: 13px; }
.chat-composer { display: flex; gap: 8px; align-items: flex-end; flex-wrap: wrap; }
.chat-composer textarea { flex: 1 1 240px; }
.chat-notice { color: #9a3412; font-size: 14px; margin: 0; }
.chat-tasks { width: 100%; border-collapse: collapse; font-size: 15px; }
.chat-tasks th, .chat-tasks td { text-align: left; padding: 8px 12px; border-bottom: 1px solid var(--border); }
.chat-tasks th { color: var(--muted); font-weight: 600; }
.chat-danger { color: var(--danger); }
.chat-tasks-wrap { overflow-x: auto; }
@media (max-width: 767px) {
  .chat-shell { grid-template-columns: 1fr; height: auto; min-height: calc(100vh - 57px); }
  .chat-side { border-right: none; border-bottom: 1px solid var(--border); flex-direction: row; flex-wrap: wrap; overflow: visible; }
  .chat-side .chat-thread { width: auto; }
}
@media (prefers-reduced-motion: reduce) { button { transition: none; } }
";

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
    },
    Cancel(String),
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
        let initial = state.with_mut(|s| s.on_connected());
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
        } => match state.with_mut(|s| s.send(&thread_id, &client_msg_id, &text)) {
            Ok(outbound) => {
                notice.set(None);
                outbound
            }
            Err(error) => {
                notice.set(Some(format!("Pesan tidak dikirim: {error:?}")));
                Vec::new()
            }
        },
        Command::Cancel(thread_id) => state.with_mut(|s| s.cancel(&thread_id)),
    }
}

/// Mengirim semua `Outbound::Send`. Permintaan snapshot dijawab dengan kegagalan, karena belum ada
/// endpoint REST untuk state thread.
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
            Outbound::LoadSnapshot { thread_id } => {
                state.with_mut(|s| s.snapshot_failed(&thread_id, SNAPSHOT_UNAVAILABLE));
            }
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

fn status_label(status: &Status) -> String {
    match status {
        Status::Sending => "Menunggu balasan".to_owned(),
        Status::Streaming => "Sedang membalas".to_owned(),
        Status::Done => "Selesai".to_owned(),
        Status::Cancelled => "Dibatalkan".to_owned(),
        Status::Failed(reason) => format!("Gagal: {reason}"),
    }
}

/// Titik masuk web untuk layar chat.
pub fn run() {
    dioxus::launch(ChatApp);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Chat,
    Tasks,
}

#[component]
pub fn ChatApp() -> Element {
    let mut state = use_signal(ChatState::new);
    let link = use_signal(|| {
        if ws_url().is_some() {
            Link::Connecting
        } else {
            Link::Unconfigured
        }
    });
    let notice = use_signal(|| None::<String>);
    let mut selected = use_signal(|| None::<String>);
    let mut draft = use_signal(String::new);
    let mut tab = use_signal(|| Tab::Chat);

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

    let mut reload_tasks = use_signal(|| 0u32);
    let tasks = use_resource(move || {
        let generation = reload_tasks();
        async move {
            let _ = generation;
            fetch_tasks().await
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
    let active = selected().filter(|id| thread_ids.contains(id));
    let active_thread = active.as_ref().and_then(|id| state().thread(id).cloned());
    let busy = active_thread.as_ref().is_some_and(|t| t.busy());
    let can_send = active_thread.is_some() && !draft().trim().is_empty() && !busy;

    rsx! {
        style { {STYLE} }
        header { class: "chat-header",
            button { "aria-pressed": "{tab() == Tab::Chat}", onclick: move |_| tab.set(Tab::Chat), "Chat" }
            button { "aria-pressed": "{tab() == Tab::Tasks}", onclick: move |_| tab.set(Tab::Tasks), "Task" }
            if link() == Link::SignedOut {
                a { class: "chat-signin", href: "/auth/login", "Masuk" }
            }
            span { class: "chat-status", role: "status", "aria-live": "polite", " {link_text}" }
        }
        if tab() == Tab::Tasks {
            main { class: "chat-main",
                h1 { "Task" }
                button { onclick: move |_| reload_tasks += 1, "Muat ulang" }
                match tasks.read_unchecked().clone() {
                    None => rsx! { p { "Memuat daftar task..." } },
                    Some(Err(message)) => rsx! { p { class: "chat-notice", "Daftar task gagal dimuat: {message}" } },
                    Some(Ok(rows)) if rows.is_empty() => rsx! { p { "Belum ada task di server." } },
                    Some(Ok(rows)) => rsx! {
                        div { class: "chat-tasks-wrap",
                        table { class: "chat-tasks",
                            thead { tr { th { "Status" } th { "Nama" } th { "Judul" } th { "Fase" } } }
                            tbody {
                                for row in rows.iter() {
                                    tr { key: "{row.name}",
                                        td { "{row.status}" }
                                        td { "{row.name}" }
                                        td { "{row.title}" }
                                        td { "{row.phase}" }
                                    }
                                }
                            }
                        }
                        }
                    },
                }
            }
        } else {
            div { class: "chat-shell",
                aside { class: "chat-side",
                    button {
                        onclick: move |_| {
                            let next = state().threads().count() + 1;
                            let id = format!("thread-{next}");
                            state.with_mut(|s| s.create_thread(&id));
                            selected.set(Some(id));
                        },
                        "Thread baru"
                    }
                    p { class: "chat-status", "Daftar thread hanya dari sesi ini. Server belum menyediakan daftar thread." }
                    for id in thread_ids.clone() {
                        button {
                            key: "{id}",
                            class: "chat-thread",
                            "aria-current": "{active.as_deref() == Some(id.as_str())}",
                            onclick: {
                                let click_id = id.clone();
                                move |_| selected.set(Some(click_id.clone()))
                            },
                            "{id}"
                        }
                    }
                }
                main { class: "chat-main",
                    match active_thread.clone() {
                        None => rsx! { p { "Pilih atau buat thread." } },
                        Some(thread) => rsx! {
                            if let Reload::Failed(message) = &thread.reload {
                                p { class: "chat-notice", "Muat ulang thread gagal: {message}" }
                            } else if thread.reload == Reload::Needed {
                                p { class: "chat-notice", "Thread perlu dimuat ulang. {SNAPSHOT_UNAVAILABLE}" }
                            }
                            div { class: "chat-messages", role: "log", "aria-live": "polite",
                                for message in thread.messages.iter() {
                                    div { class: "chat-msg", key: "{message.client_msg_id}",
                                        div { class: "who", "Anda" }
                                        div { "{message.user_text}" }
                                        if !message.reply.is_empty() {
                                            div { class: "who", "Balasan" }
                                            div { "{message.reply}" }
                                        }
                                        div { class: "chat-status", "{status_label(&message.status)}" }
                                    }
                                }
                            }
                            if let Some(text) = notice() {
                                p { class: "chat-notice", role: "alert", "{text}" }
                            }
                            div { class: "chat-composer",
                                textarea {
                                    "aria-label": "Tulis pesan",
                                    value: "{draft}",
                                    placeholder: "Tulis pesan",
                                    oninput: move |event| draft.set(event.value()),
                                }
                                div {
                                    button {
                                        disabled: !can_send,
                                        onclick: move |_| {
                                            let Some(thread_id) = selected() else { return };
                                            let text = draft();
                                            let client_msg_id = new_client_msg_id();
                                            commands.send(Command::Send { thread_id, client_msg_id, text: text.clone() });
                                            draft.set(String::new());
                                        },
                                        if online { "Kirim" } else { "Kirim (menunggu sambungan)" }
                                    }
                                    if busy {
                                        button {
                                            onclick: move |_| {
                                                if let Some(thread_id) = selected() {
                                                    commands.send(Command::Cancel(thread_id));
                                                }
                                            },
                                            "Batalkan"
                                        }
                                    }
                                }
                            }
                        },
                    }
                }
            }
        }
    }
}

/// `client_msg_id` unik per pesan. Waktu dan angka acak mencegah tabrakan dengan id dari sesi
/// sebelumnya: server menyimpan 1.000 id terakhir per thread, dan id yang sama dianggap duplikat.
fn new_client_msg_id() -> String {
    let millis = js_sys::Date::now() as u64;
    let random = (js_sys::Math::random() * 1e9) as u64;
    format!("web-{millis:x}-{random:x}")
}
