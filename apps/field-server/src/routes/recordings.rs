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
    Router::new().route("/api/v1/recordings/raw-audio", get(raw_audio_index))
}

#[derive(Serialize)]
struct RawAudioIndexResponse {
    ok: bool,
}

async fn raw_audio_index(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<RawAudioIndexResponse>, ApiError> {
    require_researcher(&state, &headers)?;
    Ok(Json(RawAudioIndexResponse { ok: true }))
}
