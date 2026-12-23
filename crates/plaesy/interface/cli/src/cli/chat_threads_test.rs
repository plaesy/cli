use super::*;

fn store() -> ThreadStore {
    ThreadStore::in_memory().expect("store")
}

#[test]
fn a_user_message_creates_the_thread_with_a_title_and_keeps_order() {
    let db = store();
    db.append("t1", "user", "  Halo, apa kabar?  ", 100)
        .expect("user");
    db.append("t1", "assistant", "Baik.", 101)
        .expect("assistant");
    let messages = db.messages("t1").expect("messages");
    assert_eq!(messages.len(), 2);
    assert_eq!(messages[0].text, "Halo, apa kabar?", "text is trimmed");
    assert_eq!(messages[1].role, "assistant");
    assert_eq!(
        db.title("t1").expect("title"),
        Some("Halo, apa kabar?".to_owned())
    );
}

#[test]
fn title_is_the_first_user_message_only_and_capped() {
    let db = store();
    db.append("t1", "assistant", "Sapaan awal", 1)
        .expect("assistant first");
    assert_eq!(
        db.title("t1").expect("title"),
        None,
        "assistant text never sets the title"
    );
    let long = "a".repeat(TITLE_CHARS + 20);
    db.append("t1", "user", &long, 2).expect("user");
    db.append("t1", "user", "kedua", 3).expect("second user");
    let title = db.title("t1").expect("title").expect("some");
    assert_eq!(title.chars().count(), TITLE_CHARS);
}

#[test]
fn list_orders_by_last_update_and_counts_messages() {
    let db = store();
    db.append("lama", "user", "pertama", 10).expect("lama");
    db.append("baru", "user", "kedua", 20).expect("baru");
    db.append("lama", "assistant", "balas", 30)
        .expect("lama again");
    let list = db.list(10).expect("list");
    assert_eq!(
        list.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        vec!["lama", "baru"]
    );
    assert_eq!(list[0].message_count, 2);
    assert_eq!(list[0].updated_at, 30);
}

#[test]
fn search_matches_message_text_case_insensitively_and_treats_wildcards_literally() {
    let db = store();
    db.append("a", "user", "Cari Jakarta di peta", 1)
        .expect("a");
    db.append("b", "user", "100% benar", 2).expect("b");
    db.append("c", "user", "tidak ada", 3).expect("c");
    let hits = db.search("jakarta", 10).expect("search");
    assert_eq!(
        hits.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        vec!["a"]
    );
    assert_eq!(db.search("100%", 10).expect("percent").len(), 1);
    assert!(
        db.search("%", 10)
            .expect("bare percent")
            .iter()
            .all(|t| t.id == "b"),
        "% is a literal, only b matches"
    );
    assert!(db.search("   ", 10).is_err(), "blank query is rejected");
}

#[test]
fn delete_removes_the_thread_and_its_messages() {
    let db = store();
    db.append("t1", "user", "isi", 1).expect("append");
    assert!(db.delete("t1").expect("delete"));
    assert!(
        !db.delete("t1").expect("delete again"),
        "missing thread reports false"
    );
    assert!(db.messages("t1").expect("messages").is_empty());
    assert!(db.list(10).expect("list").is_empty());
}

#[test]
fn prune_removes_only_threads_older_than_the_cutoff() {
    let db = store();
    db.append("tua", "user", "lama", 100).expect("tua");
    db.append("muda", "user", "baru", 500).expect("muda");
    assert_eq!(db.prune_before(200).expect("prune"), 1);
    let left: Vec<String> = db
        .list(10)
        .expect("list")
        .into_iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(left, vec!["muda".to_owned()]);
}

#[test]
fn invalid_input_is_rejected_before_anything_is_written() {
    let db = store();
    assert!(db.append("", "user", "x", 1).is_err(), "empty thread id");
    assert!(
        db.append(&"x".repeat(129), "user", "x", 1).is_err(),
        "thread id too long"
    );
    assert!(db.append("t1", "system", "x", 1).is_err(), "unknown role");
    assert!(db.append("t1", "user", "   ", 1).is_err(), "blank message");
    assert!(
        db.append("t1", "user", &"x".repeat(MAX_MESSAGE_CHARS + 1), 1)
            .is_err(),
        "message too long"
    );
    assert!(db.list(10).expect("list").is_empty(), "nothing was written");
}

#[test]
fn a_thread_survives_reopening_the_database_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("nested").join("chat_threads.sqlite");
    {
        let db = ThreadStore::open(&path).expect("open");
        db.append("t1", "user", "tetap ada", 7).expect("append");
    }
    let db = ThreadStore::open(&path).expect("reopen");
    assert_eq!(db.messages("t1").expect("messages")[0].text, "tetap ada");
}

#[test]
fn structured_events_survive_reopening_and_delete_with_the_thread() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("chat_threads.sqlite");
    {
        let db = ThreadStore::open(&path).expect("open");
        db.append("t1", "user", "tool call", 1).expect("message");
        db.append_event("t1", r#"{"jsonrpc":"2.0","method":"chat.tool_call"}"#)
            .expect("event");
    }
    let db = ThreadStore::open(&path).expect("reopen");
    assert_eq!(db.events("t1").expect("events").len(), 1);
    assert!(db.delete("t1").expect("delete"));
    assert!(db.events("t1").expect("deleted events").is_empty());
}

#[test]
fn list_limit_is_clamped() {
    let db = store();
    for i in 0..5 {
        db.append(&format!("t{i}"), "user", "x", i).expect("append");
    }
    assert_eq!(db.list(0).expect("zero clamps to one").len(), 1);
    assert_eq!(db.list(3).expect("three").len(), 3);
}
