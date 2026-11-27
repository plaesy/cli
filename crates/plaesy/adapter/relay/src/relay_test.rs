//! Unit tests for `tests` split out of `relay.rs`.
//! Kept as a separate file so they are easy to find; included via `#[path]`.

use super::*;
use tempfile::tempdir;

#[test]
fn idempotent_send_and_explicit_ack_preserve_queue_semantics() {
    let mut store = MessageStore::in_memory().unwrap();
    let first = store.send("m-1", "agent-a", "agent-b", "hello").unwrap();
    assert_eq!(
        store.send("m-1", "agent-a", "agent-b", "hello").unwrap(),
        first
    );
    assert!(matches!(
        store.send("m-1", "agent-a", "agent-b", "changed"),
        Err(MessageError::IdempotencyConflict)
    ));
    assert_eq!(store.inbox("agent-b", 10).unwrap().len(), 1);
    assert!(!store.acknowledge("m-1", "agent-a").unwrap());
    assert!(store.acknowledge("m-1", "agent-b").unwrap());
    assert!(!store.acknowledge("m-1", "agent-b").unwrap());
    assert!(store.inbox("agent-b", 10).unwrap().is_empty());
}

#[test]
fn opening_legacy_schema_adds_lease_columns_and_preserves_pending_messages() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("legacy.sqlite");
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(
            "CREATE TABLE relay_messages (
               id TEXT PRIMARY KEY, sender TEXT NOT NULL, recipient TEXT NOT NULL,
               body TEXT NOT NULL, created_at TEXT NOT NULL, acknowledged_at TEXT,
               UNIQUE(sender, id)
             );
             INSERT INTO relay_messages(id,sender,recipient,body,created_at)
             VALUES ('legacy-1','a','b','preserve me','2026-01-01T00:00:00Z');",
        )
        .unwrap();
    drop(connection);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let mut store = MessageStore::open(&path).unwrap();
    let inbox = store.inbox("b", 10).unwrap();
    assert_eq!(inbox.len(), 1);
    assert_eq!(inbox[0].body, "preserve me");
    let claimed = store.claim_next("b", 60).unwrap().unwrap();
    assert_eq!(claimed.id, "legacy-1");
    assert!(claimed.lease_owner.is_some());
}

#[test]
fn claim_excludes_other_consumers_and_ack_requires_current_token() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("lease-1", "a", "b", "payload").unwrap();
    let first = store.claim_next("b", 60).unwrap().unwrap();
    let first_token = first.lease_owner.clone().unwrap();
    assert!(first.lease_expiry_epoch_ms.is_some());
    assert!(store.claim_next("b", 60).unwrap().is_none());
    assert!(!store.acknowledge("lease-1", "b").unwrap());
    assert!(!store
        .acknowledge_claim("lease-1", "b", "stale-token")
        .unwrap());
    assert!(store
        .acknowledge_claim("lease-1", "b", &first_token)
        .unwrap());
    assert!(store.inbox("b", 10).unwrap().is_empty());
}

#[test]
fn expired_claim_is_reclaimed_with_a_new_token() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("lease-expire", "a", "b", "payload").unwrap();
    let first = store.claim_next("b", 60).unwrap().unwrap();
    store
        .connection
        .execute(
            "UPDATE relay_messages SET lease_expiry_epoch_ms=?1 WHERE id=?2",
            params![chrono::Utc::now().timestamp_millis() - 1, "lease-expire"],
        )
        .unwrap();
    assert!(!store
        .acknowledge_claim("lease-expire", "b", first.lease_owner.as_deref().unwrap())
        .unwrap());
    assert!(!store.acknowledge("lease-expire", "b").unwrap());
    let next = store.claim_next("b", 60).unwrap().unwrap();
    assert_ne!(first.lease_owner, next.lease_owner);
    assert!(!store.acknowledge("lease-expire", "b").unwrap());
}

#[test]
fn concurrent_acknowledgments_have_exactly_one_winner() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("messages.sqlite");
    MessageStore::open(&path)
        .unwrap()
        .send("ack-race", "a", "b", "payload")
        .unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let path = path.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let mut store = MessageStore::open(path).unwrap();
                barrier.wait();
                store.acknowledge("ack-race", "b").unwrap()
            })
        })
        .collect();
    barrier.wait();
    let acknowledgments: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    assert_eq!(acknowledgments.iter().filter(|ack| **ack).count(), 1);
    assert!(MessageStore::open(&path)
        .unwrap()
        .inbox("b", 10)
        .unwrap()
        .is_empty());
}

#[test]
fn concurrent_idempotent_retries_create_only_one_message() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("messages.sqlite");
    MessageStore::open(&path).unwrap();
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let workers: Vec<_> = (0..2)
        .map(|_| {
            let path = path.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                let mut store = MessageStore::open(path).unwrap();
                barrier.wait();
                store.send("same-id", "a", "b", "payload").unwrap()
            })
        })
        .collect();
    barrier.wait();
    let messages: Vec<_> = workers.into_iter().map(|w| w.join().unwrap()).collect();
    assert_eq!(messages[0], messages[1]);
    let store = MessageStore::open(&path).unwrap();
    assert_eq!(store.inbox("b", 10).unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn existing_database_exposed_to_other_users_is_rejected() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("shared.sqlite");
    std::fs::File::create(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert!(matches!(
        MessageStore::open(&path),
        Err(MessageError::InsecurePermissions)
    ));
}

#[cfg(unix)]
#[test]
fn newly_created_database_is_owner_only() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("private.sqlite");
    MessageStore::open(&path).unwrap();
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode & 0o077, 0);
}

#[cfg(unix)]
#[test]
fn restrictive_permissions_on_existing_database_are_preserved() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempdir().unwrap();
    let path = dir.path().join("private.sqlite");
    std::fs::File::create(&path).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    MessageStore::open(&path).unwrap();
    let mode = std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn pending_message_survives_store_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("messages.sqlite");
    MessageStore::open(&path)
        .unwrap()
        .send("m-2", "a", "b", "offline")
        .unwrap();
    let reopened = MessageStore::open(&path).unwrap();
    assert_eq!(reopened.inbox("b", 10).unwrap()[0].body, "offline");
}

#[test]
fn idempotent_resend_after_ack_keeps_message_acknowledged() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("messages.sqlite");
    {
        let mut store = MessageStore::open(&path).unwrap();
        store.send("m-3", "a", "b", "done").unwrap();
        assert!(store.acknowledge("m-3", "b").unwrap());
    }
    let mut reopened = MessageStore::open(&path).unwrap();
    let resent = reopened.send("m-3", "a", "b", "done").unwrap();
    assert!(resent.acknowledged_at.is_some());
    assert!(reopened.inbox("b", 10).unwrap().is_empty());
}

#[test]
fn invalid_recipient_and_oversized_body_are_rejected() {
    let mut store = MessageStore::in_memory().unwrap();
    assert!(matches!(
        store.send("m", "a", "../b", "hello"),
        Err(MessageError::Invalid(_))
    ));
    assert!(matches!(
        store.send("m", "a", "b", &"x".repeat(MAX_BODY_BYTES + 1)),
        Err(MessageError::Invalid(_))
    ));
}

