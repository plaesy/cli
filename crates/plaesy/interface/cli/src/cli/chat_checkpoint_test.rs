use super::*;
use std::fs;
use tempfile::TempDir;

fn setup() -> (TempDir, TempDir, Shadow) {
    let data = tempfile::tempdir().expect("data dir");
    let workspace = tempfile::tempdir().expect("workspace");
    let shadow = Shadow::open(data.path()).expect("open store");
    (data, workspace, shadow)
}

#[test]
fn a_second_record_without_changes_adds_no_checkpoint() {
    let (_data, ws, shadow) = setup();
    fs::write(ws.path().join("a.txt"), "v1").expect("write");
    assert!(shadow
        .record(ws.path(), "s1", "turn 1")
        .expect("record")
        .is_some());
    assert_eq!(
        shadow.record(ws.path(), "s1", "turn 2").expect("record"),
        None
    );
}

#[test]
fn undo_restores_the_checkpoint_and_removes_what_the_turn_created() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "s1", "turn 1").expect("record");

    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.note_write(root, "a.txt").expect("note");
    fs::write(root.join("b.txt"), "baru").expect("write");
    shadow.note_write(root, "b.txt").expect("note");

    let report = shadow.undo(root, "s1", false).expect("undo");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
    assert!(!root.join("b.txt").exists());
    assert!(report.skipped.is_empty());
    assert_eq!(report.restored.len(), 2);
}

#[test]
fn a_file_the_user_edited_after_the_agent_wrote_it_is_skipped_until_forced() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "s1", "turn 1").expect("record");

    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.note_write(root, "a.txt").expect("note");
    fs::write(root.join("a.txt"), "milik user").expect("user edit");

    let report = shadow.undo(root, "s1", false).expect("undo");
    assert_eq!(report.skipped, vec!["a.txt".to_owned()]);
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).expect("read"),
        "milik user"
    );
    assert!(
        shadow.resolve(&session_ref(root, "s1")).is_some(),
        "checkpoint stays while a file is skipped"
    );

    let forced = shadow.undo(root, "s1", true).expect("forced undo");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
    assert!(forced.skipped.is_empty());
    assert!(
        shadow.resolve(&session_ref(root, "s1")).is_none(),
        "checkpoint removed after forced undo"
    );
}

#[test]
fn undo_steps_back_through_the_stack_one_checkpoint_at_a_time() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "s1", "turn 1").expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.note_write(root, "a.txt").expect("note");
    shadow.record(root, "s1", "turn 2").expect("record");
    fs::write(root.join("a.txt"), "v3").expect("write");
    shadow.note_write(root, "a.txt").expect("note");

    shadow.undo(root, "s1", false).expect("first undo");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v2");
    shadow.undo(root, "s1", false).expect("second undo");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
}

#[test]
fn secrets_and_generated_folders_never_enter_the_store() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join(".env"), "KEY=rahasia").expect("write");
    fs::create_dir(root.join("node_modules")).expect("dir");
    fs::write(root.join("node_modules").join("x.js"), "x").expect("write");
    fs::write(root.join("ok.txt"), "ok").expect("write");

    let commit = shadow
        .record(root, "s1", "turn 1")
        .expect("record")
        .expect("commit");
    let tree = shadow.tree_of(&commit).expect("tree");
    let listing = text(
        &run(
            &shadow.git_dir,
            None,
            None,
            &["ls-tree", "-r", "--name-only", &tree],
        )
        .expect("ls"),
    );
    assert!(listing.lines().any(|line| line == "ok.txt"));
    assert!(!listing.lines().any(|line| line == ".env"), "{listing}");
    assert!(!listing.contains("node_modules"), "{listing}");
}

#[test]
fn undo_without_a_checkpoint_says_so() {
    let (_data, ws, shadow) = setup();
    let error = shadow
        .undo(ws.path(), "s1", false)
        .expect_err("no checkpoint");
    assert!(error.contains("tidak ada checkpoint"), "{error}");
}

