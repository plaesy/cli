use super::*;
use crate::adapter::ws::rpc::{ClientMsgIdError, Event, Incoming, RpcError, StreamEvent};
use serde_json::{json, Value};

fn lines(out: &[Outbound]) -> Vec<Value> {
    out.iter()
        .map(|o| match o {
            Outbound::Send(line) => serde_json::from_str(line).expect("baris JSON"),
            other => panic!("diharapkan kiriman WebSocket, dapat {other:?}"),
        })
        .collect()
}

fn id_of(line: &Value) -> u64 {
    line["id"].as_u64().expect("id numerik")
}

fn method_of(line: &Value) -> &str {
    line["method"].as_str().expect("method")
}

fn delta(thread: &str, seq: u64, cid: &str, text: &str) -> Incoming {
    Incoming::Event(Event {
        thread_id: thread.into(),
        seq,
        client_msg_id: cid.into(),
        kind: StreamEvent::Delta(text.into()),
    })
}

fn done(thread: &str, seq: u64, cid: &str, text: &str) -> Incoming {
    Incoming::Event(Event {
        thread_id: thread.into(),
        seq,
        client_msg_id: cid.into(),
        kind: StreamEvent::Done(text.into()),
    })
}

fn cancelled(thread: &str, seq: u64, cid: &str) -> Incoming {
    Incoming::Event(Event {
        thread_id: thread.into(),
        seq,
        client_msg_id: cid.into(),
        kind: StreamEvent::Cancelled,
    })
}

fn ok(id: u64, result: Value) -> Incoming {
    Incoming::Response {
        id: Some(id),
        outcome: Ok(result),
    }
}

fn err(id: u64, code: i64, message: &str) -> Incoming {
    Incoming::Response {
        id: Some(id),
        outcome: Err(RpcError {
            code,
            message: message.into(),
        }),
    }
}

fn resume_ok(thread: &str, last_seq: u64, resync_required: bool) -> Value {
    json!({
        "thread_id": thread,
        "last_seq": last_seq,
        "replayed": 0,
        "resync_required": resync_required,
    })
}

fn message<'a>(state: &'a ChatState, thread: &str, cid: &str) -> &'a Message {
    state
        .thread(thread)
        .and_then(|t| t.messages.iter().find(|m| m.client_msg_id == cid))
        .expect("pesan ada")
}

/// Keadaan tersambung dengan satu thread `t1` yang resume-nya sudah dibalas.
fn connected() -> ChatState {
    let mut state = ChatState::new();
    state.create_thread("t1");
    let out = state.on_connected();
    let resume = lines(&out);
    state.on_frame(ok(id_of(&resume[0]), resume_ok("t1", 0, false)));
    state
}

#[test]
fn send_while_connected_emits_chat_send_and_marks_sending() {
    let mut state = connected();
    let out = state.send("t1", "m-1", "halo dunia").expect("kirim");
    let line = &lines(&out)[0];
    assert_eq!(method_of(line), "chat.send");
    assert_eq!(line["params"]["client_msg_id"], "m-1");
    assert_eq!(line["params"]["text"], "halo dunia");
    assert_eq!(message(&state, "t1", "m-1").status, Status::Sending);
    assert!(state.thread("t1").unwrap().busy());
}

#[test]
fn deltas_stream_into_reply_and_done_completes_the_message() {
    let mut state = connected();
    state.send("t1", "m-1", "halo dunia").unwrap();
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    assert_eq!(message(&state, "t1", "m-1").status, Status::Streaming);
    state.on_frame(delta("t1", 2, "m-1", " dunia"));
    assert_eq!(message(&state, "t1", "m-1").reply, "halo dunia");
    state.on_frame(done("t1", 3, "m-1", "halo dunia"));
    let m = message(&state, "t1", "m-1");
    assert_eq!(m.status, Status::Done);
    assert!(!state.thread("t1").unwrap().busy());
}

