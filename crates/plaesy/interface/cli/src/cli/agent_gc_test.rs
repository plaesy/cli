use clap::Parser;
use plaesy_adapter_relay::relay::{MessageStore, RETENTION};

use super::{purge, run, GcArgs};

#[derive(Debug, Parser)]
struct Cli {
    #[command(flatten)]
    gc: GcArgs,
}

#[test]
fn zero_days_is_rejected_and_the_default_is_the_retention_window() {
    assert!(Cli::try_parse_from(["gc", "--older-than-days", "0"]).is_err());
    let cli = Cli::try_parse_from(["gc"]).expect("defaults parse");
    assert_eq!(cli.gc.older_than_days, None);
    assert!(!cli.gc.dry_run);
    assert_eq!(RETENTION.as_secs(), 30 * 24 * 60 * 60);
}

#[test]
fn gc_without_a_database_creates_nothing() {
    let dir = tempfile::tempdir().expect("tempdir");
    let args = GcArgs {
        path: dir.path().to_path_buf(),
        older_than_days: None,
        dry_run: false,
    };
    run(&args).expect("gc without a database succeeds");
    assert!(!dir.path().join(".plaesy").join("relay.sqlite").exists());
}

#[test]
fn gc_keeps_recent_finished_work_and_leaves_pending_messages_alone() {
    let dir = tempfile::tempdir().expect("tempdir");
    let plaesy = dir.path().join(".plaesy");
    std::fs::create_dir(&plaesy).expect("dir");
    let db = plaesy.join("relay.sqlite");
    {
        let mut store = MessageStore::open(&db).expect("open");
        store.send_task("done", "a", "b", "x").expect("send");
        assert!(store.acknowledge("done", "b").expect("ack"));
        store.send_task("pending", "a", "b", "y").expect("send");
    }
    let args = GcArgs {
        path: dir.path().to_path_buf(),
        older_than_days: Some(1),
        dry_run: false,
    };
    let report = purge(&args).expect("purge");
    assert_eq!(
        (report.messages, report.tasks),
        (0, 0),
        "a one-day-old ack is kept"
    );
    assert_eq!(report.unfinished_tasks, 1);
    let store = MessageStore::open(&db).expect("reopen");
    assert!(store.find("done").expect("find").is_some());
    assert!(store.find("pending").expect("find").is_some());
}