#[test]
fn undo_keeps_the_replaced_state_as_a_pre_undo_snapshot() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "s1", "turn 1").expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.note_write(root, "a.txt").expect("note");

    shadow.undo(root, "s1", false).expect("undo");
    let prefix = format!("refs/plaesy/{}/pre-undo", workspace_key(root));
    let refs = text(
        &run(
            &shadow.git_dir,
            None,
            None,
            &["for-each-ref", "--format=%(refname)", &prefix],
        )
        .expect("refs"),
    );
    assert!(!refs.is_empty(), "pre-undo snapshot missing");
}

#[test]
fn summary_names_restored_and_skipped_files() {
    let none = Restore::default();
    assert_eq!(
        summary(&none),
        "tidak ada file yang berubah sejak checkpoint"
    );
    let mixed = Restore {
        restored: vec!["a.txt".to_owned()],
        skipped: vec!["b.txt".to_owned()],
    };
    let text = summary(&mixed);
    assert!(text.contains("dikembalikan: a.txt"), "{text}");
    assert!(
        text.contains("dilewati karena diedit setelah ditulis agen: b.txt"),
        "{text}"
    );
}

#[test]
fn a_change_made_without_a_write_tool_is_undone_after_settle() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow
        .record(root, "s1", "sebelum giliran")
        .expect("record");
    // Written by a terminal command: no note_write call.
    fs::write(root.join("a.txt"), "dari terminal").expect("write");
    fs::write(root.join("c.txt"), "baru").expect("write");
    assert_eq!(shadow.settle(root, "s1").expect("settle"), 2);

    let report = shadow.undo(root, "s1", false).expect("undo");
    assert!(report.skipped.is_empty(), "{report:?}");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
    assert!(!root.join("c.txt").exists());
}

#[test]
fn restore_to_a_mark_returns_the_workspace_and_drops_later_checkpoints() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    // Reply 1: state before it is v1.
    let first = shadow.mark(root, "web", "sebelum balasan").expect("mark 1");
    fs::write(root.join("a.txt"), "v2").expect("write");
    fs::write(root.join("b.txt"), "baru").expect("write");
    assert_eq!(shadow.changed_since(root, "web").expect("changed").len(), 2);
    shadow.settle(root, "web").expect("settle");
    // Reply 2: state before it is v2.
    shadow.mark(root, "web", "sebelum balasan").expect("mark 2");
    fs::write(root.join("a.txt"), "v3").expect("write");
    shadow.settle(root, "web").expect("settle");

    let report = shadow.restore_to(root, "web", &first).expect("restore");
    assert!(report.skipped.is_empty(), "{report:?}");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
    assert!(!root.join("b.txt").exists());
    assert!(
        shadow.restore_to(root, "web", &first).is_err(),
        "the checkpoint is gone after restoring to it"
    );
}

#[test]
fn restore_to_refuses_a_commit_outside_the_session() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.mark(root, "web", "x").expect("mark");
    let other = shadow.mark(root, "outra", "y").expect("mark other");
    fs::write(root.join("a.txt"), "v2").expect("write");
    let error = shadow
        .restore_to(root, "web", &other)
        .expect_err("not in web");
    assert!(error.contains("tidak ditemukan"), "{error}");
}

#[test]
fn a_user_edit_made_after_settle_is_still_skipped() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow
        .record(root, "s1", "sebelum giliran")
        .expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.settle(root, "s1").expect("settle");
    fs::write(root.join("a.txt"), "milik user").expect("user edit");

    let report = shadow.undo(root, "s1", false).expect("undo");
    assert_eq!(report.skipped, vec!["a.txt".to_owned()]);
    assert_eq!(
        fs::read_to_string(root.join("a.txt")).expect("read"),
        "milik user"
    );
}

#[test]
fn undo_file_restores_only_that_file_and_keeps_the_checkpoint() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    fs::write(root.join("b.txt"), "v1").expect("write");
    shadow
        .record(root, "s1", "sebelum giliran")
        .expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    fs::write(root.join("b.txt"), "v2").expect("write");
    shadow.settle(root, "s1").expect("settle");

    let report = shadow
        .undo_file(root, "s1", "./a.txt", false)
        .expect("undo file");
    assert_eq!(report.restored, vec!["a.txt".to_owned()]);
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
    assert_eq!(fs::read_to_string(root.join("b.txt")).expect("read"), "v2");
    assert!(
        shadow.resolve(&session_ref(root, "s1")).is_some(),
        "checkpoint must stay"
    );
}