#[test]
fn send_response_before_done_does_not_complete_the_message() {
    let mut state = connected();
    let sent = state.send("t1", "m-1", "halo dunia").unwrap();
    let sid = id_of(&lines(&sent)[0]);
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    state.on_frame(ok(
        sid,
        json!({ "thread_id": "t1", "client_msg_id": "m-1", "text": "halo dunia", "duplicate": false }),
    ));
    let m = message(&state, "t1", "m-1");
    assert!(m.acknowledged);
    assert_eq!(m.status, Status::Streaming, "selesai hanya dari chat.done");
    state.on_frame(done("t1", 2, "m-1", "halo dunia"));
    assert_eq!(message(&state, "t1", "m-1").status, Status::Done);
}

#[test]
fn done_before_send_response_is_accepted_in_either_order() {
    let mut state = connected();
    let sent = state.send("t1", "m-1", "halo").unwrap();
    let sid = id_of(&lines(&sent)[0]);
    state.on_frame(done("t1", 1, "m-1", "halo"));
    assert_eq!(message(&state, "t1", "m-1").status, Status::Done);
    state.on_frame(ok(
        sid,
        json!({ "thread_id": "t1", "client_msg_id": "m-1", "text": "halo", "duplicate": false }),
    ));
    let m = message(&state, "t1", "m-1");
    assert_eq!(m.status, Status::Done);
    assert!(m.acknowledged);
}

#[test]
fn events_with_seq_not_above_last_seq_are_dropped() {
    let mut state = connected();
    state.send("t1", "m-1", "halo").unwrap();
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    assert_eq!(message(&state, "t1", "m-1").reply, "halo");
    assert_eq!(state.thread("t1").unwrap().last_seq, 1);
}

#[test]
fn seq_gap_is_not_applied_and_triggers_one_resume() {
    let mut state = connected();
    state.send("t1", "m-1", "halo").unwrap();

    let out = state.on_frame(delta("t1", 2, "m-1", " dunia"));
    let resume = lines(&out);
    assert_eq!(resume.len(), 1);
    assert_eq!(method_of(&resume[0]), "session.resume");
    assert_eq!(resume[0]["params"]["last_seq"], 0);
    assert_eq!(
        message(&state, "t1", "m-1").reply,
        "",
        "celah tidak diterapkan"
    );

    // Selama resume masih menunggu, celah berikutnya tidak memicu resume lagi.
    assert!(state.on_frame(delta("t1", 3, "m-1", "!")).is_empty());

    // Event yang diulang dari buffer lalu balasan resume.
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    state.on_frame(delta("t1", 2, "m-1", " dunia"));
    state.on_frame(delta("t1", 3, "m-1", "!"));
    state.on_frame(ok(id_of(&resume[0]), resume_ok("t1", 3, false)));
    assert_eq!(message(&state, "t1", "m-1").reply, "halo dunia!");
    assert_eq!(state.thread("t1").unwrap().last_seq, 3);
}

#[test]
fn replayed_events_before_resume_response_are_applied_and_response_adds_nothing() {
    let mut state = ChatState::new();
    state.create_thread("t1");
    assert!(state.send("t1", "m-1", "halo dunia").unwrap().is_empty());

    let out = state.on_connected();
    let sent = lines(&out);
    assert_eq!(method_of(&sent[0]), "session.resume");
    assert_eq!(
        method_of(&sent[1]),
        "chat.send",
        "pesan yang belum diakui dikirim ulang"
    );
    assert_eq!(sent[1]["params"]["client_msg_id"], "m-1");
    let rid = id_of(&sent[0]);
    let sid = id_of(&sent[1]);

    state.on_frame(delta("t1", 1, "m-1", "halo"));
    state.on_frame(delta("t1", 2, "m-1", " dunia"));
    state.on_frame(done("t1", 3, "m-1", "halo dunia"));
    assert!(state
        .on_frame(ok(rid, resume_ok("t1", 3, false)))
        .is_empty());
    assert!(state
        .on_frame(ok(
            sid,
            json!({ "thread_id": "t1", "client_msg_id": "m-1", "text": "halo dunia", "duplicate": true }),
        ))
        .is_empty());

    let m = message(&state, "t1", "m-1");
    assert_eq!(m.status, Status::Done);
    assert_eq!(m.reply, "halo dunia");
    assert!(m.acknowledged);
}

