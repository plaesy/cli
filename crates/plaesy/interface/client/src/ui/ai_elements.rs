//! Pola AI Elements (shadcn) untuk chat: Message, Reasoning, Tool, dan Terminal. Setiap komponen
//! dibangun dari komponen shadcn yang sudah ada (`dioxus_shadcn`) dan palet di [`super::palette`].
//! Modul ini tidak tahu protokol: data dan callback dikirim dari pemanggil.

use super::ai_elements_tree::{FileTree, Sources};
use super::test_results::{parse_summary, TestResults};
use crate::adapter::ws::rpc::{ChecklistItem, ContextUsage, TurnCheckpoint};
use crate::features::chat::state::{Message, Status, Step};
use dioxus::prelude::*;
use dioxus_shadcn::{
    badge::{Badge, BadgeVariant},
    button::{Button, ButtonVariant},
    message::{Message as ShadMessage, MessageAlign},
};

/// Satu turn chat: pesan pengguna, penalaran, langkah tool, balasan, dan status.
/// Satu turn chat: bubble pesan pengguna di kanan, lalu balasan model di kiri dengan penalaran, langkah
/// tool, rencana, sumber, dan teksnya. Tidak ada label; peran terlihat dari posisi dan warna.
#[component]
pub fn MessageTurn(
    message: Message,
    on_decide: EventHandler<(String, bool)>,
    on_restore: EventHandler<String>,
) -> Element {
    let streaming = message.status == Status::Streaming;
    rsx! {
        div { class: "flex flex-col gap-6",
            // Not `MessageAlign::End`: in this dioxus-shadcn version `justify-end` combined with `flex-row-reverse`
            // pushes the bubble to the left.
            div { class: "flex w-full justify-end",
                div { class: "max-w-[80%] whitespace-pre-wrap break-words rounded-2xl rounded-br-md border border-border px-4 py-2.5 text-[15px] leading-6 text-foreground shadow-sm", style: "background:var(--surface-2);",
                    "{message.user_text}"
                }
            }
            ShadMessage { align: MessageAlign::Start,
                div {
                    class: "flex size-8 shrink-0 items-center justify-center rounded-full border border-border bg-card text-sm font-semibold text-foreground",
                    "aria-hidden": "true",
                    "P"
                }
                div { class: "grid min-w-0 flex-1 gap-3",
                    if !message.reasoning.is_empty() || !message.steps.is_empty() {
                        ChainOfThought { label: chain_label(message.steps.len()), open: streaming,
                            if !message.reasoning.is_empty() {
                                Reasoning { text: message.reasoning.clone(), streaming }
                            }
                            if !message.steps.is_empty() {
                                TaskList { steps: message.steps.clone() }
                            }
                        }
                    }
                    if !message.plan.is_empty() {
                        Plan { items: message.plan.clone() }
                    }
                    if let Some(usage) = message.context.clone() {
                        Context { usage }
                    }
                    if !message.sources.is_empty() {
                        Sources { items: message.sources.clone() }
                    }
                    if !message.file_changes.is_empty() {
                        FileTree { paths: message.file_changes.clone() }
                    }
                    if let Some(checkpoint) = message.checkpoint.clone() {
                        CheckpointCard { checkpoint, on_restore }
                    }
                    if !message.queue.is_empty() {
                        Queue { items: message.queue.clone() }
                    }
                    for step in message.steps.iter() {
                        ToolCall { key: "{step.call_id}", step: step.clone(), on_decide }
                    }
                    if !message.reply.is_empty() {
                        div { class: "rounded-2xl rounded-tl-md border border-border bg-card px-4 py-3 shadow-sm",
                            super::citations::CitedText { text: message.reply.clone(), known: message.sources.clone() }
                        }
                    }
                    if message.reply.is_empty() && matches!(message.status, Status::Sending | Status::Streaming) {
                        p { class: "animate-pulse text-sm text-muted-foreground", role: "status", "{status_label(&message.status)}…" }
                    }
                    if matches!(message.status, Status::Failed(_)) {
                        p { class: "text-sm text-destructive", role: "alert", "{status_label(&message.status)}" }
                    }
                    if message.status == Status::Cancelled {
                        p { class: "text-xs text-muted-foreground", "Dibatalkan" }
                    }
                }
            }
        }
    }
}

