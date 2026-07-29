use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::http::header;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use serde::{Deserialize, Serialize};

use crate::auth::researcher_set_cookie;
use crate::error::ApiError;
use crate::state::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/api/v1/auth/login", post(login))
}

#[derive(Deserialize)]
struct LoginRequest {
    researcher_id: String,
    password: String,
}

#[derive(Serialize)]
struct LoginResponse {
    ok: bool,
    researcher_id: String,
}

async fn login(
    State(state): State<AppState>,
    Json(request): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let Some(credentials) = state
        .researcher_credentials
        .iter()
        .find(|credentials| credentials.researcher_id == request.researcher_id)
    else {
        return Err(ApiError::unauthorized());
    };

    if !credentials.verify(&request.password) {
        return Err(ApiError::unauthorized());
    }

    let token = state
        .sessions
        .create_researcher_session(credentials.researcher_id.clone());
    let response = (
        [(header::SET_COOKIE, researcher_set_cookie(&token))],
        Json(LoginResponse {
            ok: true,
            researcher_id: credentials.researcher_id.clone(),
        }),
    )
        .into_response();
    Ok(response)
}