#[test]
fn diff_shows_the_change_since_the_checkpoint() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1\n").expect("write");
    shadow
        .record(root, "s1", "sebelum giliran")
        .expect("record");
    fs::write(root.join("a.txt"), "v2\n").expect("write");
    let patch = shadow.diff(root, "s1").expect("diff");
    assert!(patch.contains("-v1"), "{patch}");
    assert!(patch.contains("+v2"), "{patch}");
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Three checkpoints and a fourth state: keeping the newest two drops the oldest, and the remaining stack
/// still undoes step by step to the last kept checkpoint.
#[test]
fn prune_by_count_keeps_the_newest_checkpoints_and_the_stack_still_undoes() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    for (label, body) in [("t1", "v1"), ("t2", "v2"), ("t3", "v3")] {
        fs::write(root.join("a.txt"), body).expect("write");
        shadow.record(root, "s1", label).expect("record");
    }
    fs::write(root.join("a.txt"), "v4").expect("write");
    shadow.settle(root, "s1").expect("settle");

    assert_eq!(
        shadow.prune(root, "s1", 0, 2, now_secs()).expect("prune"),
        1
    );
    shadow.undo(root, "s1", false).expect("first undo");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v3");
    shadow.undo(root, "s1", false).expect("second undo");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v2");
    assert!(
        shadow.undo(root, "s1", false).is_err(),
        "the dropped checkpoint must be gone"
    );
}

/// Checkpoints older than the retention are dropped, but the newest one is always kept.
#[test]
fn prune_by_age_drops_old_checkpoints_and_keeps_the_newest() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    for (label, body) in [("t1", "v1"), ("t2", "v2"), ("t3", "v3")] {
        fs::write(root.join("a.txt"), body).expect("write");
        shadow.record(root, "s1", label).expect("record");
    }
    fs::write(root.join("a.txt"), "v4").expect("write");
    shadow.settle(root, "s1").expect("settle");

    // One day of retention, checked three days from now: every checkpoint is too old.
    let later = now_secs() + 3 * 86_400;
    assert_eq!(shadow.prune(root, "s1", 1, 0, later).expect("prune"), 2);
    shadow
        .undo(root, "s1", false)
        .expect("the newest checkpoint survives");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v3");
    assert!(shadow.undo(root, "s1", false).is_err());
}

/// With no limits set, nothing is dropped.
#[test]
fn prune_without_limits_keeps_everything() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "s1", "t1").expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.record(root, "s1", "t2").expect("record");
    assert_eq!(
        shadow.prune(root, "s1", 0, 0, now_secs()).expect("prune"),
        0
    );
}

#[test]
fn checkpoint_policy_defaults_and_reads_the_checkpoints_table() {
    let dir = tempfile::tempdir().expect("config dir");
    let store = super::super::chat_settings::SettingsStore::new(dir.path().to_path_buf());
    assert_eq!(store.checkpoint_policy(), CheckpointPolicy::default());
    assert_eq!(
        CheckpointPolicy::default(),
        CheckpointPolicy {
            retention_days: 30,
            max_snapshots: 50
        }
    );

    fs::write(
        dir.path().join("config.toml"),
        "[checkpoints]\nretention_days = 7\nmax_snapshots = 3\n",
    )
    .expect("config");
    assert_eq!(
        store.checkpoint_policy(),
        CheckpointPolicy {
            retention_days: 7,
            max_snapshots: 3
        }
    );

    // A negative value is invalid and falls back to the default for that key only.
    fs::write(
        dir.path().join("config.toml"),
        "[checkpoints]\nretention_days = -1\nmax_snapshots = 9\n",
    )
    .expect("config");
    assert_eq!(
        store.checkpoint_policy(),
        CheckpointPolicy {
            retention_days: 30,
            max_snapshots: 9
        }
    );
}

