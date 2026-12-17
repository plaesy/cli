use super::{DocumentStore, SessionStore, StoreError};
use serde_json::{json, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;

#[derive(Default)]
struct MemoryStore {
    docs: RefCell<BTreeMap<(String, String), Value>>,
}

impl DocumentStore for MemoryStore {
    fn put(&self, kind: &str, id: &str, document: &Value) -> Result<(), StoreError> {
        super::check_key("kind", kind)?;
        super::check_key("id", id)?;
        self.docs
            .borrow_mut()
            .insert((kind.to_owned(), id.to_owned()), document.clone());
        Ok(())
    }

    fn get(&self, kind: &str, id: &str) -> Result<Option<Value>, StoreError> {
        super::check_key("kind", kind)?;
        super::check_key("id", id)?;
        Ok(self
            .docs
            .borrow()
            .get(&(kind.to_owned(), id.to_owned()))
            .cloned())
    }

    fn list(&self, kind: &str) -> Result<Vec<String>, StoreError> {
        super::check_key("kind", kind)?;
        Ok(self
            .docs
            .borrow()
            .keys()
            .filter(|(stored_kind, _)| stored_kind == kind)
            .map(|(_, id)| id.clone())
            .collect())
    }

    fn delete(&self, kind: &str, id: &str) -> Result<bool, StoreError> {
        super::check_key("kind", kind)?;
        super::check_key("id", id)?;
        Ok(self
            .docs
            .borrow_mut()
            .remove(&(kind.to_owned(), id.to_owned()))
            .is_some())
    }
}

#[test]
fn session_store_facade_preserves_canonical_document_operations() {
    let canonical = MemoryStore::default();
    let facade = SessionStore::new(&canonical);
    let document = json!({ "id": "doc-1", "value": 7 });

    facade.put("flow-ir/1", "doc-2", &document).unwrap();
    facade.put("flow-ir/1", "doc-1", &document).unwrap();
    assert_eq!(facade.get("flow-ir/1", "doc-1").unwrap(), Some(document));
    assert_eq!(facade.list("flow-ir/1").unwrap(), ["doc-1", "doc-2"]);
    assert!(facade.delete("flow-ir/1", "doc-1").unwrap());
    assert!(!facade.delete("flow-ir/1", "doc-1").unwrap());
}

#[test]
fn session_store_facade_preserves_canonical_key_errors() {
    let canonical = MemoryStore::default();
    let facade = SessionStore::new(&canonical);
    let error = facade.get("", "doc-1").unwrap_err();
    assert!(matches!(error, StoreError::InvalidKey(_)));
}
