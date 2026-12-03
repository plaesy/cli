//! Unit tests for `learnings`, included via `#[path]`.

use super::*;

fn record(run_id: &str, topics: &[&str], failures: &[&str]) -> Record {
    Record {
        run_id: run_id.into(),
        ended_at: "2026-12-03T10:05:00Z".into(),
        outcome: "paused".into(),
        reason: "2 failed cycles in a row".into(),
        attempts: 2,
        clean_steps: 0,
        failures: failures.iter().map(|f| (*f).to_owned()).collect(),
        topics: topics.iter().map(|t| (*t).to_owned()).collect(),
    }
}

fn query(words: &[&str]) -> BTreeSet<String> {
    words.iter().map(|w| (*w).to_owned()).collect()
}

#[test]
fn a_rendered_record_reads_back_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("memory").join("loop-learnings.md");
    let original = record(
        "2026-12-03T10:00:00Z",
        &["coverage", "golang"],
        &["timed out after 60s"],
    );
    append(&path, &original).unwrap();
    assert_eq!(read(&path).unwrap(), vec![original]);
}

#[test]
fn appended_records_keep_their_order_and_a_missing_file_has_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("learnings.md");
    assert!(read(&path).unwrap().is_empty());
    append(&path, &record("run-a", &["coverage"], &[])).unwrap();
    append(&path, &record("run-b", &["coverage"], &["boom"])).unwrap();
    let ids: Vec<String> = read(&path).unwrap().into_iter().map(|r| r.run_id).collect();
    assert_eq!(ids, vec!["run-a", "run-b"]);
}

#[test]
fn only_records_that_share_a_term_with_the_query_are_used() {
    let records = vec![
        record("run-coverage", &["coverage"], &[]),
        record("run-unrelated", &["database"], &["migration failed"]),
    ];
    let context = context_for(&records, &query(&["coverage", "lint"]));
    assert!(context.contains("run run-coverage"), "{context}");
    assert!(!context.contains("run-unrelated"), "{context}");
}

#[test]
fn a_failure_message_can_make_a_record_relevant() {
    let records = vec![record(
        "run-x",
        &["misc"],
        &["upstream endpoint refused connection"],
    )];
    let context = context_for(&records, &query(&["endpoint"]));
    assert!(
        context.contains("upstream endpoint refused connection"),
        "{context}"
    );
}

#[test]
fn no_shared_term_gives_no_context() {
    let records = vec![record("run-a", &["coverage"], &[])];
    assert_eq!(context_for(&records, &query(&["database"])), "");
    assert_eq!(context_for(&[], &query(&["coverage"])), "");
}

#[test]
fn the_record_count_is_capped() {
    let records: Vec<Record> = (0..8)
        .map(|i| record(&format!("run-{i}"), &["coverage"], &[]))
        .collect();
    let context = context_for(&records, &query(&["coverage"]));
    assert_eq!(
        context.matches("\n- run ").count(),
        MAX_RECORDS,
        "{context}"
    );
}

#[test]
fn the_context_size_is_capped_and_newest_records_win() {
    let big = "x".repeat(900);
    let records: Vec<Record> = (0..5)
        .map(|i| record(&format!("run-{i}"), &["coverage"], &[&big]))
        .collect();
    let context = context_for(&records, &query(&["coverage"]));
    assert!(
        context.len() <= MAX_CONTEXT_BYTES,
        "{} bytes",
        context.len()
    );
    assert!(
        context.contains("run run-4 "),
        "newest record first: {context}"
    );
    assert!(
        !context.contains("run run-0 "),
        "oldest record dropped: {context}"
    );
}

#[test]
fn a_failure_with_line_breaks_stays_on_one_line() {
    let rendered = record("run-a", &["coverage"], &["first line\nsecond line"]).render();
    assert!(
        rendered.contains("  - first line second line\n"),
        "{rendered}"
    );
    let parsed = read_text(&rendered);
    assert_eq!(parsed[0].failures, vec!["first line second line"]);
}

#[test]
fn candidate_rules_in_the_same_file_are_not_run_records() {
    let text = "\
**signature:** rule-1
- status: candidate

### run run-a
- **status:** observed
- **outcome:** complete - 3 clean cycles
- **steps:** 3 attempted, 3 clean
- **topics:** coverage
- **failures:** none
";
    let parsed = read_text(text);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].run_id, "run-a");
    assert_eq!(parsed[0].outcome, "complete");
    assert_eq!(parsed[0].clean_steps, 3);
}

#[test]
fn a_block_without_an_outcome_is_skipped() {
    let parsed = read_text("### run run-a\n- **topics:** coverage\n");
    assert!(parsed.is_empty());
}

#[test]
fn stopwords_and_short_words_are_not_topics() {
    let terms = terms_of("the step ran with go and coverage 60s");
    assert_eq!(terms, query(&["coverage"]));
}

fn read_text(text: &str) -> Vec<Record> {
    parse(text)
}