/// Moves a message's lease into the past so the next claim sees it as expired.
fn expire_lease(store: &MessageStore, id: &str) {
    store
        .connection
        .execute(
            "UPDATE relay_messages SET lease_expiry_epoch_ms=?1 WHERE id=?2",
            params![chrono::Utc::now().timestamp_millis() - 1, id],
        )
        .unwrap();
}

#[test]
fn status_follows_claim_and_acknowledgment() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("st-1", "a", "b", "payload").unwrap();
    assert_eq!(
        store.find("st-1").unwrap().unwrap().status,
        MessageStatus::Pending
    );
    let claimed = store.claim_next("b", 60).unwrap().unwrap();
    assert_eq!(claimed.status, MessageStatus::Claimed);
    assert_eq!(claimed.attempts, 1);
    let token = claimed.lease_owner.unwrap();
    assert!(store.acknowledge_claim("st-1", "b", &token).unwrap());
    let done = store.find("st-1").unwrap().unwrap();
    assert_eq!(done.status, MessageStatus::Done);
    assert_eq!(done.attempts, 1);
    assert!(done.acknowledged_at.is_some());
}

#[test]
fn released_claims_retry_until_attempt_limit_then_fail() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("retry-1", "a", "b", "payload").unwrap();
    for attempt in 1..MAX_ATTEMPTS {
        let claimed = store.claim_next("b", 60).unwrap().unwrap();
        assert_eq!(claimed.attempts, attempt);
        let token = claimed.lease_owner.unwrap();
        assert_eq!(
            store.release_claim("retry-1", "b", &token, "boom").unwrap(),
            Some(MessageStatus::Pending)
        );
        assert_eq!(
            store.find("retry-1").unwrap().unwrap().status,
            MessageStatus::Pending
        );
    }
    let last = store.claim_next("b", 60).unwrap().unwrap();
    assert_eq!(last.attempts, MAX_ATTEMPTS);
    let token = last.lease_owner.unwrap();
    assert_eq!(
        store
            .release_claim("retry-1", "b", &token, "boom again")
            .unwrap(),
        Some(MessageStatus::Failed)
    );
    let failed = store.find("retry-1").unwrap().unwrap();
    assert_eq!(failed.status, MessageStatus::Failed);
    assert_eq!(failed.last_error.as_deref(), Some("boom again"));
    assert!(store.claim_next("b", 60).unwrap().is_none());
    assert!(store.inbox("b", 10).unwrap().is_empty());
}

#[test]
fn stale_release_token_is_ignored_and_oversized_error_is_rejected() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("stale-1", "a", "b", "payload").unwrap();
    let claimed = store.claim_next("b", 60).unwrap().unwrap();
    let token = claimed.lease_owner.unwrap();
    assert_eq!(
        store
            .release_claim("stale-1", "b", "other-token", "x")
            .unwrap(),
        None
    );
    assert!(matches!(
        store.release_claim("stale-1", "b", &token, &"e".repeat(MAX_ERROR_BYTES + 1)),
        Err(MessageError::Invalid(_))
    ));
    assert_eq!(
        store.find("stale-1").unwrap().unwrap().status,
        MessageStatus::Claimed
    );
}

#[test]
fn expired_final_attempt_becomes_failed_without_release() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("expire-1", "a", "b", "payload").unwrap();
    for attempt in 1..=MAX_ATTEMPTS {
        let claimed = store.claim_next("b", 60).unwrap().unwrap();
        assert_eq!(claimed.attempts, attempt);
        expire_lease(&store, "expire-1");
        let expected = if attempt < MAX_ATTEMPTS {
            MessageStatus::Pending
        } else {
            MessageStatus::Failed
        };
        assert_eq!(store.find("expire-1").unwrap().unwrap().status, expected);
    }
    assert!(store.claim_next("b", 60).unwrap().is_none());
    assert!(store.inbox("b", 10).unwrap().is_empty());
}

#[test]
fn purge_removes_only_done_messages_older_than_limit() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send("old-done", "a", "b", "x").unwrap();
    store.send("new-done", "a", "b", "y").unwrap();
    store.send("pending", "a", "b", "z").unwrap();
    assert!(store.acknowledge("old-done", "b").unwrap());
    assert!(store.acknowledge("new-done", "b").unwrap());
    let three_days_ms = 3 * 86_400_000_i64;
    store
        .connection
        .execute(
            "UPDATE relay_messages SET acked_at_epoch_ms=?1 WHERE id='old-done'",
            params![chrono::Utc::now().timestamp_millis() - three_days_ms],
        )
        .unwrap();
    assert_eq!(
        store
            .purge_completed(std::time::Duration::from_secs(86_400), false)
            .unwrap()
            .messages,
        1
    );
    assert!(store.find("old-done").unwrap().is_none());
    assert_eq!(
        store.find("new-done").unwrap().unwrap().status,
        MessageStatus::Done
    );
    assert_eq!(
        store.find("pending").unwrap().unwrap().status,
        MessageStatus::Pending
    );
}

#[test]
fn opening_database_with_lease_schema_migrates_attempts_and_ack_times() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("lease-era.sqlite");
    let future_ms = chrono::Utc::now().timestamp_millis() + 60_000;
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(&format!(
            "CREATE TABLE relay_messages (
               id TEXT PRIMARY KEY, sender TEXT NOT NULL, recipient TEXT NOT NULL,
               body TEXT NOT NULL, created_at TEXT NOT NULL, acknowledged_at TEXT,
               lease_owner TEXT, lease_expiry_epoch_ms INTEGER, UNIQUE(sender, id)
             );
             INSERT INTO relay_messages(id,sender,recipient,body,created_at,acknowledged_at)
             VALUES ('old-acked','a','b','x','2000-01-01T00:00:00Z','2000-01-02T00:00:00Z');
             INSERT INTO relay_messages(id,sender,recipient,body,created_at,lease_owner,lease_expiry_epoch_ms)
             VALUES ('old-leased','a','b','y','2000-01-01T00:00:01Z','old-token',{future_ms});"
        ))
        .unwrap();
    drop(connection);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let mut store = MessageStore::open(&path).unwrap();
    assert_eq!(
        store.find("old-acked").unwrap().unwrap().status,
        MessageStatus::Done
    );
    let leased = store.find("old-leased").unwrap().unwrap();
    assert_eq!(leased.status, MessageStatus::Claimed);
    assert_eq!(leased.attempts, 1);
    assert!(store
        .acknowledge_claim("old-leased", "b", "old-token")
        .unwrap());
    // The legacy RFC 3339 acknowledgment time was converted, so only the old row is purged.
    assert_eq!(
        store
            .purge_completed(std::time::Duration::from_secs(3600), false)
            .unwrap()
            .messages,
        1
    );
    assert!(store.find("old-acked").unwrap().is_none());
    assert!(store.find("old-leased").unwrap().is_some());
}

