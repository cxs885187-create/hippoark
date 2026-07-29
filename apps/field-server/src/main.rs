#![forbid(unsafe_code)]

use hippo_field_server::{app::build_router, state::AppState};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let state = AppState::local_from_env()?;
    let listener = tokio::net::TcpListener::bind(&state.config.bind_addr).await?;
    axum::serve(listener, build_router(state))
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    if let Err(error) = tokio::signal::ctrl_c().await {
        eprintln!("failed to listen for shutdown signal: {error}");
    }
}
