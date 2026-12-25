use super::*;

fn read_file_tool() -> ToolSpec {
    ToolSpec {
        name: "read_file".to_owned(),
        description: "Read a text file".to_owned(),
        input_schema: json!({
            "type": "object",
            "properties": { "path": { "type": "string" } },
            "required": ["path"]
        }),
        requires_approval: false,
    }
}

#[test]
fn body_moves_system_text_to_top_level_and_keeps_turns() {
    let messages = vec![
        TurnMessage::system("be brief"),
        TurnMessage::user_text("read a.txt"),
    ];
    let body = anthropic_turn_body("m", 256, &messages, &[read_file_tool()], None);
    assert_eq!(body["system"], "be brief");
    assert_eq!(body["messages"].as_array().map(Vec::len), Some(1));
    assert_eq!(body["messages"][0]["role"], "user");
    assert_eq!(body["messages"][0]["content"][0]["text"], "read a.txt");
    assert_eq!(body["tools"][0]["name"], "read_file");
    assert_eq!(body["tools"][0]["input_schema"]["required"][0], "path");
}

#[test]
fn body_omits_tools_when_there_are_none() {
    let body = anthropic_turn_body("m", 256, &[TurnMessage::user_text("hi")], &[], None);
    assert!(body.get("tools").is_none(), "{body}");
    assert!(body.get("system").is_none(), "{body}");
}

#[test]
fn tool_results_and_calls_round_trip_as_their_wire_shapes() {
    let messages = vec![
        TurnMessage {
            role: "assistant",
            blocks: vec![Block::ToolUse {
                id: "toolu_1".to_owned(),
                name: "read_file".to_owned(),
                input: json!({ "path": "a.txt" }),
            }],
        },
        TurnMessage {
            role: "user",
            blocks: vec![Block::ToolResult {
                tool_use_id: "toolu_1".to_owned(),
                content: "hello".to_owned(),
                is_error: false,
            }],
        },
    ];
    let body = anthropic_turn_body("m", 256, &messages, &[], None);
    assert_eq!(body["messages"][0]["content"][0]["type"], "tool_use");
    assert_eq!(body["messages"][0]["content"][0]["input"]["path"], "a.txt");
    assert_eq!(body["messages"][1]["content"][0]["type"], "tool_result");
    assert_eq!(body["messages"][1]["content"][0]["tool_use_id"], "toolu_1");
    assert_eq!(body["messages"][1]["content"][0]["is_error"], false);
}

#[test]
fn reply_with_a_tool_call_parses_blocks_stop_reason_and_usage() {
    let reply = json!({
        "content": [
            { "type": "text", "text": "Let me read it." },
            { "type": "tool_use", "id": "toolu_9", "name": "read_file", "input": { "path": "b.txt" } }
        ],
        "stop_reason": "tool_use",
        "usage": { "input_tokens": 12, "output_tokens": 7 }
    });
    let parsed = anthropic_turn_reply(&reply);
    assert_eq!(parsed.stop_reason, "tool_use");
    assert_eq!(parsed.text(), "Let me read it.");
    assert_eq!(parsed.tool_calls().len(), 1);
    assert_eq!(
        parsed.tool_calls()[0],
        &Block::ToolUse {
            id: "toolu_9".to_owned(),
            name: "read_file".to_owned(),
            input: json!({ "path": "b.txt" }),
        }
    );
    assert_eq!(parsed.input_tokens, Some(12));
    assert_eq!(parsed.output_tokens, Some(7));
}

#[test]
fn reply_skips_unknown_blocks_and_defaults_missing_fields() {
    let reply = json!({
        "content": [
            { "type": "redacted_thinking", "data": "opaque" },
            { "type": "tool_use", "id": "t", "name": "list_dir" }
        ]
    });
    let parsed = anthropic_turn_reply(&reply);
    assert_eq!(parsed.stop_reason, "end_turn");
    assert_eq!(parsed.blocks.len(), 1);
    assert_eq!(
        parsed.blocks[0],
        Block::ToolUse {
            id: "t".to_owned(),
            name: "list_dir".to_owned(),
            input: json!({}),
        }
    );
    assert_eq!(parsed.input_tokens, None);
}

