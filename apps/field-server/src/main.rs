#![forbid(unsafe_code)]

use hippo_field_server::{launcher, openapi};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    if std::env::args().any(|argument| argument == "--print-openapi") {
        println!("{}", openapi::document_json());
        return Ok(());
    }

    launcher::run_from_env().await
}