#[test]
fn prune_all_applies_the_policy_to_every_session() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    for session in ["alpha", "beta"] {
        for body in ["v1", "v2", "v3"] {
            fs::write(root.join("a.txt"), body).expect("write");
            shadow.record(root, session, body).expect("record");
        }
    }
    let policy = CheckpointPolicy {
        retention_days: 0,
        max_snapshots: 1,
    };
    // Each session has three checkpoints; keeping one drops two per session.
    assert_eq!(
        shadow
            .prune_all(root, &policy, now_secs())
            .expect("prune all"),
        4
    );
    assert_eq!(
        shadow
            .prune_all(root, &policy, now_secs())
            .expect("prune all again"),
        0
    );
}

#[test]
fn sessions_lists_each_stack_with_its_checkpoint_count() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "beta", "t1").expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.record(root, "beta", "t2").expect("record");
    fs::write(root.join("a.txt"), "v3").expect("write");
    shadow.record(root, "alpha", "t1").expect("record");
    assert_eq!(
        shadow.sessions(root).expect("sessions"),
        vec![("alpha".to_owned(), 1), ("beta".to_owned(), 2)]
    );
}

#[test]
fn clear_one_session_keeps_the_others_and_clear_all_removes_pre_undo_and_ledger() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "alpha", "t1").expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    shadow.record(root, "beta", "t1").expect("record");
    fs::write(root.join("a.txt"), "v3").expect("write");
    shadow.record(root, "beta", "t2").expect("record");
    fs::write(root.join("a.txt"), "v4").expect("write");
    shadow.note_write(root, "a.txt").expect("note");
    // Two checkpoints in beta: one undo leaves one behind, so the stack survives.
    shadow
        .undo(root, "beta", false)
        .expect("undo creates a pre-undo snapshot");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v3");

    assert_eq!(shadow.clear(root, Some("alpha")).expect("clear one"), 1);
    assert_eq!(
        shadow.sessions(root).expect("sessions"),
        vec![("beta".to_owned(), 1)]
    );
    assert_eq!(shadow.clear(root, None).expect("clear all"), 1);
    assert!(shadow.sessions(root).expect("sessions").is_empty());
    let prefix = format!("refs/plaesy/{}/pre-undo", workspace_key(root));
    let refs = text(
        &run(
            &shadow.git_dir,
            None,
            None,
            &["for-each-ref", "--format=%(refname)", &prefix],
        )
        .expect("refs"),
    );
    assert!(
        refs.is_empty(),
        "pre-undo snapshots must be removed: {refs}"
    );
    assert!(!shadow.ledger_path(root).exists());
    // Clearing never changes the workspace files.
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v3");
}

#[test]
fn rename_moves_the_stack_and_refuses_to_overwrite_another_session() {
    let (_data, ws, shadow) = setup();
    let root = ws.path();
    fs::write(root.join("a.txt"), "v1").expect("write");
    shadow.record(root, "tmp", "t1").expect("record");
    fs::write(root.join("a.txt"), "v2").expect("write");
    // The agent wrote v2: settle records it, so a later undo treats it as the agent's own.
    shadow.settle(root, "tmp").expect("settle");
    shadow.record(root, "tmp", "t2").expect("record");
    shadow.record(root, "outra", "x").expect("record other");

    assert!(!shadow
        .rename_session(root, "kosong", "baru")
        .expect("rename missing"));
    let error = shadow
        .rename_session(root, "tmp", "outra")
        .expect_err("target exists");
    assert!(error.contains("sudah punya checkpoint"), "{error}");

    assert!(shadow.rename_session(root, "tmp", "saved").expect("rename"));
    assert_eq!(
        shadow.sessions(root).expect("sessions"),
        vec![("outra".to_owned(), 1), ("saved".to_owned(), 2)]
    );
    // The moved stack still undoes. Its newest checkpoint is the state before turn 2, which is already v2;
    // the second undo returns to the state before turn 1.
    shadow
        .undo(root, "saved", false)
        .expect("undo after rename");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v2");
    shadow
        .undo(root, "saved", false)
        .expect("second undo after rename");
    assert_eq!(fs::read_to_string(root.join("a.txt")).expect("read"), "v1");
}
