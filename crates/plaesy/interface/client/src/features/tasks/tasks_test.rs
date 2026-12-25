use super::*;
use serde_json::json;

fn row(status: &str, name: &str) -> TaskRow {
    TaskRow {
        spec: "plaesy-agent-platform".to_owned(),
        topic: "plaesy-agent-platform".to_owned(),
        status: status.to_owned(),
        name: name.to_owned(),
        title: format!("Judul {name}"),
        phase: "implement".to_owned(),
    }
}

#[test]
fn decode_reads_every_field_of_the_contract() {
    let body = json!({"tasks": [{
        "spec": "s", "topic": "tp", "status": "doing", "name": "n", "title": "t", "phase": "p"
    }]});
    let rows = decode_tasks(&body).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].topic, "tp");
    assert_eq!(rows[0].status, "doing");
    assert_eq!(rows[0].title, "t");
}

#[test]
fn decode_refuses_a_body_without_the_tasks_list() {
    assert!(decode_tasks(&json!({"items": []})).is_err());
    assert!(decode_tasks(&json!({"tasks": [{"spec": "s"}]})).is_err());
    assert!(decode_tasks(&json!({"tasks": [{"spec": "s", "status": "doing", "name": "n", "title": "t", "phase": "p"}]})).is_err(), "topic wajib");
}

#[test]
fn board_keeps_every_vault_column_in_order_even_when_empty() {
    let columns = board(&[]);
    let names: Vec<&str> = columns.iter().map(|c| c.status.as_str()).collect();
    assert_eq!(names, COLUMN_ORDER);
    assert!(columns.iter().all(|c| c.tasks.is_empty()));
}

#[test]
fn board_places_each_task_in_its_status_column() {
    let rows = vec![row("doing", "a"), row("done", "b"), row("doing", "c")];
    let columns = board(&rows);
    let doing = columns.iter().find(|c| c.status == "doing").unwrap();
    let names: Vec<&str> = doing.tasks.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(names, vec!["a", "c"]);
    let done = columns.iter().find(|c| c.status == "done").unwrap();
    assert_eq!(done.tasks.len(), 1);
}

#[test]
fn board_keeps_unknown_status_as_extra_column() {
    let columns = board(&[row("weird", "x")]);
    let last = columns.last().unwrap();
    assert_eq!(last.status, "weird");
    assert_eq!(last.tasks[0].name, "x");
}

#[test]
fn summary_counts_running_blocked_and_done() {
    let rows = vec![
        row("doing", "a"),
        row("blocked", "b"),
        row("done", "c"),
        row("done", "d"),
        row("backlog", "e"),
    ];
    assert_eq!(
        summary_line(&rows),
        "5 task · 1 berjalan · 1 terblokir · 2 selesai"
    );
}

#[test]
fn only_review_and_blocked_tasks_offer_a_decision() {
    assert_eq!(
        decisions_for("review"),
        &[Decision::Approve, Decision::RequestChanges]
    );
    assert_eq!(decisions_for("blocked"), &[Decision::Unblock]);
    assert_eq!(decisions_for("doing"), &[Decision::Block]);
    assert!(decisions_for("done").is_empty());
    assert!(decisions_for("kotak-tak-dikenal").is_empty());
}

#[test]
fn needs_you_lists_review_then_blocked() {
    let rows = vec![
        row("doing", "a"),
        row("blocked", "b"),
        row("review", "c"),
        row("review", "d"),
        row("done", "e"),
    ];
    let names: Vec<String> = needs_you(&rows).into_iter().map(|r| r.name).collect();
    assert_eq!(names, vec!["c", "d", "b"]);
}

#[test]
fn decision_body_uses_the_server_action_names() {
    assert_eq!(
        decision_body(Decision::Approve, None),
        json!({ "action": "approve" })
    );
    assert_eq!(
        decision_body(Decision::Unblock, None),
        json!({ "action": "unblock" })
    );
    assert_eq!(
        decision_body(Decision::RequestChanges, Some("tambah tes")),
        json!({ "action": "request_changes", "reason": "tambah tes" })
    );
    assert!(Decision::RequestChanges.needs_note());
    assert!(Decision::Block.needs_note());
    assert!(!Decision::Approve.needs_note());
    assert_eq!(
        decision_body(Decision::Block, Some("tunggu API")),
        json!({ "action": "block", "reason": "tunggu API" })
    );
    assert_eq!(Decision::Block.note_prompt().1, "Kirim alasan");
    assert_eq!(Decision::Approve.label(), "Setujui");
}

fn row_in(topic: &str, status: &str, name: &str) -> TaskRow {
    TaskRow {
        topic: topic.to_owned(),
        ..row(status, name)
    }
}

#[test]
fn topic_progress_counts_done_and_blocked_and_skips_archive() {
    let rows = vec![
        row_in("auth", "done", "a"),
        row_in("auth", "doing", "b"),
        row_in("auth", "blocked", "c"),
        row_in("auth", "archive", "d"),
        row_in("billing", "todo", "e"),
    ];
    let progress = topic_progress(&rows);
    assert_eq!(progress.len(), 2);
    assert_eq!(
        progress[0],
        TopicProgress {
            topic: "auth".to_owned(),
            total: 3,
            done: 1,
            blocked: 1,
            percent: 33
        }
    );
    assert_eq!(
        progress[1],
        TopicProgress {
            topic: "billing".to_owned(),
            total: 1,
            done: 0,
            blocked: 0,
            percent: 0
        }
    );
}

#[test]
fn topic_progress_is_empty_for_no_tasks_and_full_for_all_done() {
    assert!(topic_progress(&[]).is_empty());
    let done = topic_progress(&[row_in("x", "done", "a"), row_in("x", "done", "b")]);
    assert_eq!(done[0].percent, 100);
    let only_archive = topic_progress(&[row_in("y", "archive", "a")]);
    assert!(only_archive.is_empty());
}
