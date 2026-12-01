//! Restore drill for the run log, at library level, on disposable data.
//!
//! Procedure (repeatable with `cargo test -p plaesy-adapter-runstore --locked restore_drill -- --nocapture`):
//! 1. Append `BACKED_UP` run records, then copy the log file as the backup.
//! 2. Append `AFTER_BACKUP` more records (the writes a restore from this backup cannot recover:
//!    the RPO window) and then leave a torn tail, as a crash during an append would.
//! 3. Restore the backup into a new file, recover it, and compare every record with the source.
//! 4. Report timings on stderr. Timings are observations on this host, not thresholds.
//!
//! The test asserts correctness only. The RPO and RTO thresholds are checked against the
//! timings it prints, and the results are recorded in `.plaesy/spec/plaesy-agent-platform/nfr-benchmarks.md`.

use super::*;
use std::time::Instant;

const BACKED_UP: usize = 2_000;
const AFTER_BACKUP: usize = 500;

fn payload(index: usize) -> String {
    format!(r#"run=r-{index:07} state=succeeded step=3 note="synthetic drill record""#)
}

#[test]
fn restore_drill_keeps_every_backed_up_record() {
    let dir = tempfile::tempdir().unwrap();
    let source = dir.path().join("run.log");
    let backup = dir.path().join("run.backup.log");
    let restored = dir.path().join("run.restored.log");
    let log = RunLog::open(&source);

    let started = Instant::now();
    for index in 0..BACKED_UP {
        log.append(&payload(index)).unwrap();
    }
    let append_backed_up = started.elapsed();

    let started = Instant::now();
    std::fs::copy(&source, &backup).unwrap();
    let backup_copy = started.elapsed();

    let started = Instant::now();
    for index in BACKED_UP..BACKED_UP + AFTER_BACKUP {
        log.append(&payload(index)).unwrap();
    }
    let append_after_backup = started.elapsed();

    // A crash during an append leaves a fragment without a newline.
    {
        use std::io::Write;
        let mut raw = std::fs::OpenOptions::new()
            .append(true)
            .open(&source)
            .unwrap();
        raw.write_all(b"deadbeef run=r-torn").unwrap();
    }

    let source_recovered = log.recover().unwrap();
    assert_eq!(source_recovered.records.len(), BACKED_UP + AFTER_BACKUP);
    assert!(
        source_recovered.torn_tail,
        "the torn fragment must be reported"
    );

    // Restore: copy the backup into a new file, then recover it through the same port.
    let started = Instant::now();
    std::fs::copy(&backup, &restored).unwrap();
    let restore_copy = started.elapsed();
    let started = Instant::now();
    let restored_log = RunLog::open(&restored).recover().unwrap();
    let restore_recover = started.elapsed();

    assert_eq!(restored_log.records.len(), BACKED_UP);
    assert!(!restored_log.torn_tail);
    for (index, record) in restored_log.records.iter().enumerate() {
        assert_eq!(
            record,
            &payload(index),
            "record {index} differs after restore"
        );
    }
    // Records written after the backup are not in the restored log. That is the RPO window.
    assert!(restored_log
        .records
        .iter()
        .all(|record| !record.contains(&format!("r-{:07}", BACKED_UP))));

    eprintln!(
        "restore-drill backed_up={BACKED_UP} after_backup={AFTER_BACKUP} \
         source_bytes={} backup_bytes={} \
         append_backed_up_ms={:.1} backup_copy_ms={:.2} append_after_backup_ms={:.1} \
         restore_copy_ms={:.2} restore_recover_ms={:.2}",
        std::fs::metadata(&source).unwrap().len(),
        std::fs::metadata(&backup).unwrap().len(),
        append_backed_up.as_secs_f64() * 1000.0,
        backup_copy.as_secs_f64() * 1000.0,
        append_after_backup.as_secs_f64() * 1000.0,
        restore_copy.as_secs_f64() * 1000.0,
        restore_recover.as_secs_f64() * 1000.0,
    );
}
