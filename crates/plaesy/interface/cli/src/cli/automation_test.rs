//! Unit tests for `automation.rs`, included via `#[path]`.

use super::*;
use chrono::TimeZone;

fn at(hour: u32, minute: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 1, hour, minute, 0)
        .single()
        .expect("valid test time")
}

fn make_interval(dir: &Path, name: &str) -> Automation {
    let spec = NewAutomation {
        name,
        prompt: "check the inbox",
        agent: "claude",
        role: "reviewer",
        cron: None,
        every: Some("30m"),
    };
    create(dir, spec, at(10, 0)).expect("create interval automation")
}

/// Run a pass that must get the lock, and return its report.
fn pass(dir: &Path, now: DateTime<Utc>) -> PassReport {
    match run_due(dir, now).expect("pass") {
        Pass::Ran(report) => report,
        Pass::Busy(held) => panic!("lock unexpectedly held at {}", held.path.display()),
    }
}

/// Take the pass lock the way a live `run-due` does. The lock is held until the handle is dropped.
fn hold_pass_lock(dir: &Path) -> fs::File {
    let file = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(dir.join(LOCK_FILE))
        .expect("open lock");
    file.try_lock().expect("take the pass lock");
    file
}

#[test]
fn create_writes_an_enabled_definition_and_refuses_a_duplicate() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    let made = make_interval(&dir, "inbox-check");
    assert!(made.enabled);
    assert_eq!(made.last_run, None);
    assert_eq!(load(&dir, "inbox-check").expect("load"), made);
    let spec = NewAutomation {
        name: "inbox-check",
        prompt: "x",
        agent: "a",
        role: "r",
        cron: None,
        every: Some("1h"),
    };
    let again = create(&dir, spec, at(11, 0));
    assert!(again.is_err(), "duplicate name must be refused");
}

#[test]
fn prompt_limit_counts_utf8_bytes() {
    assert!(validate_prompt(&"a".repeat(PROMPT_MAX_BYTES)).is_ok());
    assert!(validate_prompt(&"a".repeat(PROMPT_MAX_BYTES + 1)).is_err());
    // 2049 two-byte characters are 4098 bytes, over the limit even though the count is lower.
    assert!(validate_prompt(&"é".repeat(2049)).is_err());
    assert!(validate_prompt(&"é".repeat(2048)).is_ok());
    assert!(validate_prompt("   ").is_err());
}

#[test]
fn exactly_one_schedule_is_required() {
    assert!(validate_schedule(None, None).is_err());
    assert!(validate_schedule(Some("0 9 * * 1-5"), Some("30m")).is_err());
    assert!(validate_schedule(Some("0 9 * * 1-5"), None).is_ok());
    assert!(validate_schedule(None, Some("6h")).is_ok());
}

#[test]
fn an_invalid_cron_or_interval_is_refused() {
    assert!(validate_schedule(Some("*/0 * * * *"), None).is_err());
    assert!(validate_schedule(Some("0 9 * *"), None).is_err());
    assert!(validate_schedule(None, Some("0m")).is_err());
    assert!(validate_schedule(None, Some("soon")).is_err());
}

#[test]
fn names_that_could_escape_the_store_are_refused() {
    assert!(validate_name("../escape").is_err());
    assert!(validate_name("a/b").is_err());
    assert!(validate_name("").is_err());
    assert!(validate_name(&"n".repeat(65)).is_err());
    assert!(validate_name("daily-triage_2").is_ok());
}

#[test]
fn an_interval_is_queued_once_per_period() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");

    let first = pass(&dir, at(10, 0));
    assert_eq!(
        first.queued.len(),
        1,
        "a never-run automation is due at once"
    );
    assert!(pass(&dir, at(10, 0)).queued.is_empty());
    assert!(pass(&dir, at(10, 29)).queued.is_empty());
    let later = pass(&dir, at(10, 30));
    assert_eq!(later.queued.len(), 1);
}

