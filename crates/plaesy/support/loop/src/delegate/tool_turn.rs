//! Tool-calling turns: what an agent loop sends to a provider and reads back.
//!
//! A turn is a list of blocks. The model answers with text and tool calls. The loop runs each
//! tool and answers with tool results, then asks again until the model stops calling tools. The
//! wire shape is provider-specific, so each provider converts these types itself.

use serde_json::{json, Value};

/// A tool the model may call. `input_schema` is a JSON Schema object.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub input_schema: Value,
    /// A tool that changes state must be approved by the user before it runs.
    pub requires_approval: bool,
}

/// One piece of a turn.
#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Text(String),
    /// A call the model made. `id` ties the result back to it.
    ToolUse {
        id: String,
        name: String,
        input: Value,
    },
    /// The answer to a call, sent by the loop on a user turn.
    ToolResult {
        tool_use_id: String,
        content: String,
        is_error: bool,
    },
    /// The model's reasoning. `signature` must go back unchanged on the next call.
    Thinking {
        text: String,
        signature: String,
    },
}

/// One message in a tool conversation. `role` is `user`, `assistant`, or `system`.
/// `system` messages are sent as instructions, not as turns.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnMessage {
    pub role: &'static str,
    pub blocks: Vec<Block>,
}

impl TurnMessage {
    #[must_use]
    pub fn user_text(text: impl Into<String>) -> Self {
        Self {
            role: "user",
            blocks: vec![Block::Text(text.into())],
        }
    }

    #[must_use]
    pub fn system(text: impl Into<String>) -> Self {
        Self {
            role: "system",
            blocks: vec![Block::Text(text.into())],
        }
    }
}

/// What the model returned for one call.
#[derive(Debug, Clone, PartialEq)]
pub struct TurnReply {
    pub blocks: Vec<Block>,
    /// Provider stop reason, for example `end_turn` or `tool_use`.
    pub stop_reason: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

impl TurnReply {
    /// The tool calls in this reply, in order.
    #[must_use]
    pub fn tool_calls(&self) -> Vec<&Block> {
        self.blocks
            .iter()
            .filter(|block| matches!(block, Block::ToolUse { .. }))
            .collect()
    }

    /// The text in this reply, joined.
    #[must_use]
    pub fn text(&self) -> String {
        self.blocks
            .iter()
            .filter_map(|block| match block {
                Block::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
    }
}

/// The Messages API body for a tool turn. System messages go to the top-level `system` field.
/// `tools` is omitted when empty, because the API rejects an empty list.
#[must_use]
pub fn anthropic_turn_body(
    model: &str,
    max_tokens: u32,
    messages: &[TurnMessage],
    tools: &[ToolSpec],
    thinking_budget: Option<u32>,
) -> Value {
    let system: Vec<String> = messages
        .iter()
        .filter(|message| message.role == "system")
        .flat_map(|message| message.blocks.iter().filter_map(text_of))
        .collect();
    let turns: Vec<Value> = messages
        .iter()
        .filter(|message| message.role != "system")
        .map(|message| {
            json!({
                "role": message.role,
                "content": message.blocks.iter().map(anthropic_block).collect::<Vec<_>>(),
            })
        })
        .collect();
    // Extended thinking needs `max_tokens` above the budget; the answer gets room on top of it.
    let max_tokens = match thinking_budget {
        Some(budget) => max_tokens.max(budget.saturating_add(1024)),
        None => max_tokens,
    };
    let mut body = json!({
        "model": model,
        "max_tokens": max_tokens,
        "messages": turns,
    });
    if let Some(budget) = thinking_budget {
        body["thinking"] = json!({ "type": "enabled", "budget_tokens": budget });
    }
    if !system.is_empty() {
        body["system"] = json!(system.join("\n\n"));
    }
    if !tools.is_empty() {
        body["tools"] = json!(tools
            .iter()
            .map(|tool| json!({
                "name": tool.name,
                "description": tool.description,
                "input_schema": tool.input_schema,
            }))
            .collect::<Vec<_>>());
    }
    body
}

/// Parses a Messages API reply. Blocks other than text and `tool_use` (such as thinking) are
/// skipped for now.
#[must_use]
pub fn anthropic_turn_reply(reply: &Value) -> TurnReply {
    let blocks = reply["content"]
        .as_array()
        .map(|parts| parts.iter().filter_map(parse_anthropic_block).collect())
        .unwrap_or_default();
    TurnReply {
        blocks,
        stop_reason: reply["stop_reason"]
            .as_str()
            .unwrap_or("end_turn")
            .to_owned(),
        input_tokens: reply["usage"]["input_tokens"].as_u64(),
        output_tokens: reply["usage"]["output_tokens"].as_u64(),
    }
}

fn text_of(block: &Block) -> Option<String> {
    match block {
        Block::Text(text) => Some(text.clone()),
        _ => None,
    }
}

fn anthropic_block(block: &Block) -> Value {
    match block {
        Block::Text(text) => json!({ "type": "text", "text": text }),
        Block::ToolUse { id, name, input } => {
            json!({ "type": "tool_use", "id": id, "name": name, "input": input })
        }
        Block::ToolResult {
            tool_use_id,
            content,
            is_error,
        } => json!({
            "type": "tool_result",
            "tool_use_id": tool_use_id,
            "content": content,
            "is_error": is_error,
        }),
        Block::Thinking { text, signature } => {
            json!({ "type": "thinking", "thinking": text, "signature": signature })
        }
    }
}

fn parse_anthropic_block(part: &Value) -> Option<Block> {
    match part["type"].as_str()? {
        "text" => Some(Block::Text(
            part["text"].as_str().unwrap_or_default().to_owned(),
        )),
        "thinking" => Some(Block::Thinking {
            text: part["thinking"].as_str().unwrap_or_default().to_owned(),
            signature: part["signature"].as_str().unwrap_or_default().to_owned(),
        }),
        "tool_use" => Some(Block::ToolUse {
            id: part["id"].as_str().unwrap_or_default().to_owned(),
            name: part["name"].as_str().unwrap_or_default().to_owned(),
            input: part.get("input").cloned().unwrap_or_else(|| json!({})),
        }),
        _ => None,
    }
}

#[cfg(test)]
#[path = "tool_turn_test.rs"]
mod tool_turn_test;