#[test]
fn task_moves_only_along_allowed_transitions() {
    let mut store = MessageStore::in_memory().expect("store");
    assert_eq!(
        store.create_task("t-1", "alpha", "beta").expect("create"),
        TaskState::Submitted
    );
    assert_eq!(
        store
            .set_task_state("alpha", "t-1", TaskState::Working)
            .expect("start"),
        TaskState::Working
    );
    assert!(matches!(
        store.set_task_state("alpha", "t-1", TaskState::Submitted),
        Err(MessageError::TaskTransition(_))
    ));
    store
        .set_task_state("alpha", "t-1", TaskState::Completed)
        .expect("finish");
    assert!(matches!(
        store.set_task_state("alpha", "t-1", TaskState::Working),
        Err(MessageError::TaskTransition(_))
    ));
    assert_eq!(
        store.task_state("alpha", "t-1").expect("read"),
        Some(TaskState::Completed)
    );
}

#[test]
fn task_ids_are_scoped_to_sender_and_cannot_be_reopened() {
    let mut store = MessageStore::in_memory().expect("store");
    store.create_task("t-2", "alpha", "beta").expect("create");
    assert!(store.create_task("t-2", "alpha", "beta").is_err());
    assert_eq!(store.task_state("gamma", "t-2").expect("read"), None);
    assert!(matches!(
        store.set_task_state("gamma", "t-2", TaskState::Working),
        Err(MessageError::TaskNotFound(_))
    ));
}

#[test]
fn send_task_claim_and_ack_walk_submitted_working_completed() {
    let mut store = MessageStore::in_memory().expect("store");
    assert_eq!(
        store.send_task("k-1", "alpha", "beta", "hi").expect("send"),
        TaskState::Submitted
    );
    let claimed = store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message");
    assert_eq!(
        store.task_state("alpha", "k-1").expect("read"),
        Some(TaskState::Working)
    );
    let token = claimed.lease_owner.clone().expect("lease");
    assert!(store.acknowledge_claim("k-1", "beta", &token).expect("ack"));
    assert_eq!(
        store.task_state("alpha", "k-1").expect("read"),
        Some(TaskState::Completed)
    );
}

#[test]
fn legacy_ack_of_never_claimed_task_completes_it_through_working() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("k-2", "alpha", "beta", "hi").expect("send");
    assert!(store.acknowledge("k-2", "beta").expect("ack"));
    assert_eq!(
        store.task_state("alpha", "k-2").expect("read"),
        Some(TaskState::Completed)
    );
}

#[test]
fn non_final_release_keeps_working_and_final_release_fails_the_task() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("k-3", "alpha", "beta", "hi").expect("send");
    let mut status = None;
    for _ in 0..MAX_ATTEMPTS {
        let claimed = store
            .claim_next("beta", 60)
            .expect("claim")
            .expect("message");
        let token = claimed.lease_owner.clone().expect("lease");
        status = store
            .release_claim("k-3", "beta", &token, "boom")
            .expect("release");
        if status == Some(MessageStatus::Pending) {
            assert_eq!(
                store.task_state("alpha", "k-3").expect("read"),
                Some(TaskState::Working)
            );
        }
    }
    assert_eq!(status, Some(MessageStatus::Failed));
    assert_eq!(
        store.task_state("alpha", "k-3").expect("read"),
        Some(TaskState::Failed)
    );
}

#[test]
fn canceled_task_stays_canceled_when_its_message_was_claimed_before_cancel() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("k-4", "alpha", "beta", "hi").expect("send");
    let claimed = store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message");
    let token = claimed.lease_owner.clone().expect("lease");
    store
        .set_task_state("alpha", "k-4", TaskState::Canceled)
        .expect("cancel");
    assert!(store.acknowledge_claim("k-4", "beta", &token).expect("ack"));
    assert_eq!(
        store.task_state("alpha", "k-4").expect("read"),
        Some(TaskState::Canceled)
    );
}

#[test]
fn canceled_task_is_not_delivered_to_claim_or_inbox() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("k-6", "alpha", "beta", "hi").expect("send");
    store
        .set_task_state("alpha", "k-6", TaskState::Canceled)
        .expect("cancel");
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
    assert!(store.inbox("beta", 10).expect("inbox").is_empty());
    assert_eq!(
        store.task_state("alpha", "k-6").expect("read"),
        Some(TaskState::Canceled)
    );
}

#[test]
fn message_without_task_still_claims_and_acks() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send("k-5", "alpha", "beta", "plain").expect("send");
    let claimed = store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message");
    let token = claimed.lease_owner.clone().expect("lease");
    assert!(store.acknowledge_claim("k-5", "beta", &token).expect("ack"));
    assert_eq!(store.task_state("alpha", "k-5").expect("read"), None);
}

#[test]
fn send_task_replay_is_idempotent_and_conflicting_content_is_rejected() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("k-6", "alpha", "beta", "hi").expect("send");
    assert_eq!(
        store
            .send_task("k-6", "alpha", "beta", "hi")
            .expect("replay"),
        TaskState::Submitted
    );
    assert_eq!(store.inbox("beta", 10).expect("inbox").len(), 1);
    assert!(matches!(
        store.send_task("k-6", "alpha", "beta", "changed"),
        Err(MessageError::IdempotencyConflict)
    ));
    assert!(matches!(
        store.send_task("k-6", "alpha", "gamma", "hi"),
        Err(MessageError::IdempotencyConflict)
    ));
}

#[test]
fn send_task_reuses_an_orphan_task_row_only_when_it_is_still_submitted_to_the_same_recipient() {
    let mut store = MessageStore::in_memory().expect("store");
    store.create_task("k-7", "alpha", "beta").expect("orphan");
    assert_eq!(
        store.send_task("k-7", "alpha", "beta", "hi").expect("send"),
        TaskState::Submitted
    );
    assert_eq!(store.inbox("beta", 10).expect("inbox").len(), 1);

    store.create_task("k-8", "alpha", "beta").expect("orphan");
    assert!(matches!(
        store.send_task("k-8", "alpha", "gamma", "hi"),
        Err(MessageError::IdempotencyConflict)
    ));
    assert!(store.inbox("gamma", 10).expect("inbox").is_empty());
}

/// Raw stored columns for a message and its task, bypassing the derived status.
fn stored_failure(store: &MessageStore, id: &str) -> (Option<i64>, Option<String>, String) {
    store
        .connection
        .query_row(
            "SELECT m.failed_at_epoch_ms, t.updated_at, t.state FROM relay_messages m JOIN relay_tasks t ON t.id = m.id WHERE m.id = ?1",
            [id],
            |row| Ok((row.get(0)?, Some(row.get(1)?), row.get(2)?)),
        )
        .expect("stored row")
}

/// Uses `attempts` claims that are each released, so the next claim is the attempt after them.
fn release_attempts(store: &mut MessageStore, id: &str, attempts: u32) {
    for _ in 0..attempts {
        let claimed = store.claim_next("b", 60).expect("claim").expect("message");
        let token = claimed.lease_owner.expect("lease");
        store
            .release_claim(id, "b", &token, "boom")
            .expect("release")
            .expect("token current");
    }
}

#[test]
fn active_final_lease_keeps_task_working_and_storage_unfailed() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("lf-1", "a", "b", "x").expect("send");
    release_attempts(&mut store, "lf-1", MAX_ATTEMPTS - 1);
    let last = store.claim_next("b", 60).expect("claim").expect("message");
    assert_eq!(last.attempts, MAX_ATTEMPTS);
    assert_eq!(last.status, MessageStatus::Claimed);
    assert_eq!(
        store.task_state("a", "lf-1").expect("read"),
        Some(TaskState::Working)
    );
    let (failed_at, _, task_state) = stored_failure(&store, "lf-1");
    assert_eq!(failed_at, None);
    assert_eq!(task_state, "working");
}