#[test]
fn a_failed_history_append_restores_the_due_schedule() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");
    fs::create_dir(runs_for(&dir, "inbox-check")).expect("block history file");

    let failed = pass(&dir, at(10, 0));
    assert!(failed.queued.is_empty());
    assert_eq!(failed.failed.len(), 1, "the append failure is reported");
    assert_eq!(failed.failed[0].0, "inbox-check");
    assert_eq!(load(&dir, "inbox-check").expect("load").last_run, None);

    fs::remove_dir(runs_for(&dir, "inbox-check")).expect("remove history blocker");
    let retried = pass(&dir, at(10, 0));
    assert_eq!(retried.queued.len(), 1, "the failed run remains due");
}

#[test]
fn gap_bug_automation_001() {
    // BUG-AUTOMATION-001: one definition with a cron that does not parse (for example after a
    // hand edit) must not stop run-due for the other automations.
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "good");
    let broken = Automation {
        name: "broken".into(),
        prompt: "x".into(),
        agent: "a".into(),
        role: "r".into(),
        cron: Some("not a cron".into()),
        every: None,
        enabled: true,
        created_at: at(10, 0),
        last_run: None,
    };
    save(&dir, &broken).expect("write broken definition");

    let report = pass(&dir, at(10, 0));
    assert_eq!(report.queued.len(), 1);
    assert_eq!(report.queued[0].0, "good");
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "broken");
    assert!(
        pass(&dir, at(10, 0)).queued.is_empty(),
        "the lock is released after a pass with failures, so the next pass is not busy"
    );
}

#[test]
fn gap_bug_automation_002() {
    // BUG-AUTOMATION-002: a save or history failure on a later automation must not hide the
    // runs already recorded for the earlier ones.
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "a-first");
    make_interval(&dir, "b-second");
    fs::create_dir(runs_for(&dir, "b-second")).expect("block second history file");

    let report = pass(&dir, at(10, 0));
    assert_eq!(
        report.queued.len(),
        1,
        "the first automation is still queued"
    );
    assert_eq!(report.queued[0].0, "a-first");
    assert_eq!(report.failed.len(), 1, "the second failure is listed");
    assert_eq!(report.failed[0].0, "b-second");
    assert_eq!(
        load(&dir, "a-first").expect("load").last_run,
        Some(at(10, 0)),
        "the recorded run keeps its schedule"
    );
    assert_eq!(history(&dir, "a-first").expect("history").len(), 1);
}

#[test]
fn an_unparseable_definition_is_reported_by_name() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "good");
    fs::write(dir.join("corrupt.json"), "{not json").expect("write corrupt file");

    let report = pass(&dir, at(10, 0));
    assert_eq!(report.queued.len(), 1);
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "corrupt");
}

#[test]
fn a_cron_job_is_queued_only_at_its_occurrence() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    let spec = NewAutomation {
        name: "quarter",
        prompt: "summarize",
        agent: "claude",
        role: "writer",
        cron: Some("*/15 * * * *"),
        every: None,
    };
    create(&dir, spec, at(10, 0)).expect("create cron automation");

    assert_eq!(pass(&dir, at(10, 0)).queued.len(), 1);
    assert!(pass(&dir, at(10, 7)).queued.is_empty());
    assert_eq!(pass(&dir, at(10, 15)).queued.len(), 1);
}

#[test]
fn a_paused_automation_is_not_queued_until_resumed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");
    set_enabled(&dir, "inbox-check", false).expect("pause");
    assert!(pass(&dir, at(10, 0)).queued.is_empty());
    set_enabled(&dir, "inbox-check", true).expect("resume");
    assert_eq!(pass(&dir, at(10, 0)).queued.len(), 1);
}

#[test]
fn queued_runs_are_recorded_and_removal_deletes_them() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");
    pass(&dir, at(10, 0));
    pass(&dir, at(10, 30));

    let runs = history(&dir, "inbox-check").expect("history");
    assert_eq!(runs.len(), 2);
    assert!(runs.iter().all(|r| r.status == "queued"));

    remove(&dir, "inbox-check").expect("remove");
    assert!(load(&dir, "inbox-check").is_err());
    assert!(
        !runs_for(&dir, "inbox-check").exists(),
        "history goes with the automation"
    );
}

