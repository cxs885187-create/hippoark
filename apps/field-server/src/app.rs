use axum::Router;

use crate::{routes, state::AppState, static_assets};

pub fn build_router(state: AppState) -> Router {
    routes::router()
        .fallback(static_assets::serve_field_web_asset)
        .with_state(state)
}