#[test]
fn resync_notice_before_resume_response_requests_snapshot_once() {
    let mut state = ChatState::new();
    state.create_thread("t1");
    let out = state.on_connected();
    let rid = id_of(&lines(&out)[0]);

    let notice = state.on_frame(Incoming::ResyncRequired {
        thread_id: "t1".into(),
        last_seq: 9,
    });
    assert_eq!(
        notice,
        vec![Outbound::LoadSnapshot {
            thread_id: "t1".into()
        }]
    );

    let response = state.on_frame(ok(rid, resume_ok("t1", 9, true)));
    assert!(response.is_empty(), "snapshot tidak diminta dua kali");
    let thread = state.thread("t1").unwrap();
    assert_eq!(thread.reload, Reload::Needed);
    assert_eq!(thread.last_seq, 9);

    state.snapshot_failed("t1", "endpoint state thread belum tersedia");
    assert_eq!(
        state.thread("t1").unwrap().reload,
        Reload::Failed("endpoint state thread belum tersedia".into())
    );
}

#[test]
fn resync_response_without_notice_still_requests_snapshot() {
    let mut state = ChatState::new();
    state.create_thread("t1");
    let out = state.on_connected();
    let rid = id_of(&lines(&out)[0]);
    let response = state.on_frame(ok(rid, resume_ok("t1", 12, true)));
    assert_eq!(
        response,
        vec![Outbound::LoadSnapshot {
            thread_id: "t1".into()
        }]
    );
    assert_eq!(state.thread("t1").unwrap().last_seq, 12);
}

#[test]
fn unsolicited_resync_notice_resumes_from_applied_seq() {
    let mut state = connected();
    state.send("t1", "m-1", "halo").unwrap();
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    let out = state.on_frame(Incoming::ResyncRequired {
        thread_id: "t1".into(),
        last_seq: 40,
    });
    let resume = lines(&out);
    assert_eq!(method_of(&resume[0]), "session.resume");
    assert_eq!(
        resume[0]["params"]["last_seq"], 1,
        "dari seq yang diterapkan klien"
    );
    assert_eq!(state.thread("t1").unwrap().reload, Reload::None);
}

#[test]
fn failed_resume_marks_thread_reload_failed() {
    let mut state = ChatState::new();
    state.create_thread("t1");
    let out = state.on_connected();
    let rid = id_of(&lines(&out)[0]);
    state.on_frame(err(rid, -32602, "params must include thread_id"));
    assert_eq!(
        state.thread("t1").unwrap().reload,
        Reload::Failed("params must include thread_id".into())
    );
}

#[test]
fn reconnect_resumes_every_thread_before_resending_unacknowledged_sends() {
    let mut state = connected();
    state.create_thread("t2");
    state.send("t1", "m-1", "halo").unwrap();
    state.on_disconnected();
    // Saat terputus, pesan tetap tersimpan dan tidak dikirim.
    assert_eq!(message(&state, "t1", "m-1").status, Status::Sending);

    let out = state.on_connected();
    let sent = lines(&out);
    let methods: Vec<&str> = sent.iter().map(method_of).collect();
    assert_eq!(methods, ["session.resume", "session.resume", "chat.send"]);
    assert_eq!(
        sent[2]["params"]["client_msg_id"], "m-1",
        "client_msg_id tetap sama"
    );
}

#[test]
fn disconnect_discards_pending_replies_and_keeps_stream_status() {
    let mut state = connected();
    let sent = state.send("t1", "m-1", "halo dunia").unwrap();
    let old_sid = id_of(&lines(&sent)[0]);
    state.on_frame(delta("t1", 1, "m-1", "halo"));
    state.on_disconnected();
    assert_eq!(message(&state, "t1", "m-1").status, Status::Streaming);

    // Balasan dari koneksi lama tidak boleh mengubah state.
    state.on_frame(ok(
        old_sid,
        json!({ "thread_id": "t1", "client_msg_id": "m-1", "text": "x", "duplicate": false }),
    ));
    assert!(!message(&state, "t1", "m-1").acknowledged);

    let out = state.on_connected();
    let sent = lines(&out);
    assert_eq!(method_of(&sent[1]), "chat.send");
    let new_sid = id_of(&sent[1]);
    assert_ne!(new_sid, old_sid);
    state.on_frame(ok(new_sid, json!({ "thread_id": "t1", "client_msg_id": "m-1", "text": "halo dunia", "duplicate": true })));
    assert!(message(&state, "t1", "m-1").acknowledged);
}

