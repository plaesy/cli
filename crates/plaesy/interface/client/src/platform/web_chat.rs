//! Layar chat web di atas JSON-RPC 2.0 WebSocket (`GET /v1/ws`, lihat
//! `docs/platform/realtime-ws-rpc.md`).
//!
//! Aturan protokol ada di `features::chat::state` dan `adapter::ws::rpc`. File ini hanya menjalankan
//! sambungan dan menampilkan state.
//!
//! Batas yang diketahui: server mewajibkan `Authorization: Bearer` pada handshake, dan API WebSocket
//! browser tidak bisa mengirim header itu. Sambungan dari browser karena itu ditolak, dan layar
//! menampilkan status "ditolak" sampai server menerima autentikasi lain. Daftar task belum ada
//! endpoint REST, jadi tab Task hanya menyatakan itu.

use crate::adapter::ws::rpc::{self, reconnect_delay};
use crate::features::chat::state::{ChatState, Outbound, Reload, Status};
use dioxus::hooks::UnboundedReceiver;
use dioxus::prelude::*;
use futures_util::future::{select, Either};
use futures_util::{SinkExt, StreamExt};
use gloo_net::websocket::{futures::WebSocket, Message};
use gloo_timers::future::TimeoutFuture;
use std::time::Duration;

/// Alamat `ws://` atau `wss://` server, diatur saat build. Tanpa nilai ini sambungan tidak dicoba.
const WS_URL: Option<&str> = option_env!("PLAESY_CHAT_WS_URL");

/// Pesan yang ditampilkan saat `session.resync_required` berarti state thread harus dimuat lewat REST.
const SNAPSHOT_UNAVAILABLE: &str =
    "Server belum punya endpoint REST untuk memuat state thread. Muat ulang belum bisa dilakukan.";

/// Sambungan berhenti mencoba setelah sekian kali gagal sebelum frame pertama.
const MAX_FAILED_ATTEMPTS: u32 = 3;

const STYLE: &str = "
body { font-family: system-ui, sans-serif; margin: 0; }
.chat-shell { display: grid; grid-template-columns: 240px 1fr; height: 100vh; }
.chat-side { border-right: 1px solid #ddd; padding: 12px; overflow: auto; }
.chat-main { display: flex; flex-direction: column; padding: 12px; min-width: 0; }
.chat-messages { flex: 1; overflow: auto; }
.chat-msg { margin: 8px 0; padding: 8px; border-radius: 6px; background: #f4f4f5; }
.chat-msg .who { font-size: 12px; color: #666; }
.chat-status { font-size: 12px; color: #444; }
.chat-thread.active { font-weight: 600; }
.chat-composer { display: flex; gap: 8px; }
.chat-composer textarea { flex: 1; min-height: 48px; }
.chat-notice { color: #9a3412; font-size: 13px; }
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
    ws_url: &'static str,
    mut state: Signal<ChatState>,
    mut link: Signal<Link>,
    mut notice: Signal<Option<String>>,
    mut commands: UnboundedReceiver<Command>,
) {
    let mut failed_attempts: u32 = 0;
    loop {
        link.set(Link::Connecting);
        let socket = match WebSocket::open(ws_url) {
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
    // Penyebab yang dipastikan hanya galat WebSocket. Jika server aktif dan menolak dengan 401,
    // kemungkinan besar penyebabnya: browser tidak bisa mengirim header Authorization.
    format!(
        "Sambungan ke /v1/ws gagal sebelum terhubung ({detail}). Jika server aktif, \
         penyebab yang sudah diketahui: browser tidak bisa mengirim header Authorization, \
         sedangkan server mewajibkan Bearer di handshake."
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
        if WS_URL.is_some() {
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
        if let Some(url) = WS_URL {
            run_link(url, state, link, notice, rx).await;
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
            button { onclick: move |_| tab.set(Tab::Chat), "Chat" }
            button { onclick: move |_| tab.set(Tab::Tasks), "Task" }
            span { class: "chat-status", " {link_text}" }
        }
        if tab() == Tab::Tasks {
            main { class: "chat-main",
                h1 { "Task" }
                p { "Daftar dan status task belum tersedia. Server tidak punya endpoint REST untuk task dari vault (`.plaesy/tasks`), dan klien tidak membaca vault langsung." }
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
                            class: if active.as_deref() == Some(id.as_str()) { "chat-thread active" } else { "chat-thread" },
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
                            div { class: "chat-messages",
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
                                p { class: "chat-notice", "{text}" }
                            }
                            div { class: "chat-composer",
                                textarea {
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