/// Checkpoint balasan: file yang ditulis beserta keadaan sebelumnya (diubah atau dibuat). Isi file
/// sebelumnya tersimpan di server selama proses berjalan.
#[component]
pub fn CheckpointCard(checkpoint: TurnCheckpoint, on_restore: EventHandler<String>) -> Element {
    rsx! {
        section { class: "{super::components::PANEL} text-sm", "aria-label": "Checkpoint",
            p { class: "font-medium", "Checkpoint {checkpoint.id}" }
            p { class: "mt-1 text-xs text-muted-foreground", "Isi file sebelum balasan ini tersimpan di server." }
            Button {
                variant: ButtonVariant::Secondary,
                class: "mt-2",
                onclick: { let id = checkpoint.id.clone(); move |_| on_restore.call(id.clone()) },
                "Kembalikan file"
            }
            ul { class: "mt-2 flex list-none flex-col gap-1 p-0 font-mono text-xs",
                for (index, file) in checkpoint.files.into_iter().enumerate() {
                    li { key: "{index}", class: "flex items-center justify-between gap-2",
                        span { class: "break-all", "{file.path}" }
                        Badge { variant: BadgeVariant::Outline, if file.existed { "diubah" } else { "dibuat" } }
                    }
                }
            }
        }
    }
}

/// Pemakaian konteks model dari panggilan terakhir. Server tidak mengirim batas jendela model,
/// jadi komponen ini hanya menampilkan jumlah token, bukan persentase.
#[component]
pub fn Context(usage: ContextUsage) -> Element {
    rsx! {
        div { class: "flex flex-wrap items-center gap-3 px-1 pt-2 text-xs text-muted-foreground", "aria-label": "Konteks",
            span { title: "Jumlah token input panggilan model terakhir", "Konteks: {usage.input_tokens} token" }
            if let Some(output) = usage.output_tokens {
                span { "Keluaran: {output} token" }
            }
        }
    }
}

/// Label status satu item rencana atau antrean.
fn checklist_status(status: &str) -> (&'static str, BadgeVariant) {
    match status {
        "done" => ("Selesai", BadgeVariant::Secondary),
        "in_progress" => ("Berjalan", BadgeVariant::Default),
        _ => ("Menunggu", BadgeVariant::Outline),
    }
}

/// Satu baris rencana atau antrean: teks dan badge status.
#[component]
fn ChecklistRow(item: ChecklistItem) -> Element {
    let (label, variant) = checklist_status(&item.status);
    rsx! {
        li { class: "flex items-center justify-between gap-2",
            span { class: "break-words", "{item.text}" }
            Badge { variant, "{label}" }
        }
    }
}

/// Rencana langkah agen dengan jumlah yang sudah selesai.
#[component]
pub fn Plan(items: Vec<ChecklistItem>) -> Element {
    let total = items.len();
    let done = items.iter().filter(|item| item.status == "done").count();
    rsx! {
        section { class: "{super::components::PANEL} text-sm", "aria-label": "Rencana",
            div { class: "flex items-center justify-between gap-2",
                span { class: "font-medium", "Rencana" }
                span { class: "text-xs text-muted-foreground", "{done}/{total} selesai" }
            }
            ol { class: "mt-2 flex list-none flex-col gap-2 p-0",
                for (index, item) in items.into_iter().enumerate() {
                    ChecklistRow { key: "{index}", item }
                }
            }
        }
    }
}

/// Antrean pekerjaan agen, dipisah menjadi yang masih tersisa dan yang sudah selesai.
#[component]
pub fn Queue(items: Vec<ChecklistItem>) -> Element {
    let (done, left): (Vec<ChecklistItem>, Vec<ChecklistItem>) =
        items.into_iter().partition(|item| item.status == "done");
    rsx! {
        section { class: "{super::components::PANEL} text-sm", "aria-label": "Antrean",
            span { class: "font-medium", "Antrean" }
            if !left.is_empty() {
                p { class: "text-xs font-medium text-muted-foreground", "Tersisa ({left.len()})" }
                ul { class: "mt-1 flex list-none flex-col gap-2 p-0",
                    for (index, item) in left.into_iter().enumerate() {
                        ChecklistRow { key: "left-{index}", item }
                    }
                }
            }
            if !done.is_empty() {
                p { class: "mt-3 text-xs font-medium text-muted-foreground", "Selesai ({done.len()})" }
                ul { class: "mt-1 flex list-none flex-col gap-2 p-0",
                    for (index, item) in done.into_iter().enumerate() {
                        ChecklistRow { key: "done-{index}", item }
                    }
                }
            }
        }
    }
}