#[test]
fn resend_stored_cancellation_marks_message_cancelled_not_failed() {
    let mut state = connected();
    let sent = state.send("t1", "m-1", "halo").unwrap();
    let old_sid = id_of(&lines(&sent)[0]);
    state.on_disconnected();
    state.on_frame(err(old_sid, ERR_CANCELLED, "request cancelled"));

    let out = state.on_connected();
    let resend = lines(&out);
    let new_sid = id_of(&resend[1]);
    state.on_frame(err(new_sid, ERR_CANCELLED, "request cancelled"));
    assert_eq!(message(&state, "t1", "m-1").status, Status::Cancelled);
}

#[test]
fn busy_thread_is_failed_and_not_resent_after_reconnect() {
    let mut state = connected();
    let sent = state.send("t1", "m-2", "kedua").unwrap();
    let sid = id_of(&lines(&sent)[0]);
    state.on_frame(err(
        sid,
        ERR_THREAD_BUSY,
        "thread already has an active stream",
    ));
    let m = message(&state, "t1", "m-2");
    assert!(matches!(m.status, Status::Failed(_)));
    assert!(m.acknowledged);

    state.on_disconnected();
    let out = state.on_connected();
    let sent = lines(&out);
    let methods: Vec<&str> = sent.iter().map(method_of).collect();
    assert_eq!(
        methods,
        ["session.resume"],
        "pesan yang sudah dijawab tidak dikirim ulang"
    );
}

#[test]
fn send_is_rejected_while_thread_is_busy_or_input_is_invalid() {
    let mut state = connected();
    assert_eq!(
        state.send("nope", "m-x", "halo"),
        Err(SendError::UnknownThread("nope".into()))
    );
    assert_eq!(state.send("t1", "m-x", "   "), Err(SendError::EmptyText));
    assert_eq!(
        state.send("t1", "", "halo"),
        Err(SendError::InvalidClientMsgId(ClientMsgIdError::Empty))
    );

    state.send("t1", "m-1", "halo").unwrap();
    assert_eq!(
        state.send("t1", "m-1", "lagi"),
        Err(SendError::DuplicateClientMsgId("m-1".into()))
    );
    assert_eq!(state.send("t1", "m-2", "lagi"), Err(SendError::Busy));

    state.on_frame(done("t1", 1, "m-1", "halo"));
    assert!(state.send("t1", "m-2", "lagi").is_ok());
}

#[test]
fn oversized_message_is_rejected_without_state_change() {
    let mut state = connected();
    let big = "a".repeat(rpc::MAX_MESSAGE_BYTES);
    assert!(matches!(
        state.send("t1", "m-1", &big),
        Err(SendError::TooLarge { .. })
    ));
    assert!(state.thread("t1").unwrap().messages.is_empty());
}

#[test]
fn cancel_sends_chat_cancel_and_chat_cancelled_event_completes() {
    let mut state = connected();
    state.send("t1", "m-1", "halo dunia").unwrap();
    state.on_frame(delta("t1", 1, "m-1", "halo"));

    let out = state.cancel("t1");
    let line = &lines(&out)[0];
    assert_eq!(method_of(line), "chat.cancel");
    assert_eq!(line["params"]["thread_id"], "t1");

    // Balasan `cancelled:false` tidak mengubah status.
    state.on_frame(ok(
        id_of(line),
        json!({ "thread_id": "t1", "cancelled": false }),
    ));
    assert_eq!(message(&state, "t1", "m-1").status, Status::Streaming);

    state.on_frame(cancelled("t1", 2, "m-1"));
    assert_eq!(message(&state, "t1", "m-1").status, Status::Cancelled);
}

#[test]
fn cancel_response_error_minus_32800_marks_cancelled() {
    let mut state = connected();
    let sent = state.send("t1", "m-1", "halo").unwrap();
    let sid = id_of(&lines(&sent)[0]);
    state.on_frame(err(sid, ERR_CANCELLED, "request cancelled"));
    let m = message(&state, "t1", "m-1");
    assert_eq!(m.status, Status::Cancelled);
    assert!(m.acknowledged);
}

