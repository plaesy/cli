//! ClickUp API v2: membaca tugas dalam satu list dan mengubah status tugas.
//! Autentikasi: header `Authorization` berisi token pribadi (tanpa `Bearer`).

use crate::{parse_json, str_field, WorkAdapter, WorkError, WorkItem};
use plaesy_service::port::http::Method;
use serde_json::{json, Value};

/// Batas halaman agar balasan yang selalu `last_page: false` tidak membuat loop tanpa akhir.
const MAX_PAGES: u32 = 50;

pub(crate) fn list(adapter: &WorkAdapter<'_>) -> Result<Vec<WorkItem>, WorkError> {
    let list_id = &adapter.config().container;
    let mut items = Vec::new();
    for page in 0..MAX_PAGES {
        let path = format!("/api/v2/list/{list_id}/task?page={page}&include_closed=true");
        let text = adapter.request(Method::Get, &path, None)?;
        let value = parse_json(&text)?;
        let tasks = value
            .get("tasks")
            .and_then(Value::as_array)
            .ok_or_else(|| WorkError::Parse("field `tasks` tidak ada".to_owned()))?;
        for task in tasks {
            items.push(parse_task(adapter, task)?);
        }
        let last_page = value
            .get("last_page")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        if last_page || tasks.is_empty() {
            return Ok(items);
        }
    }
    Err(WorkError::Parse(format!(
        "list melebihi {MAX_PAGES} halaman"
    )))
}

pub(crate) fn push_status(
    adapter: &WorkAdapter<'_>,
    task_id: &str,
    status: &str,
) -> Result<(), WorkError> {
    let body = json!({ "status": status }).to_string();
    adapter.request(Method::Put, &format!("/api/v2/task/{task_id}"), Some(body))?;
    Ok(())
}

fn parse_task(adapter: &WorkAdapter<'_>, task: &Value) -> Result<WorkItem, WorkError> {
    let status = task
        .pointer("/status/status")
        .and_then(Value::as_str)
        .ok_or_else(|| WorkError::Parse("status tugas tidak ada".to_owned()))?;
    let assignee = task
        .get("assignees")
        .and_then(Value::as_array)
        .and_then(|list| list.first())
        .and_then(|user| user.get("username"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(WorkItem {
        external_id: str_field(task, "id")?,
        title: str_field(task, "name")?,
        status_key: status.to_owned(),
        status_label: status.to_owned(),
        plaesy_status: adapter.config().status_map.plaesy_for(status),
        assignee,
    })
}

#[cfg(test)]
#[path = "clickup_test.rs"]
mod clickup_test;
