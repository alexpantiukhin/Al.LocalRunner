use crate::guard::{data_error, AppState};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use lr_abstractions::{CancelRequest, DataSource};
use lr_core::JobId;
use serde::Deserialize;
use std::sync::Arc;

const REASON_MAX: usize = 200;

#[derive(Deserialize)]
pub(crate) struct CancelBody {
    job: String,
    reason: Option<String>,
}

fn request<D>(state: &AppState<D>, reason: Option<String>) -> CancelRequest {
    let reason = reason
        .map(|r| {
            r.chars()
                .map(|c| if c.is_control() { ' ' } else { c })
                .collect::<String>()
                .trim()
                .chars()
                .take(REASON_MAX)
                .collect::<String>()
        })
        .filter(|r| !r.is_empty());
    CancelRequest {
        actor: format!("dashboard:{}", state.user),
        reason,
    }
}

fn forged() -> Response {
    (StatusCode::FORBIDDEN, "missing anti-forgery header").into_response()
}

/// Cancels one job (spec 9.4): `POST` with the anti-forgery header; counts as `--force` and is
/// recorded as `dashboard:<OS user>` with the reason from the dialog.
pub(crate) async fn cancel<D>(
    State(state): State<Arc<AppState<D>>>,
    headers: HeaderMap,
    Json(body): Json<CancelBody>,
) -> Response
where
    D: DataSource + 'static,
{
    if !state.csrf_ok(&headers) {
        return forged();
    }
    let req = request(&state, body.reason);
    match state.source.cancel(&JobId(body.job), req).await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => data_error(&e),
    }
}