#[test]
fn cancel_is_a_no_op_while_disconnected_or_for_unknown_thread() {
    let mut state = ChatState::new();
    state.create_thread("t1");
    assert!(state.cancel("t1").is_empty());
    let mut state = connected();
    assert!(state.cancel("nope").is_empty());
}

#[test]
fn events_for_unknown_threads_or_messages_are_ignored() {
    let mut state = connected();
    assert!(state.on_frame(delta("tidak-ada", 1, "m-1", "x")).is_empty());
    assert!(state.on_frame(delta("t1", 1, "tidak-ada", "x")).is_empty());
    assert_eq!(state.thread("t1").unwrap().last_seq, 1);
}

#[test]
fn notification_frames_change_nothing() {
    let mut state = connected();
    let before = state.clone();
    assert!(state
        .on_frame(Incoming::Notification {
            method: "notification".into()
        })
        .is_empty());
    assert_eq!(state.thread("t1"), before.thread("t1"));
}

#[test]
fn request_ids_are_unique_across_the_session() {
    let mut state = connected();
    let a = lines(&state.send("t1", "m-1", "a").unwrap())[0].clone();
    let b = lines(&state.cancel("t1"))[0].clone();
    let c = lines(&state.on_frame(Incoming::ResyncRequired {
        thread_id: "t1".into(),
        last_seq: 0,
    }))[0]
        .clone();
    let ids = [id_of(&a), id_of(&b), id_of(&c)];
    assert_eq!(
        ids.iter().collect::<std::collections::BTreeSet<_>>().len(),
        3
    );
}

fn tool_call(
    thread: &str,
    seq: u64,
    cid: &str,
    call_id: &str,
    name: &str,
    input: Value,
) -> Incoming {
    Incoming::Event(Event {
        thread_id: thread.into(),
        seq,
        client_msg_id: cid.into(),
        kind: StreamEvent::ToolCall {
            call_id: call_id.into(),
            name: name.into(),
            input,
        },
    })
}

fn tool_result(
    thread: &str,
    seq: u64,
    cid: &str,
    call_id: &str,
    ok: bool,
    output: &str,
) -> Incoming {
    Incoming::Event(Event {
        thread_id: thread.into(),
        seq,
        client_msg_id: cid.into(),
        kind: StreamEvent::ToolResult {
            call_id: call_id.into(),
            ok,
            output: output.into(),
        },
    })
}

#[test]
fn tool_events_add_steps_and_fill_their_results() {
    let mut state = connected();
    state.send("t1", "m-1", "baca notas").unwrap();
    state.on_frame(tool_call(
        "t1",
        1,
        "m-1",
        "toolu_1",
        "read_file",
        json!({ "path": "notas.txt" }),
    ));
    let message_now = message(&state, "t1", "m-1");
    assert_eq!(message_now.status, Status::Streaming);
    assert_eq!(message_now.steps.len(), 1);
    assert_eq!(message_now.steps[0].name, "read_file");
    assert_eq!(message_now.steps[0].input["path"], "notas.txt");
    assert!(message_now.steps[0].result.is_none(), "tool masih berjalan");

    state.on_frame(tool_result("t1", 2, "m-1", "toolu_1", true, "catatan"));
    assert_eq!(
        message(&state, "t1", "m-1").steps[0].result,
        Some(StepResult {
            ok: true,
            output: "catatan".into(),
        })
    );
}

#[test]
fn a_result_without_its_call_is_ignored_and_a_failed_tool_is_kept() {
    let mut state = connected();
    state.send("t1", "m-1", "baca notas").unwrap();
    state.on_frame(tool_result("t1", 1, "m-1", "ghost", false, "x"));
    assert!(message(&state, "t1", "m-1").steps.is_empty());

    state.on_frame(tool_call("t1", 2, "m-1", "t2", "read_file", json!({})));
    state.on_frame(tool_result("t1", 3, "m-1", "t2", false, "izin ditolak"));
    assert_eq!(
        message(&state, "t1", "m-1").steps[0].result,
        Some(StepResult {
            ok: false,
            output: "izin ditolak".into(),
        })
    );
}