/// Serves one canned Messages reply on loopback and hands back the request body it received.
fn serve_once(reply: &'static str) -> (String, std::thread::JoinHandle<String>) {
    use std::io::{Read as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let addr = listener.local_addr().expect("address");
    let handle = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut request = Vec::new();
        let mut chunk = [0u8; 1024];
        let body_start = loop {
            if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n") {
                break at + 4;
            }
            let n = stream.read(&mut chunk).expect("read headers");
            assert!(n > 0, "client closed early");
            request.extend_from_slice(&chunk[..n]);
        };
        let head = String::from_utf8_lossy(&request[..body_start]).to_ascii_lowercase();
        let length: usize = head
            .lines()
            .find_map(|line| line.strip_prefix("content-length:"))
            .and_then(|value| value.trim().parse().ok())
            .unwrap_or(0);
        while request.len() < body_start + length {
            let n = stream.read(&mut chunk).expect("read body");
            assert!(n > 0, "client closed before the body ended");
            request.extend_from_slice(&chunk[..n]);
        }
        let sent = String::from_utf8_lossy(&request[body_start..]).into_owned();
        let response = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}",
            reply.len()
        );
        stream.write_all(response.as_bytes()).expect("write");
        sent
    });
    (format!("http://{addr}"), handle)
}

#[test]
fn anthropic_complete_turn_sends_tools_and_returns_the_tool_call() {
    use crate::delegate::providers::{build, Getenv};
    use plaesy_common::config::delegate::DelegateProviderConfig;
    use std::sync::Arc;

    const REPLY: &str = r#"{"content":[{"type":"tool_use","id":"toolu_7","name":"read_file","input":{"path":"a.txt"}}],"stop_reason":"tool_use","usage":{"input_tokens":4,"output_tokens":2}}"#;
    let (endpoint, server) = serve_once(REPLY);
    let entry = DelegateProviderConfig {
        name: "claude".to_owned(),
        kind: "anthropic".to_owned(),
        enabled: true,
        model: "claude-uji".to_owned(),
        endpoint,
        api_key_env: "TEST_ANTHROPIC_KEY".to_owned(),
        ..Default::default()
    };
    let getenv: Getenv =
        Arc::new(|name: &str| (name == "TEST_ANTHROPIC_KEY").then(|| "sk-test-dummy".to_owned()));
    let provider = build(&entry, getenv).expect("provider");
    let request = crate::delegate::Request {
        prompt: String::new(),
        max_output_tokens: 256,
        timeout: std::time::Duration::from_secs(10),
        dir: String::new(),
    };
    let messages = vec![
        TurnMessage::system("be brief"),
        TurnMessage::user_text("read a.txt"),
    ];
    let reply = provider
        .complete_turn(&messages, &[read_file_tool()], &request, None)
        .expect("turn");

    assert_eq!(reply.stop_reason, "tool_use");
    assert_eq!(reply.tool_calls().len(), 1);
    assert_eq!(reply.input_tokens, Some(4));

    let sent: Value = serde_json::from_str(&server.join().expect("server")).expect("json");
    assert_eq!(sent["model"], "claude-uji");
    assert_eq!(sent["system"], "be brief");
    assert_eq!(sent["tools"][0]["name"], "read_file");
    assert_eq!(sent["messages"][0]["content"][0]["text"], "read a.txt");
}

