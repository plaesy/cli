//! Tests for guarded writes (`isolation`): stale-base detection, preservation of both
//! sides' work, lock timeout, and single-winner races.

use super::*;
use std::sync::{Arc, Barrier};

const WAIT: Duration = Duration::from_secs(10);

fn project_with(file: &str, content: &[u8]) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
    root
}

fn proposals(root: &Path) -> Vec<PathBuf> {
    let dir = root.join(STATE_DIR).join(PROPOSAL_DIR);
    match fs::read_dir(dir) {
        Ok(entries) => entries.map(|e| e.unwrap().path()).collect(),
        Err(_) => Vec::new(),
    }
}

#[test]
fn isolation_fresh_base_writes_and_updates_file() {
    let root = project_with("src/a.txt", b"old");
    let base = read_base(root.path(), "src/a.txt").unwrap();
    assert_eq!(base.digest, Some(digest(b"old")));

    let outcome = write_if_unchanged(root.path(), &base, b"new", DEFAULT_LOCK_TIMEOUT).unwrap();
    assert_eq!(
        outcome,
        Outcome::Written {
            digest: digest(b"new")
        }
    );
    assert_eq!(fs::read(root.path().join("src/a.txt")).unwrap(), b"new");
    assert!(proposals(root.path()).is_empty());
}

#[test]
fn isolation_out_of_band_edit_is_detected_and_original_preserved() {
    let root = project_with("a.txt", b"base");
    let base = read_base(root.path(), "a.txt").unwrap();
    // Non-cooperating writer edits the file after this agent read its base.
    fs::write(root.path().join("a.txt"), b"human edit").unwrap();

    let outcome =
        write_if_unchanged(root.path(), &base, b"agent edit", DEFAULT_LOCK_TIMEOUT).unwrap();
    let Outcome::Stale { current, proposal } = outcome else {
        panic!("expected Stale, got {outcome:?}");
    };
    assert_eq!(current, Some(digest(b"human edit")));
    assert_eq!(fs::read(root.path().join("a.txt")).unwrap(), b"human edit");
    assert_eq!(fs::read(&proposal).unwrap(), b"agent edit");
}

#[test]
fn isolation_file_created_after_base_absent_is_stale() {
    let root = tempfile::tempdir().unwrap();
    let base = read_base(root.path(), "new.txt").unwrap();
    assert_eq!(base.digest, None);
    fs::write(root.path().join("new.txt"), b"appeared").unwrap();

    let outcome = write_if_unchanged(root.path(), &base, b"mine", DEFAULT_LOCK_TIMEOUT).unwrap();
    assert!(matches!(
        outcome,
        Outcome::Stale {
            current: Some(_),
            ..
        }
    ));
    assert_eq!(fs::read(root.path().join("new.txt")).unwrap(), b"appeared");
}

#[test]
fn isolation_file_deleted_after_base_is_stale_and_not_recreated() {
    let root = project_with("gone.txt", b"was here");
    let base = read_base(root.path(), "gone.txt").unwrap();
    fs::remove_file(root.path().join("gone.txt")).unwrap();

    let outcome = write_if_unchanged(root.path(), &base, b"mine", DEFAULT_LOCK_TIMEOUT).unwrap();
    assert!(matches!(outcome, Outcome::Stale { current: None, .. }));
    assert!(!root.path().join("gone.txt").exists());
}

#[test]
fn isolation_second_cooperating_writer_with_same_base_loses() {
    let root = project_with("shared.txt", b"v0");
    let base = read_base(root.path(), "shared.txt").unwrap();

    let first = write_if_unchanged(root.path(), &base, b"from-a", DEFAULT_LOCK_TIMEOUT).unwrap();
    let second = write_if_unchanged(root.path(), &base, b"from-b", DEFAULT_LOCK_TIMEOUT).unwrap();
    assert!(matches!(first, Outcome::Written { .. }));
    assert!(matches!(second, Outcome::Stale { .. }));
    assert_eq!(fs::read(root.path().join("shared.txt")).unwrap(), b"from-a");
    let kept: Vec<Vec<u8>> = proposals(root.path())
        .iter()
        .map(|p| fs::read(p).unwrap())
        .collect();
    assert_eq!(kept, vec![b"from-b".to_vec()]);
}

#[test]
fn isolation_concurrent_writers_from_one_base_yield_exactly_one_winner() {
    const WRITERS: usize = 8;
    let root = Arc::new(project_with("race.txt", b"v0"));
    let base = read_base(root.path(), "race.txt").unwrap();
    let barrier = Arc::new(Barrier::new(WRITERS));

    let handles: Vec<_> = (0..WRITERS)
        .map(|i| {
            let root = Arc::clone(&root);
            let base = base.clone();
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                let content = format!("writer-{i}");
                barrier.wait();
                let outcome =
                    write_if_unchanged(root.path(), &base, content.as_bytes(), WAIT).unwrap();
                (content, outcome)
            })
        })
        .collect();

    let results: Vec<(String, Outcome)> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let winners: Vec<&String> = results
        .iter()
        .filter(|(_, o)| matches!(o, Outcome::Written { .. }))
        .map(|(c, _)| c)
        .collect();
    assert_eq!(winners.len(), 1, "exactly one writer must win");
    let final_content = fs::read_to_string(root.path().join("race.txt")).unwrap();
    assert_eq!(&final_content, winners[0]);
    assert_eq!(proposals(root.path()).len(), WRITERS - 1);
}

#[test]
fn isolation_lock_held_by_another_process_fails_safe_without_writing() {
    let root = project_with("held.txt", b"stable");
    let base = read_base(root.path(), "held.txt").unwrap();
    let state = root.path().join(STATE_DIR);
    fs::create_dir_all(&state).unwrap();
    let holder = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(state.join(LOCK_FILE))
        .unwrap();
    holder.lock().unwrap();

    let err =
        write_if_unchanged(root.path(), &base, b"attempt", Duration::from_millis(100)).unwrap_err();
    assert!(matches!(
        err,
        Error::CoordinationUnavailable { timeout_ms: 100 }
    ));
    assert_eq!(fs::read(root.path().join("held.txt")).unwrap(), b"stable");
    assert!(proposals(root.path()).is_empty());
    holder.unlock().unwrap();
}

#[test]
fn isolation_rejects_paths_that_escape_the_project() {
    let root = project_with("a.txt", b"x");
    for raw in ["../outside.txt", "/etc/passwd", ""] {
        let base = Base {
            path: raw.to_string(),
            digest: None,
        };
        let err = write_if_unchanged(root.path(), &base, b"y", DEFAULT_LOCK_TIMEOUT).unwrap_err();
        assert!(matches!(err, Error::InvalidPath(_)), "{raw:?} -> {err:?}");
    }
    assert!(read_base(root.path(), "../outside.txt").is_err());
}

#[test]
fn isolation_successful_write_leaves_no_temp_file() {
    let root = project_with("clean/a.txt", b"one");
    let base = read_base(root.path(), "clean/a.txt").unwrap();
    write_if_unchanged(root.path(), &base, b"two", DEFAULT_LOCK_TIMEOUT).unwrap();
    let names: Vec<String> = fs::read_dir(root.path().join("clean"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, vec!["a.txt".to_string()]);
}