#[test]
fn non_final_expiry_keeps_task_working_and_retry_claims_again() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("lf-2", "a", "b", "x").expect("send");
    let first = store.claim_next("b", 60).expect("claim").expect("message");
    expire_lease(&store, "lf-2");
    assert_eq!(
        store.task_state("a", "lf-2").expect("read"),
        Some(TaskState::Working)
    );
    assert_eq!(
        store.find("lf-2").expect("find").expect("row").status,
        MessageStatus::Pending
    );
    let retry = store.claim_next("b", 60).expect("claim").expect("retry");
    assert_eq!(retry.attempts, 2);
    assert_ne!(retry.lease_owner, first.lease_owner);
    assert_eq!(stored_failure(&store, "lf-2").0, None);
}

#[test]
fn final_lease_expiry_fails_task_and_every_read_agrees() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("lf-3", "a", "b", "x").expect("send");
    release_attempts(&mut store, "lf-3", MAX_ATTEMPTS - 1);
    store.claim_next("b", 60).expect("claim").expect("message");
    expire_lease(&store, "lf-3");

    assert_eq!(
        store.task_state("a", "lf-3").expect("task"),
        Some(TaskState::Failed)
    );
    let found = store.find("lf-3").expect("find").expect("row");
    assert_eq!(found.status, MessageStatus::Failed);
    assert_eq!(found.lease_owner, None);
    assert_eq!(found.last_error.as_deref(), Some("lease expired"));
    assert!(store.inbox("b", 10).expect("inbox").is_empty());
    let (failed_at, _, task_state) = stored_failure(&store, "lf-3");
    assert!(failed_at.is_some());
    assert_eq!(task_state, "failed");
}

#[test]
fn final_lease_failure_is_durable_across_reopen() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("final-expiry.sqlite");
    {
        let mut store = MessageStore::open(&path).expect("open");
        store.send_task("lf-4", "a", "b", "x").expect("send");
        release_attempts(&mut store, "lf-4", MAX_ATTEMPTS - 1);
        store.claim_next("b", 60).expect("claim").expect("message");
        expire_lease(&store, "lf-4");
        // Storage is written by the first read that sees the expiry, not by a timer.
        assert_eq!(
            store.task_state("a", "lf-4").expect("read"),
            Some(TaskState::Failed)
        );
    }
    let reopened = MessageStore::open(&path).expect("reopen");
    let (failed_at, _, task_state) = stored_failure(&reopened, "lf-4");
    assert!(failed_at.is_some());
    assert_eq!(task_state, "failed");
    assert_eq!(
        reopened.find("lf-4").expect("find").expect("row").status,
        MessageStatus::Failed
    );
}

#[test]
fn repeated_reads_and_retries_do_not_rewrite_the_failure() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("lf-5", "a", "b", "x").expect("send");
    release_attempts(&mut store, "lf-5", MAX_ATTEMPTS - 1);
    store.claim_next("b", 60).expect("claim").expect("message");
    expire_lease(&store, "lf-5");
    store.task_state("a", "lf-5").expect("first read");
    let before = stored_failure(&store, "lf-5");

    for _ in 0..3 {
        assert_eq!(
            store.task_state("a", "lf-5").expect("read"),
            Some(TaskState::Failed)
        );
        assert_eq!(
            store.find("lf-5").expect("find").expect("row").status,
            MessageStatus::Failed
        );
        assert_eq!(
            store.send_task("lf-5", "a", "b", "x").expect("replay"),
            TaskState::Failed
        );
        assert!(store.inbox("b", 10).expect("inbox").is_empty());
    }
    assert_eq!(stored_failure(&store, "lf-5"), before);
}

#[test]
fn expired_final_lease_refuses_late_ack_release_and_cancel_but_keeps_failure() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("lf-6", "a", "b", "x").expect("send");
    release_attempts(&mut store, "lf-6", MAX_ATTEMPTS - 1);
    let last = store.claim_next("b", 60).expect("claim").expect("message");
    let token = last.lease_owner.expect("lease");
    expire_lease(&store, "lf-6");

    assert!(!store.acknowledge_claim("lf-6", "b", &token).expect("ack"));
    assert_eq!(
        store
            .release_claim("lf-6", "b", &token, "late")
            .expect("release"),
        None
    );
    assert!(matches!(
        store.set_task_state("a", "lf-6", TaskState::Canceled),
        Err(MessageError::TaskTransition(_))
    ));
    assert_eq!(
        store.task_state("a", "lf-6").expect("read"),
        Some(TaskState::Failed)
    );
    assert_eq!(
        store.find("lf-6").expect("find").expect("row").status,
        MessageStatus::Failed
    );
}

/// Claims the next message for `beta` and returns its lease token.
fn claim_for_beta(store: &mut MessageStore) -> String {
    store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message")
        .lease_owner
        .expect("lease")
}

#[test]
fn request_input_parks_the_message_until_the_sender_answers() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("q-1", "alpha", "beta", "plan it")
        .expect("send");
    let token = claim_for_beta(&mut store);
    store
        .request_input("q-1", "beta", &token, "which branch?")
        .expect("request input");

    assert_eq!(
        store.task_state("alpha", "q-1").expect("read"),
        Some(TaskState::InputRequired)
    );
    let view = store
        .task_view("alpha", "q-1")
        .expect("view")
        .expect("task");
    assert_eq!(view.state, TaskState::InputRequired);
    assert_eq!(view.prompt.as_deref(), Some("which branch?"));
    let parked = store.find("q-1").expect("find").expect("message");
    assert_eq!(parked.status, MessageStatus::AwaitingInput);
    assert_eq!(parked.lease_owner, None);
    // A question is not a failed attempt, so the attempt is refunded.
    assert_eq!(parked.attempts, 0);
    // A parked message is not claimable, and neither ack path accepts it.
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
    assert!(!store.acknowledge("q-1", "beta").expect("legacy ack"));
    assert!(!store
        .acknowledge_claim("q-1", "beta", &token)
        .expect("stale ack"));
}

#[test]
fn provide_input_resumes_the_task_and_the_answer_arrives_with_the_next_claim() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("q-2", "alpha", "beta", "plan it")
        .expect("send");
    let token = claim_for_beta(&mut store);
    store
        .request_input("q-2", "beta", &token, "which branch?")
        .expect("ask");

    assert_eq!(
        store
            .provide_input("alpha", "q-2", "use main")
            .expect("answer"),
        TaskState::Working
    );
    assert_eq!(
        store.task_state("alpha", "q-2").expect("read"),
        Some(TaskState::Working)
    );
    assert!(store
        .task_view("alpha", "q-2")
        .expect("view")
        .expect("task")
        .prompt
        .is_none());

    let resumed = store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message");
    assert_eq!(resumed.input_reply.as_deref(), Some("use main"));
    assert_eq!(resumed.attempts, 1);
    let token = resumed.lease_owner.expect("lease");
    assert!(store.acknowledge_claim("q-2", "beta", &token).expect("ack"));
    assert_eq!(
        store.task_state("alpha", "q-2").expect("read"),
        Some(TaskState::Completed)
    );
}