#[test]
fn a_lock_held_by_a_live_pass_skips_the_pass_and_is_named_by_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");
    let _live_pass = hold_pass_lock(&dir);
    match run_due(&dir, at(10, 0)).expect("pass") {
        Pass::Busy(held) => {
            assert_eq!(held.path, dir.join(LOCK_FILE));
            assert!(held.age.is_some(), "a readable lock reports its age");
        }
        Pass::Ran(_) => panic!("a lock held by a live pass must make the pass skip"),
    }
    assert_eq!(history(&dir, "inbox-check").expect("history").len(), 0);
    assert!(
        dir.join(LOCK_FILE).exists(),
        "a live lock is never removed by another pass"
    );
}

#[test]
fn gap_bug_automation_003() {
    // BUG-AUTOMATION-003: a killed run-due leaves .run-due.lock behind, but the OS has already
    // released its lock. The next pass must run at once; the old 24-hour expiry blocked it.
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");
    fs::write(dir.join(LOCK_FILE), "pid 1 started earlier\n").expect("leave a lock file behind");

    let report = pass(&dir, at(10, 0));
    assert_eq!(
        report.queued.len(),
        1,
        "a lock file without a live holder must not block the pass"
    );
    assert!(
        pass(&dir, at(10, 0)).queued.is_empty(),
        "the finished pass released its lock, so a second pass is not busy"
    );
}

#[test]
fn gap_ftr_automation_001() {
    // FTR-AUTOMATION-001: an automation can be changed without deleting its run history.
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    let created = make_interval(&dir, "inbox-check");
    pass(&dir, at(10, 0));
    let runs = runs_for(&dir, "inbox-check");
    let history_before = fs::read(&runs).expect("run history");

    let changed = edit(
        &dir,
        "inbox-check",
        AutomationEdit {
            prompt: Some("check the inbox and the queue"),
            ..Default::default()
        },
    )
    .expect("edit the prompt");
    assert_eq!(changed.prompt, "check the inbox and the queue");
    assert_eq!(changed.created_at, created.created_at);
    assert_eq!(changed.last_run, Some(at(10, 0)), "the last run is kept");
    assert!(changed.enabled);
    assert_eq!(load(&dir, "inbox-check").expect("load"), changed);
    assert_eq!(
        fs::read(&runs).expect("run history"),
        history_before,
        "the run history is unchanged"
    );

    // A new cron replaces the interval, and the old interval is removed.
    let rescheduled = edit(
        &dir,
        "inbox-check",
        AutomationEdit {
            cron: Some("0 9 * * 1-5"),
            ..Default::default()
        },
    )
    .expect("edit the schedule");
    assert_eq!(rescheduled.cron.as_deref(), Some("0 9 * * 1-5"));
    assert_eq!(rescheduled.every, None);
    assert_eq!(
        fs::read(&runs).expect("run history"),
        history_before,
        "a schedule edit keeps the run history too"
    );

    // Refused edits leave the definition file byte-for-byte as it was.
    let definition = dir.join("inbox-check.json");
    let definition_before = fs::read(&definition).expect("definition");
    let bad_cron = AutomationEdit {
        cron: Some("not a cron"),
        ..Default::default()
    };
    assert!(edit(&dir, "inbox-check", bad_cron).is_err());
    let two_schedules = AutomationEdit {
        cron: Some("0 9 * * 1-5"),
        every: Some("30m"),
        ..Default::default()
    };
    assert!(edit(&dir, "inbox-check", two_schedules).is_err());
    assert!(edit(&dir, "inbox-check", AutomationEdit::default()).is_err());
    assert_eq!(
        fs::read(&definition).expect("definition"),
        definition_before,
        "a refused edit changes nothing"
    );
    let any_change = AutomationEdit {
        prompt: Some("x"),
        ..Default::default()
    };
    assert!(
        edit(&dir, "missing", any_change).is_err(),
        "an unknown name is refused"
    );
}

