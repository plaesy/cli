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
            .purge_completed(std::time::Duration::from_secs(86_400))
            .unwrap(),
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
            .purge_completed(std::time::Duration::from_secs(3600))
            .unwrap(),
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
fn canceled_task_stays_canceled_when_its_message_is_claimed_and_acked() {
    let mut store = MessageStore::in_memory().expect("store");
    store.send_task("k-4", "alpha", "beta", "hi").expect("send");
    store
        .set_task_state("alpha", "k-4", TaskState::Canceled)
        .expect("cancel");
    let claimed = store
        .claim_next("beta", 60)
        .expect("claim")
        .expect("message");
    let token = claimed.lease_owner.clone().expect("lease");
    assert!(store.acknowledge_claim("k-4", "beta", &token).expect("ack"));
    assert_eq!(
        store.task_state("alpha", "k-4").expect("read"),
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

#[test]
fn expired_unreclaimed_lease_cannot_ack_and_task_stays_working() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("ex-1", "alpha", "beta", "hi")
        .expect("send");
    let claimed = store.claim_next("beta", 60).expect("claim").expect("msg");
    let token = claimed.lease_owner.clone().expect("lease");
    expire_lease(&store, "ex-1");
    assert!(!store
        .acknowledge_claim("ex-1", "beta", &token)
        .expect("ack"));
    assert_eq!(
        store.find("ex-1").expect("find").expect("msg").status,
        MessageStatus::Pending
    );
    assert_eq!(
        store.task_state("alpha", "ex-1").expect("read"),
        Some(TaskState::Working)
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

    // Wrong recipient cannot renew.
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

    store
        .send_task("tm-2", "alpha", "beta", "hi")
        .expect("send");
    for _ in 0..MAX_ATTEMPTS {
        let claimed = store.claim_next("beta", 60).expect("claim").expect("msg");
        let token = claimed.lease_owner.expect("lease");
        store
            .release_claim("tm-2", "beta", &token, "boom")
            .expect("release");
    }
    assert_eq!(
        store.task_state("alpha", "tm-2").expect("read"),
        Some(TaskState::Failed)
    );
    assert!(matches!(
        store.set_task_state("alpha", "tm-2", TaskState::Canceled),
        Err(MessageError::TaskTransition(_))
    ));
    assert_eq!(
        store.task_state("alpha", "tm-2").expect("read"),
        Some(TaskState::Failed)
    );
}

#[test]
fn canceled_task_stays_canceled_when_its_last_attempt_is_released() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("tc-1", "alpha", "beta", "hi")
        .expect("send");
    store
        .set_task_state("alpha", "tc-1", TaskState::Canceled)
        .expect("cancel");
    for _ in 0..MAX_ATTEMPTS {
        let claimed = store.claim_next("beta", 60).expect("claim").expect("msg");
        let token = claimed.lease_owner.expect("lease");
        store
            .release_claim("tc-1", "beta", &token, "boom")
            .expect("release");
    }
    assert_eq!(
        store.task_state("alpha", "tc-1").expect("read"),
        Some(TaskState::Canceled)
    );
}

#[test]
fn expired_final_attempt_fails_its_task_on_the_next_claim() {
    let mut store = MessageStore::in_memory().expect("store");
    store
        .send_task("sw-1", "alpha", "beta", "hi")
        .expect("send");
    for _ in 0..MAX_ATTEMPTS - 1 {
        store.claim_next("beta", 60).expect("claim").expect("msg");
        expire_lease(&store, "sw-1");
    }
    // Final attempt still active: the task must not fail yet.
    store.claim_next("beta", 60).expect("claim").expect("msg");
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
    assert_eq!(
        store.task_state("alpha", "sw-1").expect("read"),
        Some(TaskState::Working)
    );
    // Final attempt expires: the next claim attempt fails the task.
    expire_lease(&store, "sw-1");
    assert!(store.claim_next("beta", 60).expect("claim").is_none());
    assert_eq!(
        store.find("sw-1").expect("find").expect("msg").status,
        MessageStatus::Failed
    );
    assert_eq!(
        store.task_state("alpha", "sw-1").expect("read"),
        Some(TaskState::Failed)
    );
    assert!(matches!(
        store.set_task_state("alpha", "sw-1", TaskState::Canceled),
        Err(MessageError::TaskTransition(_))
    ));
}