#[test]
fn request_input_needs_the_live_lease_and_changes_nothing_on_refusal() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("q-3", "alpha", "beta", "hi").expect("send");
    let token = claim_for_beta(&mut store);
    assert!(matches!(
        store.request_input("q-3", "beta", "wrong-token", "why?"),
        Err(MessageError::LeaseConflict)
    ));
    assert!(matches!(
        store.request_input("q-3", "gamma", &token, "why?"),
        Err(MessageError::LeaseConflict)
    ));
    assert_eq!(
        store.task_state("alpha", "q-3").expect("read"),
        Some(TaskState::Working)
    );
    store
        .request_input("q-3", "beta", &token, "why?")
        .expect("ask");
}

#[test]
fn request_input_is_refused_for_a_canceled_task_and_keeps_the_lease() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("q-4", "alpha", "beta", "hi").expect("send");
    let token = claim_for_beta(&mut store);
    store
        .set_task_state("alpha", "q-4", TaskState::Canceled)
        .expect("cancel");
    assert!(matches!(
        store.request_input("q-4", "beta", &token, "why?"),
        Err(MessageError::TaskTransition(_))
    ));
    assert_eq!(
        store.task_state("alpha", "q-4").expect("read"),
        Some(TaskState::Canceled)
    );
    // The refused request rolled back, so the lease still owns the message.
    assert!(store.acknowledge_claim("q-4", "beta", &token).expect("ack"));
}

#[test]
fn provide_input_is_refused_unless_the_task_is_input_required() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("q-5", "alpha", "beta", "hi").expect("send");
    assert!(matches!(
        store.provide_input("alpha", "q-5", "early"),
        Err(MessageError::TaskTransition(_))
    ));
    assert!(matches!(
        store.provide_input("alpha", "missing", "x"),
        Err(MessageError::TaskNotFound(_))
    ));
    assert!(matches!(
        store.provide_input("alpha", "q-5", ""),
        Err(MessageError::Invalid(_))
    ));
    let token = claim_for_beta(&mut store);
    store
        .request_input("q-5", "beta", &token, "ok?")
        .expect("ask");
    store
        .set_task_state("alpha", "q-5", TaskState::Canceled)
        .expect("cancel");
    assert!(matches!(
        store.provide_input("alpha", "q-5", "late"),
        Err(MessageError::TaskTransition(_))
    ));
}

#[test]
fn canceling_an_input_required_task_drops_the_question_and_blocks_working_by_hand() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("q-6", "alpha", "beta", "hi").expect("send");
    let token = claim_for_beta(&mut store);
    store
        .request_input("q-6", "beta", &token, "ok?")
        .expect("ask");
    assert!(matches!(
        store.set_task_state("alpha", "q-6", TaskState::Working),
        Err(MessageError::TaskTransition(_))
    ));
    store
        .set_task_state("alpha", "q-6", TaskState::Canceled)
        .expect("cancel");
    // A canceled task's message is not delivered, so it cannot be claimed; the question is dropped.
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
    let dropped = store.find("q-6").expect("find").expect("message");
    assert_eq!(dropped.input_prompt, None);
    assert_eq!(dropped.input_reply, None);
    assert_eq!(
        store.task_state("alpha", "q-6").expect("read"),
        Some(TaskState::Canceled)
    );
}

#[test]
fn canceled_task_stays_canceled_when_its_final_lease_expires() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("lf-7", "a", "b", "x").expect("send");
    release_attempts(&mut store, "lf-7", MAX_ATTEMPTS - 1);
    store.claim_next("b", 60).expect("claim").expect("message");
    store
        .set_task_state("a", "lf-7", TaskState::Canceled)
        .expect("cancel");
    expire_lease(&store, "lf-7");

    assert_eq!(
        store.task_state("a", "lf-7").expect("read"),
        Some(TaskState::Canceled)
    );
    assert_eq!(
        store.find("lf-7").expect("find").expect("row").status,
        MessageStatus::Failed
    );
    assert_eq!(stored_failure(&store, "lf-7").2, "canceled");
}

#[test]
fn message_without_task_fails_on_final_expiry_without_error() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send("lf-8", "a", "b", "x").expect("send");
    release_attempts(&mut store, "lf-8", MAX_ATTEMPTS - 1);
    store.claim_next("b", 60).expect("claim").expect("message");
    expire_lease(&store, "lf-8");
    assert_eq!(
        store.find("lf-8").expect("find").expect("row").status,
        MessageStatus::Failed
    );
    assert!(store.inbox("b", 10).expect("inbox").is_empty());
}

#[test]
fn parked_message_stays_parked_and_unclaimable() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("q-7", "alpha", "beta", "hi").expect("send");
    let token = claim_for_beta(&mut store);
    store
        .request_input("q-7", "beta", &token, "ok?")
        .expect("ask");
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
    assert_eq!(
        store.task_state("alpha", "q-7").expect("read"),
        Some(TaskState::InputRequired)
    );
    assert_eq!(
        store.find("q-7").expect("find").expect("message").status,
        MessageStatus::AwaitingInput
    );
}

#[test]
fn legacy_schema_message_without_a_task_refuses_input_and_keeps_its_lease() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("lease-era-no-input.sqlite");
    let future_ms = chrono::Utc::now().timestamp_millis() + 60_000;
    let connection = Connection::open(&path).unwrap();
    connection
        .execute_batch(&format!(
            "CREATE TABLE relay_messages (
               id TEXT PRIMARY KEY, sender TEXT NOT NULL, recipient TEXT NOT NULL,
               body TEXT NOT NULL, created_at TEXT NOT NULL, acknowledged_at TEXT,
               lease_owner TEXT, lease_expiry_epoch_ms INTEGER, UNIQUE(sender, id)
             );
             INSERT INTO relay_messages(id,sender,recipient,body,created_at,lease_owner,lease_expiry_epoch_ms)
             VALUES ('old-leased','a','b','y','2000-01-01T00:00:01Z','old-token',{future_ms});"
        ))
        .unwrap();
    drop(connection);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let mut store = MessageStore::open(&path).unwrap();
    // No task row exists for this message, so the request is refused and the lease is kept.
    assert!(matches!(
        store.request_input("old-leased", "b", "old-token", "why?"),
        Err(MessageError::TaskNotFound(_))
    ));
    assert!(store
        .acknowledge_claim("old-leased", "b", "old-token")
        .expect("ack"));
}