/// Label ringkasan proses agen, mis. "Proses: 2 langkah".
#[must_use]
pub fn chain_label(steps: usize) -> String {
    match steps {
        0 => "Langkah agen".to_owned(),
        1 => "1 langkah dijalankan".to_owned(),
        n => format!("{n} langkah dijalankan"),
    }
}

/// Status satu langkah untuk daftar Task. Langkah yang menunggu persetujuan diberi label sendiri.
#[must_use]
pub fn task_state(step: &Step) -> &'static str {
    if step.awaiting_approval.is_some() {
        "Menunggu persetujuan"
    } else {
        step_status(step)
    }
}

/// Daftar langkah agen dalam urutan kejadian, dengan status tiap langkah (AI Elements: Task).
#[component]
pub fn TaskList(steps: Vec<Step>) -> Element {
    rsx! {
        section { class: "text-sm", "aria-label": "Langkah agen",
            ol { class: "flex list-none flex-col gap-1.5 p-0",
                for (index, step) in steps.into_iter().enumerate() {
                    li { key: "{index}", class: "flex items-center justify-between gap-2",
                        span { class: "break-all font-mono text-xs", "{step.name}" }
                        Badge { variant: BadgeVariant::Outline, "{task_state(&step)}" }
                    }
                }
            }
        }
    }
}

/// Ringkasan proses agen yang bisa dibuka menjadi isinya (AI Elements: Chain of Thought). Terbuka
/// selama penalaran masih di-stream.
#[component]
pub fn ChainOfThought(label: String, open: bool, children: Element) -> Element {
    rsx! {
        details { class: "{super::components::PANEL} text-sm", open,
            summary { class: "cursor-pointer select-none font-medium leading-6", "{label}" }
            div { class: "mt-3 flex flex-col gap-3", {children} }
        }
    }
}

/// Penalaran model. Terbuka selama masih di-stream.
#[component]
pub fn Reasoning(text: String, streaming: bool) -> Element {
    rsx! {
        details { class: "{super::components::PANEL} text-sm", open: streaming,
            summary { class: "cursor-pointer font-medium",
                if streaming { "Sedang berpikir…" } else { "Penalaran" }
            }
            pre { class: "mt-2 whitespace-pre-wrap break-words text-xs text-muted-foreground", "{text}" }
        }
    }
}

/// Satu pemanggilan tool: nama, status, input, persetujuan bila diminta, lalu keluaran terminal.
/// `on_decide` menerima (id persetujuan, diizinkan).
#[component]
pub fn ToolCall(step: Step, on_decide: EventHandler<(String, bool)>) -> Element {
    let awaiting = step.awaiting_approval.clone();
    let failed = step.result.as_ref().is_some_and(|result| !result.ok);
    // Hasil tes juga dibuka otomatis, supaya ringkasannya langsung terlihat.
    let has_tests = step
        .result
        .as_ref()
        .is_some_and(|result| result.ok && parse_summary(&result.output).is_some());
    rsx! {
        // Terbuka saat menunggu persetujuan (supaya tombolnya terlihat) dan saat gagal (supaya galatnya terlihat).
        details { class: "{super::components::PANEL} text-sm", open: awaiting.is_some() || failed || has_tests,
            summary { class: "flex cursor-pointer select-none items-center justify-between gap-2 leading-6",
                span { class: "min-w-0 truncate font-medium", "Tool: {step.name}" }
                span { class: "flex shrink-0 items-center gap-2",
                    Badge { variant: BadgeVariant::Outline, "{step_status(&step)}" }
                }
            }
            // Input is shown as a labelled block so it reads as the call's argument, not as stray text.
            div { class: "mt-2 grid gap-1",
                span { class: "text-xs font-medium text-muted-foreground", "Input" }
                pre { class: "overflow-x-auto whitespace-pre-wrap break-all rounded-md bg-muted/40 p-2 font-mono text-xs", "{step.input}" }
            }
            if let Some(approval_id) = awaiting.clone() {
                Confirmation {
                    question: step.approval_text.clone().unwrap_or_default(),
                    on_decide: move |approved| on_decide.call((approval_id.clone(), approved)),
                }
            }
            if let Some(result) = &step.result {
                if result.ok {
                    Terminal { output: result.output.clone(), running: false }
                    if let Some(summary) = parse_summary(&result.output) {
                        TestResults { summary }
                    }
                } else {
                    StackTrace { tool: step.name.clone(), output: result.output.clone() }
                }
            } else if !step.live_output.is_empty() {
                Terminal { output: step.live_output.join("\n"), running: true }
            }
        }
    }
}

