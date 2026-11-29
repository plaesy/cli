//! State messaging: reducer dan store untuk pesan.

use super::model::MessageView;
use std::collections::BTreeMap;

/// Penyimpanan percakapan dalam memori sesi.
#[derive(Debug, Clone, Default)]
pub struct MessageStore {
    conversations: BTreeMap<String, Vec<MessageView>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    ConversationNotFound(String),
    MessageNotFound(String),
}

impl MessageStore {
    /// Buat penyimpanan kosong.
    #[must_use]
    pub fn new() -> Self {
        Self {
            conversations: BTreeMap::new(),
        }
    }

    /// Tambah percakapan kosong.
    pub fn create_conversation(&mut self, id: String) {
        self.conversations.insert(id, Vec::new());
    }

    /// Tambah pesan ke percakapan.
    pub fn add_message(
        &mut self,
        conversation_id: &str,
        message: MessageView,
    ) -> Result<(), StoreError> {
        match self.conversations.get_mut(conversation_id) {
            Some(messages) => {
                messages.push(message);
                Ok(())
            }
            None => Err(StoreError::ConversationNotFound(conversation_id.to_owned())),
        }
    }

    /// Ambil semua pesan dari percakapan.
    pub fn get_messages(&self, conversation_id: &str) -> Result<Vec<MessageView>, StoreError> {
        match self.conversations.get(conversation_id) {
            Some(messages) => Ok(messages.clone()),
            None => Err(StoreError::ConversationNotFound(conversation_id.to_owned())),
        }
    }

    /// Daftar semua ID percakapan.
    pub fn conversation_ids(&self) -> Vec<String> {
        self.conversations.keys().cloned().collect()
    }

    /// Hitung pesan dalam percakapan.
    pub fn message_count(&self, conversation_id: &str) -> Result<usize, StoreError> {
        match self.conversations.get(conversation_id) {
            Some(messages) => Ok(messages.len()),
            None => Err(StoreError::ConversationNotFound(conversation_id.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(id: &str, author: &str, text: &str) -> MessageView {
        MessageView {
            id: id.to_owned(),
            author: author.to_owned(),
            text: text.to_owned(),
            timestamp: "2026-11-30T00:00:00Z".to_owned(),
            metadata: None,
        }
    }

    #[test]
    fn store_accepts_messages_in_created_conversation() {
        let mut store = MessageStore::new();
        store.create_conversation("c1".to_owned());
        let result = store.add_message("c1", msg("m1", "alice", "hello"));
        assert!(result.is_ok());
    }

    #[test]
    fn store_rejects_message_for_unknown_conversation() {
        let mut store = MessageStore::new();
        let result = store.add_message("c1", msg("m1", "alice", "hello"));
        assert!(matches!(
            result,
            Err(StoreError::ConversationNotFound(ref id)) if id == "c1"
        ));
    }

    #[test]
    fn store_retrieves_messages() {
        let mut store = MessageStore::new();
        store.create_conversation("c1".to_owned());
        store
            .add_message("c1", msg("m1", "alice", "hello"))
            .unwrap();
        store.add_message("c1", msg("m2", "bob", "hi")).unwrap();

        let messages = store.get_messages("c1").unwrap();
        assert_eq!(messages.len(), 2);
    }

    #[test]
    fn store_counts_messages() {
        let mut store = MessageStore::new();
        store.create_conversation("c1".to_owned());
        store
            .add_message("c1", msg("m1", "alice", "hello"))
            .unwrap();
        store.add_message("c1", msg("m2", "bob", "hi")).unwrap();

        assert_eq!(store.message_count("c1").unwrap(), 2);
    }

    #[test]
    fn store_lists_conversation_ids() {
        let mut store = MessageStore::new();
        store.create_conversation("c1".to_owned());
        store.create_conversation("c2".to_owned());

        let ids = store.conversation_ids();
        assert_eq!(ids, vec!["c1", "c2"]);
    }
}