#[test]
fn tool_steps_survive_the_final_answer() {
    let mut state = connected();
    state.send("t1", "m-1", "baca notas").unwrap();
    state.on_frame(tool_call("t1", 1, "m-1", "t3", "list_dir", json!({})));
    state.on_frame(tool_result("t1", 2, "m-1", "t3", true, "a.txt"));
    state.on_frame(done("t1", 3, "m-1", "Ada a.txt."));
    let message_now = message(&state, "t1", "m-1");
    assert_eq!(message_now.status, Status::Done);
    assert_eq!(message_now.reply, "Ada a.txt.");
    assert_eq!(message_now.steps.len(), 1);
}

#[test]
fn reasoning_accumulates_before_the_answer_and_keeps_its_steps_apart() {
    let mut state = connected();
    state.send("t1", "m-1", "pikir dulu").unwrap();
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 1,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::Reasoning {
            text: "perlu baca ".into(),
        },
    }));
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 2,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::Reasoning {
            text: "file".into(),
        },
    }));
    let message_now = message(&state, "t1", "m-1");
    assert_eq!(message_now.reasoning, "perlu baca file");
    assert!(message_now.steps.is_empty());
    assert_eq!(message_now.status, Status::Streaming);
}

#[test]
fn approval_request_marks_the_step_until_its_result_arrives() {
    let mut state = connected();
    state.send("t1", "m-1", "tulis").unwrap();
    state.on_frame(tool_call(
        "t1",
        1,
        "m-1",
        "w1",
        "write_file",
        json!({ "path": "a.txt" }),
    ));
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 2,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::ApprovalRequest {
            approval_id: "ap-7".into(),
            call_id: "w1".into(),
            name: "write_file".into(),
            input: json!({ "path": "a.txt" }),
            summary: "Tulis file a.txt (3 byte)".into(),
        },
    }));
    assert_eq!(
        message(&state, "t1", "m-1").steps[0]
            .awaiting_approval
            .as_deref(),
        Some("ap-7")
    );

    state.on_frame(tool_result(
        "t1",
        3,
        "m-1",
        "w1",
        true,
        "ditulis 3 byte ke a.txt",
    ));
    assert!(message(&state, "t1", "m-1").steps[0]
        .awaiting_approval
        .is_none());
}

#[test]
fn approve_sends_the_decision_for_its_thread() {
    let mut state = connected();
    state.send("t1", "m-1", "tulis").unwrap();
    let out = state.approve("t1", "ap-7", false);
    let line = &lines(&out)[0];
    assert_eq!(method_of(line), "chat.approve");
    assert_eq!(line["params"]["thread_id"], "t1");
    assert_eq!(line["params"]["approval_id"], "ap-7");
    assert_eq!(line["params"]["approved"], false);
}

#[test]
fn terminal_output_lines_are_kept_on_their_step_in_order() {
    let mut state = connected();
    state.send("t1", "m-1", "jalankan").unwrap();
    state.on_frame(tool_call(
        "t1",
        1,
        "m-1",
        "tm1",
        "terminal",
        json!({ "command": "dir" }),
    ));
    for (seq, line) in [(2, "baris satu"), (3, "baris dua")] {
        state.on_frame(Incoming::Event(Event {
            thread_id: "t1".into(),
            seq,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::TerminalOutput {
                call_id: "tm1".into(),
                line: line.into(),
            },
        }));
    }
    let step = &message(&state, "t1", "m-1").steps[0];
    assert_eq!(step.live_output, vec!["baris satu", "baris dua"]);
    assert!(step.result.is_none());
}