/// Persetujuan sebelum tool berjalan (AI Elements: Confirmation). Pertanyaan, lalu Izinkan dan Tolak.
/// Kartu ini hanya muncul selama tool menunggu keputusan, dan menjadi tidak aktif setelah dijawab.
#[component]
pub fn Confirmation(question: String, on_decide: EventHandler<bool>) -> Element {
    rsx! {
        section { class: "mt-2 grid gap-2 rounded-md border border-border bg-muted/40 p-3", role: "group", "aria-label": "Persetujuan",
            p { class: "text-sm font-medium leading-6", "{question}" }
            div { class: "flex flex-wrap gap-2",
                Button { onclick: move |_| on_decide.call(true), "Izinkan" }
                Button {
                    variant: ButtonVariant::Outline,
                    onclick: move |_| on_decide.call(false),
                    "Tolak"
                }
            }
        }
    }
}

/// Keluaran perintah. Saat `running`, label menunjukkan bahwa keluaran masih bertambah.
#[component]
pub fn Terminal(output: String, running: bool) -> Element {
    rsx! {
        div { class: "mt-2 overflow-hidden rounded-md border border-border bg-muted/40",
            div { class: "flex items-center justify-between border-b border-border px-3 py-1.5 text-xs text-muted-foreground",
                span { "Terminal" }
                if running { span { "berjalan…" } }
            }
            pre { class: "max-h-72 overflow-auto whitespace-pre-wrap break-all p-3 font-mono text-xs", "{output}" }
        }
    }
}

pub fn status_label(status: &Status) -> String {
    match status {
        Status::Sending => "Menunggu balasan".to_owned(),
        Status::Streaming => "Sedang membalas".to_owned(),
        Status::Done => "Selesai".to_owned(),
        Status::Cancelled => "Dibatalkan".to_owned(),
        Status::Failed(reason) => format!("Gagal: {reason}"),
    }
}

/// Label status satu langkah tool.
fn step_status(step: &crate::features::chat::state::Step) -> &'static str {
    match &step.result {
        None => "berjalan",
        Some(result) if result.ok => "selesai",
        Some(_) => "gagal",
    }
}

/// Saran prompt untuk thread yang belum punya pesan. Klik hanya mengisi kotak tulis.
pub const SUGGESTIONS: [&str; 3] = [
    "Ringkas task yang sedang berjalan",
    "Apa yang diblokir saat ini?",
    "Jalankan cargo test dan laporkan hasilnya",
];