/// Every file in the store with its bytes, so a test can show that a command left no trace.
fn store_snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(String, Vec<u8>)> = entries
        .map(|entry| {
            let path = entry.expect("store entry").path();
            let name = path
                .file_name()
                .expect("file name")
                .to_string_lossy()
                .into_owned();
            (name, fs::read(&path).expect("read store file"))
        })
        .collect();
    files.sort();
    files
}

#[test]
fn gap_ftr_automation_002() {
    // FTR-AUTOMATION-002: run-due --dry-run shows what a pass would queue and writes nothing.
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "inbox-check");
    let before = store_snapshot(&dir);

    let preview = preview_due(&dir, at(10, 0)).expect("preview");
    assert_eq!(preview.due, vec!["inbox-check".to_owned()]);
    assert!(preview.failed.is_empty());
    assert_eq!(
        store_snapshot(&dir),
        before,
        "a dry run writes nothing and takes no lock"
    );
    assert!(history(&dir, "inbox-check").expect("history").is_empty());
    assert!(run(&Args {
        command: Action::RunDue {
            dry_run: true,
            path: temp.path().to_path_buf(),
        },
    })
    .is_ok());
    assert_eq!(
        store_snapshot(&dir),
        before,
        "the dry-run command writes nothing"
    );

    // The real pass still queues the same automation afterwards.
    assert_eq!(pass(&dir, at(10, 0)).queued.len(), 1);

    let missing = store_dir(&temp.path().join("nowhere"));
    assert_eq!(
        preview_due(&missing, at(10, 0)).expect("preview"),
        DuePreview::default()
    );
    assert!(!missing.exists(), "a dry run does not create the store");
}

#[test]
fn an_empty_store_has_nothing_due() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    assert_eq!(pass(&dir, at(10, 0)), PassReport::default());
    assert!(list(&dir).expect("list").is_empty());
}

#[test]
fn list_sorts_by_name_and_ignores_lock_and_history_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let dir = store_dir(temp.path());
    make_interval(&dir, "zeta");
    make_interval(&dir, "alpha");
    pass(&dir, at(10, 0));
    let names: Vec<String> = list(&dir)
        .expect("list")
        .into_iter()
        .map(|a| a.name)
        .collect();
    assert_eq!(names, vec!["alpha".to_owned(), "zeta".to_owned()]);
}

#[test]
fn gap_ux_automation_001() {
    // UX-AUTOMATION-001: a skipped pass must give the lock's age, its path, and a next step.
    // The old message said only "another pass is active", with no age, path, or way forward.
    let path = PathBuf::from("store").join(LOCK_FILE);
    let recent = skipped_message(&LockHeld {
        path: path.clone(),
        age: Some(StdDuration::from_secs(125)),
    });
    assert!(recent.contains(&path.display().to_string()), "{recent}");
    assert!(recent.contains("held for 2m 5s"), "{recent}");
    assert!(recent.contains("Wait for it to finish"), "{recent}");
    assert!(
        !recent.contains("Get-CimInstance"),
        "a lock held for a few minutes gets no stop steps: {recent}"
    );

    let stuck = skipped_message(&LockHeld {
        path: path.clone(),
        age: Some(StdDuration::from_secs(6 * 60)),
    });
    assert!(stuck.contains("held for 6m 0s"), "{stuck}");
    assert!(stuck.contains(&path.display().to_string()), "{stuck}");
    assert!(stuck.contains("automation run-due"), "{stuck}");
    assert!(stuck.contains("stop it"), "{stuck}");

    let unknown = skipped_message(&LockHeld { path, age: None });
    assert!(unknown.contains("age unknown"), "{unknown}");
    assert!(unknown.contains("stop it"), "{unknown}");
}

#[test]
fn format_age_picks_a_readable_unit() {
    assert_eq!(format_age(StdDuration::from_secs(42)), "42s");
    assert_eq!(format_age(StdDuration::from_secs(125)), "2m 5s");
    assert_eq!(format_age(StdDuration::from_secs(90_000)), "25h 0m");
}
