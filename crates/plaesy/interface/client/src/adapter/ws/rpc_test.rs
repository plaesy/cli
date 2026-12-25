use super::*;
use serde_json::json;

fn parsed(text: &str) -> Incoming {
    parse(text).expect("pesan valid harus bisa diuraikan")
}

#[test]
fn request_builders_produce_jsonrpc_2_0_envelopes() {
    let send: Value = serde_json::from_str(&chat_send(7, "t1", "m-1", "halo dunia")).unwrap();
    assert_eq!(send["jsonrpc"], "2.0");
    assert_eq!(send["id"], 7);
    assert_eq!(send["method"], "chat.send");
    assert_eq!(send["params"]["thread_id"], "t1");
    assert_eq!(send["params"]["client_msg_id"], "m-1");
    assert_eq!(send["params"]["text"], "halo dunia");

    let cancel: Value = serde_json::from_str(&chat_cancel(8, "t1")).unwrap();
    assert_eq!(cancel["method"], "chat.cancel");
    assert_eq!(cancel["params"], json!({ "thread_id": "t1" }));

    let resume: Value = serde_json::from_str(&session_resume(9, "t1", 21)).unwrap();
    assert_eq!(resume["method"], "session.resume");
    assert_eq!(
        resume["params"],
        json!({ "thread_id": "t1", "last_seq": 21 })
    );
}

#[test]
fn client_msg_id_must_be_non_empty_and_at_most_128_bytes() {
    assert_eq!(validate_client_msg_id(""), Err(ClientMsgIdError::Empty));
    assert!(validate_client_msg_id(&"a".repeat(128)).is_ok());
    assert_eq!(
        validate_client_msg_id(&"a".repeat(129)),
        Err(ClientMsgIdError::TooLong { bytes: 129 })
    );
    // Panjang dihitung dalam byte, bukan karakter: 43 karakter "é" = 86 byte, 65 karakter = 130 byte.
    assert!(validate_client_msg_id(&"é".repeat(64)).is_ok());
    assert_eq!(
        validate_client_msg_id(&"é".repeat(65)),
        Err(ClientMsgIdError::TooLong { bytes: 130 })
    );
}

#[test]
fn parses_chat_delta_done_and_cancelled_events() {
    let delta = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.delta","params":{"thread_id":"t1","seq":3,"client_msg_id":"m-1","delta":" dunia"}}"#,
    );
    assert_eq!(
        delta,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 3,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::Delta(" dunia".into()),
        })
    );

    let done = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.done","params":{"thread_id":"t1","seq":4,"client_msg_id":"m-1","text":"halo dunia"}}"#,
    );
    assert!(matches!(
        done,
        Incoming::Event(Event { seq: 4, kind: StreamEvent::Done(ref text), .. }) if text == "halo dunia"
    ));

    let cancelled = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.cancelled","params":{"thread_id":"t1","seq":5,"client_msg_id":"m-1"}}"#,
    );
    assert!(matches!(
        cancelled,
        Incoming::Event(Event {
            seq: 5,
            kind: StreamEvent::Cancelled,
            ..
        })
    ));
}

#[test]
fn event_missing_seq_or_field_is_malformed() {
    let no_seq = parse(
        r#"{"jsonrpc":"2.0","method":"chat.delta","params":{"thread_id":"t1","client_msg_id":"m-1","delta":"x"}}"#,
    );
    assert_eq!(no_seq, Err(ParseError::Malformed("seq")));

    let no_delta = parse(
        r#"{"jsonrpc":"2.0","method":"chat.delta","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1"}}"#,
    );
    assert_eq!(no_delta, Err(ParseError::Malformed("delta")));
}

#[test]
fn parses_resync_required_notification() {
    let frame = parsed(
        r#"{"jsonrpc":"2.0","method":"session.resync_required","params":{"thread_id":"t1","last_seq":21}}"#,
    );
    assert_eq!(
        frame,
        Incoming::ResyncRequired {
            thread_id: "t1".into(),
            last_seq: 21,
        }
    );
}

