use axum::Json;
use axum::Router;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};

use crate::auth::{elder_set_cookie, find_elder_pairing_cookie};
use crate::error::ApiError;
use crate::routes::subjects::require_researcher;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/sessions/{session_id}/pairing-codes",
            post(create_pairing_code),
        )
        .route("/api/v1/elder/pairings/exchange", post(exchange_pairing))
        .route(
            "/api/v1/elder/sessions/{session_id}/status",
            get(elder_session_status),
        )
}

#[derive(Serialize)]
struct PairingCodeResponse {
    pairing_code: String,
}

async fn create_pairing_code(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<PairingCodeResponse>, ApiError> {
    require_researcher(&state, &headers)?;
    Ok(Json(PairingCodeResponse {
        pairing_code: state.sessions.create_pairing_code(session_id),
    }))
}

#[derive(Deserialize)]
struct ExchangePairingRequest {
    pairing_code: String,
}

#[derive(Serialize)]
struct ExchangePairingResponse {
    ok: bool,
}

async fn exchange_pairing(
    State(state): State<AppState>,
    Json(request): Json<ExchangePairingRequest>,
) -> Result<Response, ApiError> {
    let Some(token) = state.sessions.exchange_pairing_code(&request.pairing_code) else {
        return Err(ApiError::unauthorized());
    };

    Ok((
        [(header::SET_COOKIE, elder_set_cookie(&token))],
        Json(ExchangePairingResponse { ok: true }),
    )
        .into_response())
}

#[derive(Serialize)]
struct ElderSessionStatusResponse {
    session_id: String,
    paired: bool,
}

async fn elder_session_status(
    State(state): State<AppState>,
    Path(session_id): Path<String>,
    headers: HeaderMap,
) -> Result<Json<ElderSessionStatusResponse>, ApiError> {
    require_elder_session(&state, &headers, &session_id)?;
    Ok(Json(ElderSessionStatusResponse {
        session_id,
        paired: true,
    }))
}

fn require_elder_session(
    state: &AppState,
    headers: &HeaderMap,
    session_id: &str,
) -> Result<(), ApiError> {
    let Some(token) = find_elder_pairing_cookie(headers) else {
        return Err(ApiError::unauthorized());
    };
    let Some(elder_session) = state.sessions.get_elder_session(token) else {
        return Err(ApiError::unauthorized());
    };
    if elder_session.session_id != session_id {
        return Err(ApiError::unauthorized());
    }
    Ok(())
}
