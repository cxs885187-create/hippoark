use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use serde::Serialize;

use crate::auth::find_researcher_cookie;
use crate::error::ApiError;
use crate::state::{AppState, SubjectSummary};

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/subjects", get(list_subjects))
}

#[derive(Serialize)]
struct SubjectsResponse {
    subjects: Vec<SubjectSummary>,
}

async fn list_subjects(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SubjectsResponse>, ApiError> {
    require_researcher(&state, &headers)?;
    Ok(Json(SubjectsResponse {
        subjects: state.ledger.list_subjects(),
    }))
}

pub(crate) fn require_researcher(state: &AppState, headers: &HeaderMap) -> Result<(), ApiError> {
    let Some(token) = find_researcher_cookie(headers) else {
        return Err(ApiError::unauthorized());
    };
    if state.sessions.get_researcher_session(token).is_none() {
        return Err(ApiError::unauthorized());
    }
    Ok(())
}