#[test]
fn connected_notification_is_a_plain_notification() {
    let frame =
        parsed(r#"{"jsonrpc":"2.0","method":"notification","params":{"message":"connected"}}"#);
    assert_eq!(
        frame,
        Incoming::Notification {
            method: "notification".into()
        }
    );
}

#[test]
fn parses_success_and_error_responses() {
    let ok = parsed(r#"{"jsonrpc":"2.0","id":1,"result":{"thread_id":"t1","cancelled":true}}"#);
    assert_eq!(
        ok,
        Incoming::Response {
            id: Some(1),
            outcome: Ok(json!({ "thread_id": "t1", "cancelled": true })),
        }
    );

    let cancelled =
        parsed(r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32800,"message":"request cancelled"}}"#);
    assert_eq!(
        cancelled,
        Incoming::Response {
            id: Some(2),
            outcome: Err(RpcError {
                code: ERR_CANCELLED,
                message: "request cancelled".into(),
            }),
        }
    );
}

#[test]
fn response_with_null_id_keeps_none() {
    let frame =
        parsed(r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"parse error"}}"#);
    assert!(matches!(frame, Incoming::Response { id: None, .. }));
}

#[test]
fn invalid_frames_are_rejected() {
    assert_eq!(parse("bukan json"), Err(ParseError::NotJson));
    assert_eq!(parse("[1,2]"), Err(ParseError::NotObject));
    assert!(parse(r#"{"jsonrpc":"2.0","id":1}"#).is_err());
}

#[test]
fn parses_send_resume_and_cancel_results() {
    let send = parse_send_result(&json!({
        "thread_id": "t1",
        "client_msg_id": "m-1",
        "text": "halo dunia",
        "duplicate": true,
    }))
    .unwrap();
    assert!(send.duplicate);
    assert_eq!(send.text, "halo dunia");

    let resume = parse_resume_result(&json!({
        "thread_id": "t1",
        "last_seq": 21,
        "replayed": 5,
        "resync_required": false,
    }))
    .unwrap();
    assert_eq!(resume.last_seq, 21);
    assert!(!resume.resync_required);

    let cancel = parse_cancel_result(&json!({ "thread_id": "t1", "cancelled": false })).unwrap();
    assert!(!cancel.cancelled);

    assert!(parse_send_result(&json!({ "thread_id": "t1" })).is_none());
}

#[test]
fn reconnect_delay_doubles_caps_and_applies_jitter_range() {
    let base = Duration::from_millis(100);
    let max = Duration::from_secs(5);
    // Tanpa jitter (faktor 0.5): 50 ms, 100 ms, 200 ms, ...
    assert_eq!(
        reconnect_delay(0, base, max, 0.0),
        Duration::from_millis(50)
    );
    assert_eq!(
        reconnect_delay(1, base, max, 0.0),
        Duration::from_millis(100)
    );
    assert_eq!(
        reconnect_delay(2, base, max, 0.0),
        Duration::from_millis(200)
    );
    // Jitter 1.0 memakai penuh nilai eksponensial.
    assert_eq!(
        reconnect_delay(2, base, max, 1.0),
        Duration::from_millis(400)
    );
    // Batas `max` berlaku sebelum jitter.
    assert_eq!(reconnect_delay(20, base, max, 1.0), max);
    // Attempt sangat besar tidak panik dan tetap dibatasi.
    assert_eq!(reconnect_delay(u32::MAX, base, max, 1.0), max);
}

#[test]
fn reconnect_delay_clamps_bad_jitter() {
    let base = Duration::from_millis(100);
    let max = Duration::from_secs(5);
    assert_eq!(
        reconnect_delay(0, base, max, f64::NAN),
        Duration::from_millis(50)
    );
    assert_eq!(
        reconnect_delay(0, base, max, -3.0),
        Duration::from_millis(50)
    );
    assert_eq!(
        reconnect_delay(0, base, max, 7.0),
        Duration::from_millis(100)
    );
}

#[test]
fn tool_events_parse_into_their_own_kinds() {
    let call = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.tool_call","params":{"thread_id":"t1","seq":2,"client_msg_id":"m-1","call_id":"c1","name":"read_file","input":{"path":"a.txt"}}}"#,
    );
    assert_eq!(
        call,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 2,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::ToolCall {
                call_id: "c1".into(),
                name: "read_file".into(),
                input: serde_json::json!({ "path": "a.txt" }),
            },
        })
    );

    let result = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.tool_result","params":{"thread_id":"t1","seq":3,"client_msg_id":"m-1","call_id":"c1","ok":false,"output":"tidak ditemukan"}}"#,
    );
    assert_eq!(
        result,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 3,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::ToolResult {
                call_id: "c1".into(),
                ok: false,
                output: "tidak ditemukan".into(),
            },
        })
    );
}