#[test]
fn providers_without_tool_support_refuse_with_a_terminal_error() {
    use crate::delegate::providers::{build, Getenv};
    use plaesy_common::config::delegate::DelegateProviderConfig;
    use std::sync::Arc;

    let entry = DelegateProviderConfig {
        name: "ollama".to_owned(),
        kind: "ollama".to_owned(),
        enabled: true,
        model: "llama".to_owned(),
        endpoint: "http://127.0.0.1:1".to_owned(),
        ..Default::default()
    };
    let getenv: Getenv = Arc::new(|_: &str| None);
    let provider = build(&entry, getenv).expect("provider");
    let request = crate::delegate::Request {
        prompt: String::new(),
        max_output_tokens: 16,
        timeout: std::time::Duration::from_secs(1),
        dir: String::new(),
    };
    let error = provider
        .complete_turn(&[TurnMessage::user_text("hi")], &[], &request, None)
        .expect_err("ollama has no tool support yet");
    assert!(
        error.to_string().contains("does not support tool calls"),
        "{error}"
    );
}

#[test]
fn thinking_keeps_its_signature_on_the_way_back() {
    let reply = json!({
        "content": [
            { "type": "thinking", "thinking": "perlu baca file", "signature": "sig-1" },
            { "type": "tool_use", "id": "t9", "name": "read_file", "input": { "path": "a" } }
        ],
        "stop_reason": "tool_use"
    });
    let parsed = anthropic_turn_reply(&reply);
    assert_eq!(
        parsed.blocks[0],
        Block::Thinking {
            text: "perlu baca file".to_owned(),
            signature: "sig-1".to_owned(),
        }
    );
    assert_eq!(parsed.text(), "");

    let body = anthropic_turn_body(
        "m",
        256,
        &[TurnMessage {
            role: "assistant",
            blocks: parsed.blocks,
        }],
        &[],
        None,
    );
    assert_eq!(body["messages"][0]["content"][0]["type"], "thinking");
    assert_eq!(body["messages"][0]["content"][0]["signature"], "sig-1");
}

#[test]
fn thinking_budget_adds_the_thinking_field_and_leaves_room_for_the_answer() {
    let body = anthropic_turn_body("m", 256, &[TurnMessage::user_text("hi")], &[], Some(2048));
    assert_eq!(body["thinking"]["type"], "enabled");
    assert_eq!(body["thinking"]["budget_tokens"], 2048);
    assert!(body["max_tokens"].as_u64().unwrap_or(0) > 2048, "{body}");

    let plain = anthropic_turn_body("m", 256, &[TurnMessage::user_text("hi")], &[], None);
    assert!(plain.get("thinking").is_none(), "{plain}");
    assert_eq!(plain["max_tokens"], 256);
}

#[test]
fn anthropic_complete_turn_sends_the_thinking_budget_over_http() {
    use crate::delegate::providers::{build, Getenv};
    use plaesy_common::config::delegate::DelegateProviderConfig;
    use std::sync::Arc;

    const REPLY: &str = r#"{"content":[{"type":"text","text":"ok"}],"stop_reason":"end_turn"}"#;
    let (endpoint, server) = serve_once(REPLY);
    let entry = DelegateProviderConfig {
        name: "claude".to_owned(),
        kind: "anthropic".to_owned(),
        enabled: true,
        model: "claude-uji".to_owned(),
        endpoint,
        api_key_env: "TEST_ANTHROPIC_KEY".to_owned(),
        ..Default::default()
    };
    let getenv: Getenv =
        Arc::new(|name: &str| (name == "TEST_ANTHROPIC_KEY").then(|| "sk-test-dummy".to_owned()));
    let provider = build(&entry, getenv).expect("provider");
    let request = crate::delegate::Request {
        prompt: String::new(),
        max_output_tokens: 256,
        timeout: std::time::Duration::from_secs(10),
        dir: String::new(),
    };
    provider
        .complete_turn(&[TurnMessage::user_text("hi")], &[], &request, Some(2048))
        .expect("turn");

    let sent: Value = serde_json::from_str(&server.join().expect("server")).expect("json");
    assert_eq!(sent["thinking"]["budget_tokens"], 2048);
    assert!(sent["max_tokens"].as_u64().unwrap_or(0) > 2048);
}
