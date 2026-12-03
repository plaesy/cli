use super::*;

#[test]
fn envelope_round_trips_and_plain_text_is_depth_zero() {
    let body = encode(2, "halo");
    assert_eq!(
        decode(&body),
        Envelope {
            depth: 2,
            text: "halo".to_owned()
        }
    );
    assert_eq!(
        decode("bukan json"),
        Envelope {
            depth: 0,
            text: "bukan json".to_owned()
        }
    );
}

#[test]
fn outgoing_text_and_depth_are_capped() {
    assert!(check_outgoing("halo", 1).is_ok());
    assert!(check_outgoing("   ", 1).is_err(), "empty text is refused");
    assert!(
        check_outgoing(&"x".repeat(MAX_TEXT + 1), 1).is_err(),
        "over the size cap"
    );
    assert!(check_outgoing("halo", MAX_DEPTH).is_ok());
    assert!(
        check_outgoing("halo", MAX_DEPTH + 1).is_err(),
        "past the depth cap"
    );
}

#[test]
fn id_is_stable_for_the_same_send_and_differs_otherwise() {
    let a = new_id("chat-a", "chat-b", "halo", 1);
    assert_eq!(
        a,
        new_id("chat-a", "chat-b", "halo", 1),
        "same input, same id (idempotent retry)"
    );
    assert_ne!(a, new_id("chat-a", "chat-b", "halo", 2));
    assert!(a.starts_with("a2a-") && a.len() == "a2a-".len() + 16);
}

#[test]
fn relay_arguments_match_the_relay_commands() {
    assert_eq!(
        send_args("chat-a", "chat-b", "a2a-1", "{}"),
        ["send", "--id", "a2a-1", "--from", "chat-a", "--to", "chat-b", "{}"]
    );
    assert_eq!(inbox_args("chat-b"), ["inbox", "--agent", "chat-b"]);
    assert_eq!(
        ack_args("a2a-1", "chat-b"),
        ["ack", "--id", "a2a-1", "--agent", "chat-b"]
    );
}

#[test]
fn inbox_json_parses_and_renders_with_depth() {
    let raw = r#"[{"id":"a2a-1","sender":"chat-a","recipient":"chat-b","body":"{\"depth\":1,\"text\":\"halo\"}","status":"menunggu"}]"#;
    let items = parse_inbox(raw).expect("valid");
    assert_eq!(items[0].sender, "chat-a");
    assert_eq!(render_incoming(&items), "a2a-1 from chat-a (depth 1): halo");
    assert!(parse_inbox("bukan json").is_err());
    assert_eq!(render_incoming(&[]), "no messages");
}

#[test]
fn gap_bug_gateway_001_control_characters_in_id_sender_and_body_are_escaped() {
    let items = vec![Incoming {
        id: "a2a-\u{1b}[2J".to_owned(),
        sender: "chat-\rFAKE".to_owned(),
        body: encode(1, "\u{1b}]52;c;aGVsbG8=\u{7}"),
    }];
    let out = render_incoming(&items);
    assert!(
        !out.chars()
            .any(|c| c.is_control() && c != '\n' && c != '\t'),
        "{out:?}"
    );
    assert_eq!(
        out,
        "a2a-\\u{1b}[2J from chat-\\u{d}FAKE (depth 1): \\u{1b}]52;c;aGVsbG8=\\u{7}"
    );
}

fn incoming_from_chat_a(id: &str) -> Incoming {
    Incoming {
        id: id.to_owned(),
        sender: "chat-a".to_owned(),
        body: encode(0, "halo"),
    }
}

#[test]
fn gap_ux_gateway_002_messages_waiting_at_start_are_not_marked_as_new() {
    let mut poll = Poll::default();
    let waiting = vec![incoming_from_chat_a("a2a-1"), incoming_from_chat_a("a2a-2")];
    let first = poll
        .accept(waiting.clone())
        .expect("waiting messages are shown");
    assert!(first.starts_with("[pesan sebelumnya]\n"), "{first}");
    assert_eq!(poll.accept(waiting), None, "shown once, not again");
    let later = poll
        .accept(vec![
            incoming_from_chat_a("a2a-1"),
            incoming_from_chat_a("a2a-3"),
        ])
        .expect("the new message is shown");
    assert!(later.starts_with("[pesan baru]\n"), "{later}");
    assert!(
        later.contains("a2a-3 from") && !later.contains("a2a-1 from"),
        "{later}"
    );
}

#[test]
fn gap_bug_gateway_003_relay_error_is_reported_not_swallowed() {
    let mut poll = Poll::default();
    let mut shown: Vec<String> = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    poll.handle(
        Err("file is not a database".to_owned()),
        &mut |text: &str| {
            shown.push(text.to_owned());
            Ok(())
        },
        &mut |problem: &str| reported.push(problem.to_owned()),
    )
    .expect("no write error");
    assert!(shown.is_empty(), "{shown:?}");
    assert!(
        reported
            .iter()
            .any(|p| p.contains("file is not a database")),
        "{reported:?}"
    );
}

#[test]
fn gap_ux_gateway_001_failed_polling_and_recovery_are_each_reported_once() {
    let mut poll = Poll::default();
    let mut shown: Vec<String> = Vec::new();
    let mut reported: Vec<String> = Vec::new();
    {
        let mut show = |text: &str| -> io::Result<()> {
            shown.push(text.to_owned());
            Ok(())
        };
        let mut report = |problem: &str| reported.push(problem.to_owned());
        let locked = || Err("database is locked".to_owned());
        poll.handle(locked(), &mut show, &mut report)
            .expect("no write error");
        poll.handle(locked(), &mut show, &mut report)
            .expect("no write error");
        poll.handle(
            Ok(vec![incoming_from_chat_a("a2a-9")]),
            &mut show,
            &mut report,
        )
        .expect("no write error");
    }
    assert_eq!(reported.len(), 2, "{reported:?}");
    assert!(reported[0].contains("database is locked"), "{reported:?}");
    assert!(reported[1].contains("readable again"), "{reported:?}");
    assert_eq!(
        shown.len(),
        1,
        "the message that arrives after recovery is shown"
    );
}
