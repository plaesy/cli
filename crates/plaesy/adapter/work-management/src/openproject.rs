//! OpenProject API v3: membaca work package satu project dan mengubah status.
//! Autentikasi: Basic `apikey:<api key>` (dibentuk di `WorkAdapter::new`).
//! Perubahan memakai `lockVersion` dari GET sebelumnya (kunci optimistik); konflik menjadi 409.

use crate::{parse_json, WorkAdapter, WorkError, WorkItem};
use plaesy_service::port::http::Method;
use serde_json::{json, Value};

pub(crate) fn list(adapter: &WorkAdapter<'_>) -> Result<Vec<WorkItem>, WorkError> {
    let project = &adapter.config().container;
    let path = format!("/api/v3/projects/{project}/work_packages?pageSize=100");
    let text = adapter.request(Method::Get, &path, None)?;
    let value = parse_json(&text)?;
    let elements = value
        .pointer("/_embedded/elements")
        .and_then(Value::as_array)
        .ok_or_else(|| WorkError::Parse("`_embedded.elements` tidak ada".to_owned()))?;
    let total = value.get("total").and_then(Value::as_u64).unwrap_or(0);
    if total > elements.len() as u64 {
        return Err(WorkError::Parse(format!(
            "hasil {total} work package melebihi 100 per halaman; persempit project atau tunggu dukungan halaman"
        )));
    }
    elements
        .iter()
        .map(|element| parse_work_package(adapter, element))
        .collect()
}

/// Mengubah status work package ke `status_id`. Mengambil `lockVersion` terbaru lebih dulu.
pub(crate) fn push_status(
    adapter: &WorkAdapter<'_>,
    work_package_id: &str,
    status_id: &str,
) -> Result<(), WorkError> {
    let path = format!("/api/v3/work_packages/{work_package_id}");
    let text = adapter.request(Method::Get, &path, None)?;
    let lock_version = parse_json(&text)?
        .get("lockVersion")
        .and_then(Value::as_u64)
        .ok_or_else(|| WorkError::Parse("field `lockVersion` tidak ada".to_owned()))?;
    let body = json!({
        "lockVersion": lock_version,
        "_links": { "status": { "href": format!("/api/v3/statuses/{status_id}") } },
    })
    .to_string();
    adapter.request(Method::Patch, &path, Some(body))?;
    Ok(())
}

fn parse_work_package(adapter: &WorkAdapter<'_>, element: &Value) -> Result<WorkItem, WorkError> {
    let id = match element.get("id") {
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::String(text)) => text.clone(),
        _ => return Err(WorkError::Parse("field `id` tidak ada".to_owned())),
    };
    let subject = element
        .get("subject")
        .and_then(Value::as_str)
        .ok_or_else(|| WorkError::Parse("field `subject` tidak ada".to_owned()))?;
    let href = element
        .pointer("/_links/status/href")
        .and_then(Value::as_str)
        .ok_or_else(|| WorkError::Parse("`_links.status.href` tidak ada".to_owned()))?;
    let status_id = href.rsplit('/').next().unwrap_or_default().to_owned();
    let status_label = element
        .pointer("/_links/status/title")
        .and_then(Value::as_str)
        .unwrap_or(&status_id)
        .to_owned();
    let assignee = element
        .pointer("/_links/assignee/title")
        .and_then(Value::as_str)
        .map(str::to_owned);
    Ok(WorkItem {
        external_id: id,
        title: subject.to_owned(),
        plaesy_status: adapter.config().status_map.plaesy_for(&status_id),
        status_key: status_id,
        status_label,
        assignee,
    })
}

#[cfg(test)]
#[path = "openproject_test.rs"]
mod openproject_test;
