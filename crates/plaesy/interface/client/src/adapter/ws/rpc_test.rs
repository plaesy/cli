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