#[test]
fn reasoning_event_parses_its_text() {
    let reasoning = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.reasoning","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1","text":"pikir"}}"#,
    );
    assert_eq!(
        reasoning,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 1,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::Reasoning {
                text: "pikir".into(),
            },
        })
    );
}

#[test]
fn approval_request_parses_its_fields_and_approve_builds_the_request() {
    let request = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.approval_request","params":{"thread_id":"t1","seq":4,"client_msg_id":"m-1","approval_id":"ap-3","call_id":"c1","name":"write_file","input":{"path":"a.txt","content":"x"},"summary":"Tulis file a.txt (1 byte)"}}"#,
    );
    assert_eq!(
        request,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 4,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::ApprovalRequest {
                approval_id: "ap-3".into(),
                call_id: "c1".into(),
                name: "write_file".into(),
                input: serde_json::json!({ "path": "a.txt", "content": "x" }),
                summary: "Tulis file a.txt (1 byte)".into(),
            },
        })
    );
    let line: serde_json::Value =
        serde_json::from_str(&chat_approve(9, "t1", "ap-3", true)).expect("json");
    assert_eq!(line["method"], "chat.approve");
    assert_eq!(line["params"]["approved"], true);
}

#[test]
fn plan_event_parses_its_items() {
    let plan = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.plan","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1","items":[{"text":"Baca","status":"done"},{"text":"Tulis","status":"in_progress"}]}}"#,
    );
    assert_eq!(
        plan,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 1,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::Plan {
                items: vec![
                    ChecklistItem {
                        text: "Baca".into(),
                        status: "done".into()
                    },
                    ChecklistItem {
                        text: "Tulis".into(),
                        status: "in_progress".into()
                    },
                ],
            },
        })
    );
}

#[test]
fn plan_event_with_a_malformed_item_is_dropped() {
    let result = parse(
        r#"{"jsonrpc":"2.0","method":"chat.plan","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1","items":[{"text":"Baca"}]}}"#,
    );
    assert!(result.is_err());
}

#[test]
fn context_event_parses_input_and_optional_output_tokens() {
    let context = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.context","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1","input_tokens":120,"output_tokens":null}}"#,
    );
    assert_eq!(
        context,
        Incoming::Event(Event {
            thread_id: "t1".into(),
            seq: 1,
            client_msg_id: "m-1".into(),
            kind: StreamEvent::Context(ContextUsage {
                input_tokens: 120,
                output_tokens: None
            }),
        })
    );
}

#[test]
fn sources_and_file_change_events_parse_their_paths() {
    let sources = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.sources","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1","items":["a.txt","sub/b.md"]}}"#,
    );
    assert!(matches!(
        sources,
        Incoming::Event(Event { kind: StreamEvent::Sources { ref items }, .. }) if items == &["a.txt", "sub/b.md"]
    ));
    let changes = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.file_changes","params":{"thread_id":"t1","seq":2,"client_msg_id":"m-1","items":["nota.txt"]}}"#,
    );
    assert!(matches!(
        changes,
        Incoming::Event(Event { kind: StreamEvent::FileChanges { ref items }, .. }) if items == &["nota.txt"]
    ));
}

#[test]
fn checkpoint_event_parses_its_id_and_files() {
    let checkpoint = parsed(
        r#"{"jsonrpc":"2.0","method":"chat.checkpoint","params":{"thread_id":"t1","seq":1,"client_msg_id":"m-1","id":"cp-1","files":[{"path":"a.txt","existed":true},{"path":"baru.txt","existed":false}]}}"#,
    );
    assert!(matches!(
        checkpoint,
        Incoming::Event(Event { kind: StreamEvent::Checkpoint(TurnCheckpoint { ref id, ref files }), .. })
            if id == "cp-1" && files.len() == 2 && !files[1].existed
    ));
}