/// Opens a task and finishes it through each terminal path, then leaves some unfinished.
/// Returns the store after the setup, with `now` as the clock used for every timestamp.
fn seeded_gc_store(path: &std::path::Path) -> MessageStore {
    let mut store = MessageStore::open(path).unwrap();
    // completed: acknowledged by the recipient.
    store.send_task("done", "a", "b", "x").unwrap();
    assert!(store.acknowledge("done", "b").unwrap());
    // canceled, but its message was already acknowledged: both rows are finished.
    store.send_task("canceled-done", "a", "b", "x").unwrap();
    store
        .set_task_state("a", "canceled-done", TaskState::Canceled)
        .unwrap();
    assert!(store.acknowledge("canceled-done", "b").unwrap());
    // failed: the message is released on every attempt, so it becomes gagal.
    store.send_task("failed", "a", "b", "x").unwrap();
    for _ in 0..MAX_ATTEMPTS {
        let claimed = store.claim_next("b", 60).unwrap().unwrap();
        let owner = claimed.lease_owner.clone().unwrap();
        store.release_claim("failed", "b", &owner, "boom").unwrap();
    }
    // canceled, but the message is still pending: it must survive.
    store.send_task("canceled-pending", "a", "b", "x").unwrap();
    store
        .set_task_state("a", "canceled-pending", TaskState::Canceled)
        .unwrap();
    // unfinished: never removed, whatever its age.
    store.send_task("submitted", "a", "b", "x").unwrap();
    store.send_task("working", "a", "b", "x").unwrap();
    store
        .set_task_state("a", "working", TaskState::Working)
        .unwrap();
    store
}

#[test]
fn gc_removes_finished_tasks_after_retention_and_keeps_unfinished_ones() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("relay.sqlite");
    let mut store = seeded_gc_store(&path);
    let now = chrono::Utc::now();

    // Within retention nothing is removed.
    let early = store.purge_at(now, RETENTION, false).unwrap();
    assert_eq!(
        early,
        PurgeReport {
            unfinished_tasks: 2,
            ..PurgeReport::default()
        }
    );

    // After retention the three finished paths are removed, and the pending message is kept.
    let later = now + chrono::Duration::days(31);
    let report = store.purge_at(later, RETENTION, false).unwrap();
    assert_eq!(report.messages, 3, "done, canceled-done, failed");
    assert_eq!(report.tasks, 3, "done, canceled-done, failed");
    // canceled-pending is terminal but kept (its message is pending), so only these two are unfinished.
    assert_eq!(report.unfinished_tasks, 2, "submitted, working");
    assert_eq!(report.unreadable_tasks, 0);
    assert!(store.task_state("a", "done").unwrap().is_none());
    assert!(store.task_state("a", "failed").unwrap().is_none());
    assert!(store.find("failed").unwrap().is_none());
    assert_eq!(
        store.task_state("a", "canceled-pending").unwrap(),
        Some(TaskState::Canceled)
    );
    assert!(store.find("canceled-pending").unwrap().is_some());
    assert_eq!(
        store.task_state("a", "submitted").unwrap(),
        Some(TaskState::Submitted)
    );
    assert_eq!(
        store.task_state("a", "working").unwrap(),
        Some(TaskState::Working)
    );
}

#[test]
fn gc_dry_run_reports_the_same_counts_and_deletes_nothing() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("relay.sqlite");
    let mut store = seeded_gc_store(&path);
    let later = chrono::Utc::now() + chrono::Duration::days(31);

    let dry = store.purge_at(later, RETENTION, true).unwrap();
    assert_eq!(dry.messages, 3);
    assert_eq!(dry.tasks, 3);
    assert!(
        store.find("failed").unwrap().is_some(),
        "dry run must not delete"
    );
    assert!(store.task_state("a", "done").unwrap().is_some());

    let real = store.purge_at(later, RETENTION, false).unwrap();
    assert_eq!(real, dry);
    // A second purge finds nothing left to remove.
    let again = store.purge_at(later, RETENTION, false).unwrap();
    assert_eq!((again.messages, again.tasks), (0, 0));
}

#[test]
fn gc_keeps_terminal_task_whose_timestamp_cannot_be_read() {
    let mut store = MessageStore::in_memory().unwrap();
    store.send_task("broken", "a", "b", "x").unwrap();
    assert!(store.acknowledge("broken", "b").unwrap());
    store
        .connection
        .execute(
            "UPDATE relay_tasks SET updated_at='not-a-time' WHERE id='broken'",
            [],
        )
        .unwrap();
    let report = store
        .purge_at(
            chrono::Utc::now() + chrono::Duration::days(365),
            RETENTION,
            false,
        )
        .unwrap();
    assert_eq!(report.unreadable_tasks, 1);
    assert_eq!((report.messages, report.tasks), (0, 0));
    assert_eq!(
        store.task_state("a", "broken").unwrap(),
        Some(TaskState::Completed)
    );
}

#[test]
fn gc_survives_restart_and_keeps_idempotency_for_kept_ids() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("relay.sqlite");
    {
        let mut store = seeded_gc_store(&path);
        let later = chrono::Utc::now() + chrono::Duration::days(31);
        store.purge_at(later, RETENTION, false).unwrap();
    }
    // Reopening the file sees the same rows as the purge left them.
    let mut store = MessageStore::open(&path).unwrap();
    assert_eq!(
        store.task_state("a", "submitted").unwrap(),
        Some(TaskState::Submitted)
    );
    // A kept id replays to its current state, with no new row.
    assert_eq!(
        store.send_task("submitted", "a", "b", "x").unwrap(),
        TaskState::Submitted
    );
    assert_eq!(
        store.send_task("canceled-pending", "a", "b", "x").unwrap(),
        TaskState::Canceled
    );
    assert!(matches!(
        store.send_task("submitted", "a", "b", "different"),
        Err(MessageError::IdempotencyConflict)
    ));
    // A purged id is a new task; the retention window must exceed the sender's retry window.
    assert_eq!(
        store.send_task("done", "a", "b", "x").unwrap(),
        TaskState::Submitted
    );
}

#[test]
fn renewal_extends_active_lease_without_touching_attempts_or_state() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("rn-1", "alpha", "beta", "hi")
        .expect("send");
    let claimed = store.claim_next("beta", 60).expect("claim").expect("msg");
    let token = claimed.lease_owner.clone().expect("lease");
    let before = claimed.lease_expiry_epoch_ms.expect("expiry");
    let renewed = store
        .renew_claim("rn-1", "beta", &token, 600)
        .expect("renew")
        .expect("renewed");
    assert!(renewed > before);
    let message = store.find("rn-1").expect("find").expect("msg");
    assert_eq!(message.lease_expiry_epoch_ms, Some(renewed));
    assert_eq!(message.attempts, 1);
    assert_eq!(message.status, MessageStatus::Claimed);
    assert_eq!(
        store.task_state("alpha", "rn-1").expect("read"),
        Some(TaskState::Working)
    );
    assert!(store
        .acknowledge_claim("rn-1", "beta", &token)
        .expect("ack"));
    assert_eq!(
        store.task_state("alpha", "rn-1").expect("read"),
        Some(TaskState::Completed)
    );
}

