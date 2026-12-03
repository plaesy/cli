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
