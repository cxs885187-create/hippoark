use axum::Router;

use crate::{routes, state::AppState};

pub fn build_router(state: AppState) -> Router {
    routes::router().with_state(state)
}
