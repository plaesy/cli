//! Model view messaging: percakapan, pesan, peserta.

use serde_json::Value;

/// Satu pesan dalam percakapan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageView {
    pub id: String,
    pub author: String,
    pub text: String,
    pub timestamp: String,
    pub metadata: Option<Value>,
}

/// Percakapan (thread) yang berisi pesan-pesan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationView {
    pub id: String,
    pub title: String,
    pub participants: Vec<String>,
    pub messages: Vec<MessageView>,
    pub created_at: String,
    pub updated_at: String,
}

/// Masalah validasi ringan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LocalIssue {
    EmptyId,
    DuplicateMessageId(String),
    EmptyMessageText,
    UnknownAuthor(String),
}

/// Validasi ringan atas percakapan.
#[must_use]
pub fn validate(conversation: &ConversationView) -> Vec<LocalIssue> {
    let mut issues = Vec::new();

    if conversation.id.is_empty() {
        issues.push(LocalIssue::EmptyId);
    }

    let mut message_ids = std::collections::BTreeSet::new();
    for message in &conversation.messages {
        if !message_ids.insert(message.id.as_str()) {
            issues.push(LocalIssue::DuplicateMessageId(message.id.clone()));
        }

        if message.text.is_empty() {
            issues.push(LocalIssue::EmptyMessageText);
        }

        if message.author.is_empty() {
            issues.push(LocalIssue::UnknownAuthor(message.id.clone()));
        }
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(id: &str, author: &str, text: &str) -> MessageView {
        MessageView {
            id: id.to_owned(),
            author: author.to_owned(),
            text: text.to_owned(),
            timestamp: "2026-11-30T00:00:00Z".to_owned(),
            metadata: None,
        }
    }

    fn conversation(id: &str) -> ConversationView {
        ConversationView {
            id: id.to_owned(),
            title: "Test".to_owned(),
            participants: vec!["alice".to_owned(), "bob".to_owned()],
            messages: Vec::new(),
            created_at: "2026-11-30T00:00:00Z".to_owned(),
            updated_at: "2026-11-30T00:00:00Z".to_owned(),
        }
    }

    #[test]
    fn validate_accepts_conversation_with_messages() {
        let mut conv = conversation("c1");
        conv.messages = vec![
            message("m1", "alice", "hello"),
            message("m2", "bob", "hi there"),
        ];
        let issues = validate(&conv);
        assert!(issues.is_empty());
    }

    #[test]
    fn validate_reports_empty_id() {
        let mut conv = conversation("");
        conv.messages = vec![message("m1", "alice", "hello")];
        let issues = validate(&conv);
        assert!(issues.contains(&LocalIssue::EmptyId));
    }

    #[test]
    fn validate_reports_duplicate_message_ids() {
        let mut conv = conversation("c1");
        conv.messages = vec![message("m1", "alice", "hello"), message("m1", "bob", "hi")];
        let issues = validate(&conv);
        assert!(issues.contains(&LocalIssue::DuplicateMessageId("m1".to_owned())));
    }

    #[test]
    fn validate_reports_empty_message_text() {
        let mut conv = conversation("c1");
        conv.messages = vec![message("m1", "alice", "")];
        let issues = validate(&conv);
        assert!(issues.contains(&LocalIssue::EmptyMessageText));
    }

    #[test]
    fn validate_reports_unknown_author() {
        let mut conv = conversation("c1");
        let mut msg = message("m1", "", "hello");
        msg.author = String::new();
        conv.messages = vec![msg];
        let issues = validate(&conv);
        assert!(issues
            .iter()
            .any(|i| matches!(i, LocalIssue::UnknownAuthor(_))));
    }
}
