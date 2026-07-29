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
    Router::new().route("/api/v1/memory", get(memory_index))
}

#[derive(Serialize)]
struct MemoryIndexResponse {
    ok: bool,
}

async fn memory_index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<MemoryIndexResponse>, ApiError> {
    require_researcher(&state, &headers)?;
    Ok(Json(MemoryIndexResponse { ok: true }))
}
