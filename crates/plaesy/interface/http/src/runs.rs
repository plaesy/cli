//! HTTP transport for the shared durable run execution port.

use crate::SharedRunExecutor;
use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use plaesy_domain_workflow::task_run::{CompletionOutcome, RunState};
use plaesy_service::{RunRequest, RunServiceError, RunSnapshot};
use serde::Deserialize;
use serde_json::{json, Value};
use tower_http::cors::CorsLayer;

const OWNER_HEADER: &str = "x-plaesy-owner";

#[derive(Debug, Deserialize)]
struct SubmitBody {
    project_id: String,
    task_id: String,
    run_id: String,
    session_id: String,
    idempotency_key: String,
    owner: String,
    max_attempts: u32,
    payload: Option<Value>,
}

/// Mounts the execution routes on a caller-provided application router.
pub fn run_router(executor: SharedRunExecutor) -> Router {
    run_router_with_cors(executor, &[])
}

/// Mounts execution routes with the server's exact-origin CORS policy.
pub fn run_router_with_cors(executor: SharedRunExecutor, origins: &[String]) -> Router {
    let allowed_origins = origins
        .iter()
        .filter_map(|origin| origin.parse().ok())
        .collect::<Vec<_>>();
    Router::new()
        .route("/v1/runs", post(submit))
        .route("/v1/runs/{task_id}/{run_id}", get(get_run))
        .route("/v1/runs/{task_id}/{run_id}/execute", post(execute))
        .route("/v1/runs/{task_id}/{run_id}/cancel", post(cancel))
        .with_state(executor)
        .layer(
            CorsLayer::new()
                .allow_origin(allowed_origins)
                .allow_methods([axum::http::Method::GET, axum::http::Method::POST])
                .allow_headers([
                    axum::http::header::CONTENT_TYPE,
                    axum::http::header::HeaderName::from_static(OWNER_HEADER),
                ]),
        )
}

async fn submit(
    State(executor): State<SharedRunExecutor>,
    Json(body): Json<SubmitBody>,
) -> Response {
    let request = RunRequest {
        project_id: body.project_id,
        task_id: body.task_id,
        run_id: body.run_id,
        session_id: body.session_id,
        idempotency_key: body.idempotency_key,
        owner: body.owner,
        max_attempts: body.max_attempts,
        payload: body.payload,
    };
    match executor.submit(request) {
        Ok(snapshot) => (StatusCode::CREATED, Json(snapshot_json(&snapshot))).into_response(),
        Err(error) => error_response(error),
    }
}

async fn get_run(
    State(executor): State<SharedRunExecutor>,
    Path((task_id, run_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Some(owner) = owner(&headers) else {
        return missing_owner();
    };
    match executor.get(&task_id, &run_id, owner) {
        Ok(snapshot) => Json(snapshot_json(&snapshot)).into_response(),
        Err(error) => error_response(error),
    }
}

async fn execute(
    State(executor): State<SharedRunExecutor>,
    Path((task_id, run_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Some(owner) = owner(&headers) else {
        return missing_owner();
    };
    match executor.execute(&task_id, &run_id, owner) {
        Ok(snapshot) => Json(snapshot_json(&snapshot)).into_response(),
        Err(error) => error_response(error),
    }
}

async fn cancel(
    State(executor): State<SharedRunExecutor>,
    Path((task_id, run_id)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let Some(owner) = owner(&headers) else {
        return missing_owner();
    };
    match executor.cancel(&task_id, &run_id, owner) {
        Ok(snapshot) => Json(snapshot_json(&snapshot)).into_response(),
        Err(error) => error_response(error),
    }
}

fn owner(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(OWNER_HEADER)?
        .to_str()
        .ok()
        .filter(|value| !value.is_empty())
}

fn missing_owner() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "x-plaesy-owner wajib diisi" })),
    )
        .into_response()
}

fn snapshot_json(snapshot: &RunSnapshot) -> Value {
    let state = match &snapshot.state {
        RunState::Queued => "queued",
        RunState::Running => "running",
        RunState::Succeeded { .. } => "succeeded",
        RunState::Failed { .. } => "failed",
        RunState::TimedOut => "timed_out",
        RunState::Cancelled => "cancelled",
        RunState::Interrupted => "interrupted",
        RunState::AmbiguousExternalOutcome { .. } => "ambiguous_external_outcome",
        RunState::SessionClosed => "session_closed",
        RunState::ExecutionCompleted { outcome } => match outcome {
            CompletionOutcome::Succeeded { .. } => "execution_completed",
            CompletionOutcome::Failed { .. } => "execution_failed",
            CompletionOutcome::Unknown { .. } => "execution_unknown",
        },
        RunState::WaitingForDeferredWork => "waiting_for_deferred_work",
        RunState::DeferredWorkSettled { .. } => "deferred_work_settled",
    };
    json!({
        "project_id": snapshot.project_id,
        "task_id": snapshot.task_id,
        "run_id": snapshot.run_id,
        "attempt": snapshot.attempt,
        "max_attempts": snapshot.max_attempts,
        "owner": snapshot.owner,
        "state": state,
        "evidence": snapshot.evidence,
    })
}

fn error_response(error: RunServiceError) -> Response {
    let status = match error {
        RunServiceError::InvalidRequest(_) => StatusCode::BAD_REQUEST,
        RunServiceError::NotFound(_) => StatusCode::NOT_FOUND,
        RunServiceError::Conflict(_) => StatusCode::CONFLICT,
        RunServiceError::Forbidden(_) => StatusCode::FORBIDDEN,
        RunServiceError::Backend(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    (status, Json(json!({ "error": error.to_string() }))).into_response()
}