#[test]
fn renewal_is_refused_for_expired_stale_finished_or_foreign_claims() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send("rn-2", "a", "b", "payload").expect("send");
    let first = store.claim_next("b", 60).expect("claim").expect("msg");
    let first_token = first.lease_owner.clone().expect("lease");

    // A different recipient cannot renew.
    assert_eq!(
        store
            .renew_claim("rn-2", "a", &first_token, 60)
            .expect("renew"),
        None
    );
    // An expired lease cannot be revived, even before anyone reclaims it.
    expire_lease(&store, "rn-2");
    assert_eq!(
        store
            .renew_claim("rn-2", "b", &first_token, 60)
            .expect("renew"),
        None
    );
    // After a reclaim, the old token is stale and the new token owns the lease.
    let second = store.claim_next("b", 60).expect("claim").expect("msg");
    let second_token = second.lease_owner.clone().expect("lease");
    assert_eq!(
        store
            .renew_claim("rn-2", "b", &first_token, 60)
            .expect("renew"),
        None
    );
    assert!(store
        .renew_claim("rn-2", "b", &second_token, 60)
        .expect("renew")
        .is_some());
    // A finished message cannot be renewed.
    assert!(store
        .acknowledge_claim("rn-2", "b", &second_token)
        .expect("ack"));
    assert_eq!(
        store
            .renew_claim("rn-2", "b", &second_token, 60)
            .expect("renew"),
        None
    );
}

#[test]
fn renewal_rejects_lease_lengths_outside_one_day() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send("rn-3", "a", "b", "payload").expect("send");
    let claimed = store.claim_next("b", 60).expect("claim").expect("msg");
    let token = claimed.lease_owner.expect("lease");
    assert!(matches!(
        store.renew_claim("rn-3", "b", &token, 0),
        Err(MessageError::InvalidLease)
    ));
    assert!(matches!(
        store.renew_claim("rn-3", "b", &token, 86_401),
        Err(MessageError::InvalidLease)
    ));
}

#[test]
fn completed_and_failed_tasks_refuse_every_move() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("tm-1", "alpha", "beta", "hi")
        .expect("send");
    let claimed = store.claim_next("beta", 60).expect("claim").expect("msg");
    let token = claimed.lease_owner.expect("lease");
    assert!(store
        .acknowledge_claim("tm-1", "beta", &token)
        .expect("ack"));
    for next in [TaskState::Canceled, TaskState::Working, TaskState::Failed] {
        assert!(matches!(
            store.set_task_state("alpha", "tm-1", next),
            Err(MessageError::TaskTransition(_))
        ));
    }
    assert_eq!(
        store.task_state("alpha", "tm-1").expect("read"),
        Some(TaskState::Completed)
    );

    store.send_task("tm-2", "alpha", "b", "hi").expect("send");
    release_attempts(&mut store, "tm-2", MAX_ATTEMPTS);
    assert_eq!(
        store.task_state("alpha", "tm-2").expect("read"),
        Some(TaskState::Failed)
    );
    for next in [
        TaskState::Canceled,
        TaskState::Working,
        TaskState::Completed,
    ] {
        assert!(matches!(
            store.set_task_state("alpha", "tm-2", next),
            Err(MessageError::TaskTransition(_))
        ));
    }
    assert_eq!(
        store.task_state("alpha", "tm-2").expect("read"),
        Some(TaskState::Failed)
    );
}

#[test]
fn canceled_task_stays_canceled_when_its_last_attempt_is_released() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("tc-1", "alpha", "b", "hi").expect("send");
    release_attempts(&mut store, "tc-1", MAX_ATTEMPTS - 1);
    let claimed = store.claim_next("b", 60).expect("claim").expect("message");
    let token = claimed.lease_owner.expect("lease");
    store
        .set_task_state("alpha", "tc-1", TaskState::Canceled)
        .expect("cancel");
    // The final release would fail the task, but a canceled task stays canceled.
    store
        .release_claim("tc-1", "b", &token, "boom")
        .expect("release")
        .expect("token current");
    assert_eq!(
        store.task_state("alpha", "tc-1").expect("read"),
        Some(TaskState::Canceled)
    );
}

#[test]
fn display_claim_does_not_count_an_attempt() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("d-1", "alpha", "beta", "hi").expect("send");
    for _ in 0..(MAX_ATTEMPTS * 2) {
        let claimed = store
            .claim_next_displayed("beta", 60)
            .expect("claim")
            .expect("message");
        assert_eq!(claimed.attempts, 0);
        expire_lease(&store, "d-1");
    }
    let message = store.find("d-1").expect("find").expect("message");
    assert_eq!(message.attempts, 0);
    assert_eq!(message.status, MessageStatus::Pending);
    assert_eq!(
        store.task_state("alpha", "d-1").expect("read"),
        Some(TaskState::Working)
    );
}

#[test]
fn display_ack_marks_the_task_displayed_and_removes_the_message_from_delivery() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("d-2", "alpha", "beta", "hi").expect("send");
    let claimed = store
        .claim_next_displayed("beta", 60)
        .expect("claim")
        .expect("message");
    let token = claimed.lease_owner.clone().expect("lease");
    assert!(store
        .acknowledge_claim_displayed("d-2", "beta", &token)
        .expect("ack"));
    assert_eq!(
        store.task_state("alpha", "d-2").expect("read"),
        Some(TaskState::Displayed)
    );
    assert_eq!(
        store.find("d-2").expect("find").expect("message").status,
        MessageStatus::Done
    );
    assert!(store.inbox("beta", 10).expect("inbox").is_empty());
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
}

#[test]
fn display_ack_refuses_a_stale_token() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("d-3", "alpha", "beta", "hi").expect("send");
    let first = store
        .claim_next_displayed("beta", 60)
        .expect("claim")
        .expect("message");
    let old_token = first.lease_owner.clone().expect("lease");
    expire_lease(&store, "d-3");
    let second = store
        .claim_next_displayed("beta", 60)
        .expect("claim")
        .expect("message");
    let new_token = second.lease_owner.clone().expect("lease");
    assert_ne!(old_token, new_token);
    assert!(!store
        .acknowledge_claim_displayed("d-3", "beta", &old_token)
        .expect("ack"));
    assert!(store
        .acknowledge_claim_displayed("d-3", "beta", &new_token)
        .expect("ack"));
}

#[test]
fn displayed_task_is_terminal_and_only_reached_from_working() {
    assert!(TaskState::Working.can_move_to(TaskState::Displayed));
    assert!(!TaskState::Submitted.can_move_to(TaskState::Displayed));
    assert!(!TaskState::Displayed.can_move_to(TaskState::Completed));
    assert!(TaskState::Displayed.is_terminal());
    assert_eq!(TaskState::parse("displayed"), Some(TaskState::Displayed));
    assert_eq!(TaskState::Displayed.as_str(), "displayed");

    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("d-4", "alpha", "beta", "hi").expect("send");
    let claimed = store
        .claim_next_displayed("beta", 60)
        .expect("claim")
        .expect("message");
    let token = claimed.lease_owner.clone().expect("lease");
    assert!(store
        .acknowledge_claim_displayed("d-4", "beta", &token)
        .expect("ack"));
    assert!(matches!(
        store.set_task_state("alpha", "d-4", TaskState::Canceled),
        Err(MessageError::TaskTransition(_))
    ));
    assert_eq!(
        store.task_state("alpha", "d-4").expect("read"),
        Some(TaskState::Displayed)
    );
}