/// Kotak tulis pesan dengan tombol kirim dan, saat agen berjalan, tombol batalkan.
#[component]
pub fn PromptInput(
    value: String,
    can_send: bool,
    busy: bool,
    online: bool,
    on_input: EventHandler<String>,
    on_submit: EventHandler<()>,
    on_cancel: EventHandler<()>,
    toolbar: Element,
) -> Element {
    rsx! {
        div { class: "mx-auto mb-4 flex w-full max-w-3xl flex-col rounded-2xl border border-border bg-card shadow-sm transition-shadow focus-within:shadow-md focus-within:ring-2 focus-within:ring-ring/40",
            div { class: "flex items-end gap-3 px-4 pt-3",
            textarea {
                class: "min-h-[56px] max-h-48 flex-1 resize-none border-0 bg-transparent px-1 py-1.5 text-base leading-6 outline-none placeholder:text-muted-foreground",
                "aria-label": "Tulis pesan",
                value: "{value}",
                placeholder: "Tulis pesan",
                oninput: move |event| on_input.call(event.value()),
            }
            div { class: "flex gap-2",
                Button {
                    variant: ButtonVariant::Primary,
                    class: "h-9 rounded-xl px-4 font-medium",
                    disabled: !can_send,
                    onclick: move |_| on_submit.call(()),
                    if online { "Kirim" } else { "Kirim (menunggu sambungan)" }
                }
                if busy {
                    Button {
                        variant: ButtonVariant::Outline,
                        onclick: move |_| on_cancel.call(()),
                        "Batalkan"
                    }
                }
            }
            }
            div { class: "flex flex-wrap items-center justify-between gap-2 border-t border-border/60 px-3 py-2", {toolbar} }
        }
    }
}

/// Deretan saran prompt. Setiap saran dikirim ke `on_pick` untuk mengisi kotak tulis.
#[component]
pub fn Suggestions(items: Vec<String>, on_pick: EventHandler<String>) -> Element {
    rsx! {
        div { class: "flex flex-wrap justify-center gap-2 px-4 pb-4 pt-6", role: "group", "aria-label": "Saran prompt",
            for item in items {
                button {
                    key: "{item}",
                    r#type: "button",
                    class: "rounded-full border border-border bg-card px-4 py-2 text-sm text-foreground shadow-sm transition-colors hover:bg-accent focus-visible:ring-2 focus-visible:ring-ring",
                    onclick: {
                        let text = item.clone();
                        move |_| on_pick.call(text.clone())
                    },
                    "{item}"
                }
            }
        }
    }
}

/// Galat satu tool: pesan pertama sebagai judul galat, baris berikutnya sebagai rincian (frame).
#[component]
pub fn StackTrace(tool: String, output: String) -> Element {
    let mut lines = output.lines();
    let message = lines.next().unwrap_or_default().to_owned();
    let frames: Vec<String> = lines.map(str::to_owned).collect();
    rsx! {
        div { class: "mt-2 rounded-md border border-destructive/40 bg-muted/40 p-3 text-xs",
            div { class: "font-medium text-destructive", "Galat tool: {tool}" }
            p { class: "mt-1 break-words", "{message}" }
            if !frames.is_empty() {
                ul { class: "mt-2 flex list-none flex-col gap-1 font-mono text-muted-foreground", "aria-label": "Rincian galat",
                    for frame in frames {
                        li { key: "{frame}", class: "break-all", "{frame}" }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features::chat::state::StepResult;

    fn step(result: Option<StepResult>) -> Step {
        Step {
            call_id: "c1".into(),
            name: "write_file".into(),
            input: serde_json::Value::Null,
            result,
            awaiting_approval: None,
            live_output: Vec::new(),
            approval_text: None,
        }
    }

    #[test]
    fn step_status_follows_the_result() {
        assert_eq!(step_status(&step(None)), "berjalan");
        assert_eq!(
            step_status(&step(Some(StepResult {
                ok: true,
                output: String::new()
            }))),
            "selesai"
        );
        assert_eq!(
            step_status(&step(Some(StepResult {
                ok: false,
                output: String::new()
            }))),
            "gagal"
        );
    }

    #[test]
    fn failed_status_shows_the_reason() {
        assert_eq!(
            status_label(&Status::Failed("kuota habis".into())),
            "Gagal: kuota habis"
        );
    }
    #[test]
    fn task_state_shows_a_pending_approval_before_the_result() {
        let mut waiting = step(None);
        waiting.awaiting_approval = Some("ap-1".into());
        assert_eq!(task_state(&waiting), "Menunggu persetujuan");
        assert_eq!(task_state(&step(None)), "berjalan");
        assert_eq!(
            task_state(&step(Some(StepResult {
                ok: true,
                output: String::new()
            }))),
            "selesai"
        );
    }

    #[test]
    fn chain_label_counts_the_steps() {
        assert_eq!(chain_label(0), "Langkah agen");
        assert_eq!(chain_label(1), "1 langkah dijalankan");
        assert_eq!(chain_label(3), "3 langkah dijalankan");
    }
}
