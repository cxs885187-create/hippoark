use axum::Router;

use crate::state::AppState;

pub mod agent_runs;
pub mod analytics;
pub mod assets;
pub mod auth;
pub mod consents;
pub mod events;
pub mod exports;
pub mod health;
pub mod memory;
pub mod recordings;
pub mod sessions;
pub mod subjects;
pub mod system;
pub mod transcripts;
pub mod withdrawals;

pub fn router() -> Router<AppState> {
    Router::new()
        .merge(health::router())
        .merge(auth::router())
        .merge(subjects::router())
        .merge(events::router())
        .merge(consents::router())
        .merge(sessions::router())
        .merge(recordings::router())
        .merge(transcripts::router())
        .merge(agent_runs::router())
        .merge(memory::router())
        .merge(assets::router())
        .merge(analytics::router())
        .merge(exports::router())
        .merge(withdrawals::router())
        .merge(system::router())
}