#[test]
fn displayed_task_survives_reopen_on_an_existing_database() {
    let dir = tempdir().expect("dir");
    let path = dir.path().join("relay.sqlite");
    {
        let mut store = MessageStore::open(&path).expect("open");
        store.send_task("d-5", "alpha", "beta", "hi").expect("send");
        let claimed = store
            .claim_next_displayed("beta", 60)
            .expect("claim")
            .expect("message");
        let token = claimed.lease_owner.clone().expect("lease");
        assert!(store
            .acknowledge_claim_displayed("d-5", "beta", &token)
            .expect("ack"));
    }
    let store = MessageStore::open(&path).expect("reopen");
    assert_eq!(
        store.task_state("alpha", "d-5").expect("read"),
        Some(TaskState::Displayed)
    );
}

#[test]
fn unknown_task_state_is_a_typed_storage_error_not_a_missing_task() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("u-1", "alpha", "beta", "hi").expect("send");
    store
        .connection
        .execute("UPDATE relay_tasks SET state='bogus' WHERE id='u-1'", [])
        .expect("corrupt state");
    assert!(matches!(
        store.task_state("alpha", "u-1"),
        Err(MessageError::Storage(_))
    ));
    // Other tasks in the same database are unaffected.
    store.send_task("u-2", "alpha", "beta", "ok").expect("send");
    assert_eq!(
        store.task_state("alpha", "u-2").expect("read"),
        Some(TaskState::Submitted)
    );
}

#[test]
fn displayed_task_is_not_counted_as_completed_and_retention_keeps_it_terminal() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("d-6", "alpha", "beta", "hi").expect("send");
    let claimed = store
        .claim_next_displayed("beta", 60)
        .expect("claim")
        .expect("message");
    let token = claimed.lease_owner.clone().expect("lease");
    assert!(store
        .acknowledge_claim_displayed("d-6", "beta", &token)
        .expect("ack"));

    let count = |state: &str| -> i64 {
        store
            .connection
            .query_row(
                "SELECT COUNT(*) FROM relay_tasks WHERE state=?1",
                [state],
                |row| row.get(0),
            )
            .expect("count")
    };
    assert_eq!(count("displayed"), 1);
    assert_eq!(count("completed"), 0);

    // Retention treats a displayed task like any other finished task: once both its acknowledgment
    // and its task timestamp are old, the message and the task are removed. Ack sets both at once,
    // so the test ages both, the same way a real database would look two days later.
    let two_days_ago = chrono::Utc::now() - chrono::Duration::days(2);
    store
        .connection
        .execute(
            "UPDATE relay_messages SET acked_at_epoch_ms=?1 WHERE id='d-6'",
            params![two_days_ago.timestamp_millis()],
        )
        .expect("age message");
    store
        .connection
        .execute(
            "UPDATE relay_tasks SET updated_at=?1 WHERE id='d-6'",
            params![two_days_ago.to_rfc3339()],
        )
        .expect("age task");
    let report = store
        .purge_completed(std::time::Duration::from_secs(86_400), false)
        .expect("purge");
    assert_eq!(report.messages, 1);
    assert_eq!(report.tasks, 1);
    assert_eq!(store.task_state("alpha", "d-6").expect("read"), None);
    // The purged id is no longer deduplicated, so it opens a new task.
    assert_eq!(
        store
            .send_task("d-6", "alpha", "beta", "again")
            .expect("resend"),
        TaskState::Submitted
    );
}

#[test]
fn inbox_and_wait_style_reads_peek_and_leave_the_task_submitted() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("p-1", "alpha", "beta", "hi").expect("send");
    // A peek (inbox) shows the message but does not claim it or move its task.
    assert_eq!(store.inbox("beta", 10).expect("inbox").len(), 1);
    assert_eq!(store.inbox("beta", 10).expect("inbox").len(), 1);
    assert_eq!(
        store.task_state("alpha", "p-1").expect("read"),
        Some(TaskState::Submitted)
    );
    // The message stays claimable; delivery is the claim, and the task moves to working then.
    let claimed = store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message");
    assert!(claimed.lease_owner.is_some());
    assert_eq!(
        store.task_state("alpha", "p-1").expect("read"),
        Some(TaskState::Working)
    );
}

/// Every row of a table as text, so a test can prove that a read or a dry run changed nothing.
fn table_snapshot(store: &MessageStore, sql: &str) -> Vec<String> {
    let mut statement = store.connection.prepare(sql).expect("prepare");
    let columns = statement.column_count();
    let rows = statement
        .query_map([], |row| {
            let mut cells = Vec::new();
            for index in 0..columns {
                cells.push(format!(
                    "{:?}",
                    row.get::<_, rusqlite::types::Value>(index)?
                ));
            }
            Ok(cells.join("|"))
        })
        .expect("query");
    rows.collect::<Result<Vec<_>, _>>().expect("rows")
}

#[test]
fn dry_run_gc_changes_nothing_and_old_unfinished_messages_are_never_failed_or_removed() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("old-pending", "alpha", "beta", "x")
        .expect("send");
    store
        .send_task("old-done", "alpha", "beta", "y")
        .expect("send");
    assert!(store.acknowledge("old-done", "beta").expect("ack"));

    // Age the two messages 40 days, and age the finished pair fully (ack time and task time),
    // so a real purge would remove the finished pair and nothing else.
    let forty_days_ago = chrono::Utc::now() - chrono::Duration::days(40);
    for id in ["old-pending", "old-done"] {
        store
            .connection
            .execute(
                "UPDATE relay_messages SET created_at=?1 WHERE id=?2",
                params![forty_days_ago.to_rfc3339(), id],
            )
            .expect("age message");
    }
    store
        .connection
        .execute(
            "UPDATE relay_messages SET acked_at_epoch_ms=?1 WHERE id='old-done'",
            params![forty_days_ago.timestamp_millis()],
        )
        .expect("age ack");
    store
        .connection
        .execute(
            "UPDATE relay_tasks SET updated_at=?1 WHERE id='old-done'",
            params![forty_days_ago.to_rfc3339()],
        )
        .expect("age task");

    let snapshot = |store: &MessageStore| {
        let mut rows = table_snapshot(store, "SELECT * FROM relay_messages ORDER BY id");
        rows.extend(table_snapshot(
            store,
            "SELECT * FROM relay_tasks ORDER BY sender, id",
        ));
        rows
    };
    let before = snapshot(&store);

    // Dry run reports what a real purge would remove, and writes nothing.
    let dry = store.purge_completed(RETENTION, true).expect("dry run");
    assert_eq!((dry.messages, dry.tasks), (1, 1));
    assert_eq!(
        snapshot(&store),
        before,
        "a dry run must not change the database"
    );

    // The observation counts only the unfinished message, and does not change it.
    assert_eq!(
        store
            .old_pending_messages(PENDING_OBSERVATION)
            .expect("observe"),
        1
    );
    assert_eq!(snapshot(&store), before);

    // A real purge removes the finished pair. The old pending message is neither failed nor removed.
    let real = store.purge_completed(RETENTION, false).expect("purge");
    assert_eq!((real.messages, real.tasks), (1, 1));
    let pending = store
        .find("old-pending")
        .expect("find")
        .expect("still present");
    assert_eq!(pending.status, MessageStatus::Pending);
    assert_eq!(
        store.task_state("alpha", "old-pending").expect("read"),
        Some(TaskState::Submitted)
    );
    assert_eq!(
        store
            .old_pending_messages(PENDING_OBSERVATION)
            .expect("observe"),
        1
    );
}
