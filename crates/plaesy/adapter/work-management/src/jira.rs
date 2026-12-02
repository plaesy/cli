//! Jira Cloud REST v3: membaca issue satu project dan memindahkan status lewat transisi.
//! Autentikasi: Basic `email:api-token` (dibentuk di `WorkAdapter::new`).

use crate::{parse_json, str_field, WorkAdapter, WorkError, WorkItem};
use plaesy_service::port::http::Method;
use serde_json::{json, Value};

const SEARCH_PATH: &str = "/rest/api/3/search/jql";

pub(crate) fn list(adapter: &WorkAdapter<'_>) -> Result<Vec<WorkItem>, WorkError> {
    let project = &adapter.config().container;
    let body = json!({
        "jql": format!("project = \"{project}\" ORDER BY updated DESC"),
        "maxResults": 100,
        "fields": ["summary", "status", "assignee"],
    })
    .to_string();
    let text = adapter.request(Method::Post, SEARCH_PATH, Some(body))?;
    let value = parse_json(&text)?;
    if value
        .get("nextPageToken")
        .is_some_and(|token| !token.is_null())
    {
        return Err(WorkError::Parse(
            "hasil JQL lebih dari 100 issue; persempit JQL atau tunggu dukungan halaman".to_owned(),
        ));
    }
    let issues = value
        .get("issues")
        .and_then(Value::as_array)
        .ok_or_else(|| WorkError::Parse("field `issues` tidak ada".to_owned()))?;
    issues
        .iter()
        .map(|issue| parse_issue(adapter, issue))
        .collect()
}

/// Memindahkan issue ke status `status_name` lewat transisi yang `to.name`-nya cocok.
/// Tidak ada transisi yang cocok berarti galat, tanpa mengubah apa pun.
pub(crate) fn push_status(
    adapter: &WorkAdapter<'_>,
    issue_key: &str,
    status_name: &str,
) -> Result<(), WorkError> {
    let path = format!("/rest/api/3/issue/{issue_key}/transitions");
    let text = adapter.request(Method::Get, &path, None)?;
    let value = parse_json(&text)?;
    let transitions = value
        .get("transitions")
        .and_then(Value::as_array)
        .ok_or_else(|| WorkError::Parse("field `transitions` tidak ada".to_owned()))?;
    let transition_id = transitions
        .iter()
        .find(|transition| {
            transition.pointer("/to/name").and_then(Value::as_str) == Some(status_name)
        })
        .map(|transition| str_field(transition, "id"))
        .ok_or_else(|| WorkError::NoTransition(status_name.to_owned()))??;
    let body = json!({ "transition": { "id": transition_id } }).to_string();
    adapter.request(Method::Post, &path, Some(body))?;
    Ok(())
}

fn parse_issue(adapter: &WorkAdapter<'_>, issue: &Value) -> Result<WorkItem, WorkError> {
    let key = str_field(issue, "key")?;
    let fields = issue
        .get("fields")
        .ok_or_else(|| WorkError::Parse("field `fields` tidak ada".to_owned()))?;
    let status = fields
        .pointer("/status/name")
        .and_then(Value::as_str)
        .ok_or_else(|| WorkError::Parse("status issue tidak ada".to_owned()))?;
    let assignee = fields
        .pointer("/assignee/displayName")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(WorkItem {
        external_id: key,
        title: str_field(fields, "summary")?,
        status_key: status.to_owned(),
        status_label: status.to_owned(),
        plaesy_status: adapter.config().status_map.plaesy_for(status),
        assignee,
    })
}

#[cfg(test)]
#[path = "jira_test.rs"]
mod jira_test;
