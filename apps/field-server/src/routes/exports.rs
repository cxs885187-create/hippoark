use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::routing::get;
use serde::Serialize;

use crate::error::ApiError;
use crate::routes::subjects::require_researcher;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/exports", get(exports_index))
}

#[derive(Serialize)]
struct ExportsIndexResponse {
    ok: bool,
}

async fn exports_index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<ExportsIndexResponse>, ApiError> {
    require_researcher(&state, &headers)?;
    Ok(Json(ExportsIndexResponse { ok: true }))
}