#[test]
fn plan_and_queue_events_replace_the_list_and_stay_out_of_the_steps() {
    use crate::adapter::ws::rpc::ChecklistItem;
    let mut state = connected();
    state.send("t1", "m-1", "rencanakan").unwrap();
    let item = |text: &str, status: &str| ChecklistItem {
        text: text.into(),
        status: status.into(),
    };
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 1,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::Plan {
            items: vec![item("Baca", "in_progress")],
        },
    }));
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 2,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::Plan {
            items: vec![item("Baca", "done"), item("Tulis", "pending")],
        },
    }));
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 3,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::ToolCall {
            call_id: "q1".into(),
            name: "update_queue".into(),
            input: serde_json::json!({}),
        },
    }));
    state.on_frame(Incoming::Event(Event {
        thread_id: "t1".into(),
        seq: 4,
        client_msg_id: "m-1".into(),
        kind: StreamEvent::Queue {
            items: vec![item("Tulis", "pending")],
        },
    }));
    let message_now = message(&state, "t1", "m-1");
    assert_eq!(
        message_now.plan,
        vec![item("Baca", "done"), item("Tulis", "pending")]
    );
    assert_eq!(message_now.queue, vec![item("Tulis", "pending")]);
    assert!(
        message_now.steps.is_empty(),
        "checklist tools must not appear as tool steps"
    );
}

#[test]
fn thread_title_is_the_first_user_message_cut_to_one_line() {
    let mut state = connected();
    state.create_thread("t1");
    assert_eq!(
        title(&state.thread("t1").expect("thread").messages),
        "Thread baru"
    );

    let long =
        "perbaiki bug login di halaman pembayaran yang gagal setiap kali pengguna menekan tombol
baris kedua";
    state.send("t1", "m-1", long).expect("kirim");
    let shown = title(&state.thread("t1").expect("thread").messages);
    assert!(shown.ends_with('…'), "{shown}");
    assert!(!shown.contains('\n'), "{shown}");
    assert_eq!(shown.chars().count(), 49, "48 characters and an ellipsis");
}

/// Mengambil id permintaan terakhir yang dikirim.
fn last_id(out: &[Outbound]) -> u64 {
    id_of(&lines(out)[0])
}

#[test]
fn structured_snapshot_restores_tool_steps_after_reload() {
    let mut state = connected();
    state.create_thread("t1");
    state.restore_snapshot(
        "t1",
        &json!({
            "messages": [
                {"role": "user", "text": "baca file", "created_at": 1},
                {"role": "assistant", "text": "selesai", "created_at": 2}
            ],
            "events": [
                {"jsonrpc": "2.0", "method": "chat.tool_call", "params": {
                    "thread_id": "t1", "seq": 1, "client_msg_id": "m-1",
                    "call_id": "tool-1", "name": "read_file", "input": {"path": "a.txt"}
                }},
                {"jsonrpc": "2.0", "method": "chat.tool_result", "params": {
                    "thread_id": "t1", "seq": 2, "client_msg_id": "m-1",
                    "call_id": "tool-1", "ok": true, "output": "isi"
                }},
                {"jsonrpc": "2.0", "method": "chat.done", "params": {
                    "thread_id": "t1", "seq": 3, "client_msg_id": "m-1", "text": "selesai"
                }}
            ]
        }),
    );
    let message = &state.thread("t1").expect("thread").messages[0];
    assert_eq!(message.client_msg_id, "m-1");
    assert_eq!(message.steps.len(), 1);
    assert_eq!(
        message.steps[0].result.as_ref().expect("result").output,
        "isi"
    );
    assert_eq!(message.reply, "selesai");
}

#[test]
fn history_loads_after_connect_and_lists_the_stored_threads() {
    let mut state = ChatState::new();
    state.on_connected();
    let out = state.request_history();
    assert_eq!(method_of(&lines(&out)[0]), "chat.threads.list");
    let id = last_id(&out);
    state.on_frame(ok(
        id,
        json!({"threads": [
            {"id": "t1", "title": "Halo", "updated_at": 5, "message_count": 2}
        ]}),
    ));
    assert_eq!(state.history().len(), 1);
    assert_eq!(state.history()[0].title, "Halo");
    assert_eq!(state.history()[0].message_count, 2);
}

#[test]
fn opening_a_stored_thread_restores_its_messages_without_resuming_it() {
    let mut state = ChatState::new();
    state.on_connected();
    let out = state.open_thread("lama");
    assert_eq!(method_of(&lines(&out)[0]), "chat.thread.get");
    let id = id_of(&lines(&out)[0]);
    state.on_frame(ok(
        id,
        json!({
            "id": "lama",
            "messages": [
                {"role": "user", "text": "pertanyaan satu", "created_at": 1},
                {"role": "assistant", "text": "jawaban satu", "created_at": 2},
                {"role": "user", "text": "pertanyaan dua", "created_at": 3}
            ]
        }),
    ));
    let thread = state.thread("lama").expect("restored");
    assert_eq!(thread.messages.len(), 2);
    assert_eq!(thread.messages[0].user_text, "pertanyaan satu");
    assert_eq!(thread.messages[0].reply, "jawaban satu");
    assert_eq!(thread.messages[0].status, Status::Done);
    assert_eq!(
        thread.messages[1].reply, "",
        "a question without an answer stays empty"
    );
    assert_eq!(
        thread.messages[1].status,
        Status::Failed(NO_STORED_REPLY.to_owned()),
        "a question without a stored answer is marked failed"
    );

    // Koneksi berikutnya tidak boleh mengirim session.resume untuk thread dari riwayat.
    let reconnect = state.on_connected();
    assert!(
        lines(&reconnect)
            .iter()
            .all(|l| method_of(l) != "session.resume"),
        "stored threads have no server buffer"
    );
}

#[test]
fn opening_a_thread_already_in_memory_asks_the_server_nothing() {
    let mut state = ChatState::new();
    state.on_connected();
    state.create_thread("ada");
    assert!(state.open_thread("ada").is_empty());
}

#[test]
fn search_sends_the_query_and_empty_query_only_clears_results() {
    let mut state = ChatState::new();
    state.on_connected();
    let out = state.search("  jakarta  ");
    let sent = lines(&out);
    assert_eq!(method_of(&sent[0]), "chat.search");
    assert_eq!(sent[0]["params"]["query"], "jakarta", "query is trimmed");
    let id = id_of(&sent[0]);
    state.on_frame(ok(
        id,
        json!({"threads": [{"id": "t9", "title": "Jakarta", "updated_at": 1, "message_count": 1}]}),
    ));
    assert_eq!(state.search_hits().len(), 1);

    assert!(state.search("   ").is_empty(), "blank query sends nothing");
    assert!(
        state.search_hits().is_empty(),
        "blank query clears the hits"
    );
}

#[test]
fn delete_removes_the_thread_from_history_and_memory_when_the_server_confirms() {
    let mut state = ChatState::new();
    state.on_connected();
    let out = state.open_thread("hapus");
    state.on_frame(ok(
        id_of(&lines(&out)[0]),
        json!({"id": "hapus", "messages": [
            {"role": "user", "text": "x", "created_at": 1}
        ]}),
    ));
    let out = state.delete_thread("hapus");
    assert_eq!(method_of(&lines(&out)[0]), "chat.thread.delete");
    state.on_frame(ok(id_of(&lines(&out)[0]), json!({"deleted": true})));
    assert!(state.thread("hapus").is_none());
}

#[test]
fn a_failed_delete_keeps_the_thread() {
    let mut state = ChatState::new();
    state.on_connected();
    let out = state.open_thread("tetap");
    state.on_frame(ok(
        id_of(&lines(&out)[0]),
        json!({"id": "tetap", "messages": [
            {"role": "user", "text": "x", "created_at": 1}
        ]}),
    ));
    let out = state.delete_thread("tetap");
    state.on_frame(ok(id_of(&lines(&out)[0]), json!({"deleted": false})));
    assert!(state.thread("tetap").is_some());
}

#[test]
fn a_thread_still_streaming_cannot_be_deleted() {
    let mut state = ChatState::new();
    state.on_connected();
    state.create_thread("aktif");
    state.send("aktif", "m1", "masih jalan").expect("send");
    assert!(
        state.delete_thread("aktif").is_empty(),
        "busy thread is never deleted from the client"
    );
}

#[test]
fn history_requests_wait_for_a_connection() {
    let mut state = ChatState::new();
    assert!(state.request_history().is_empty());
    assert!(state.search("apa").is_empty());
    assert!(state.open_thread("x").is_empty());
    assert!(state.delete_thread("x").is_empty());
}
