#![forbid(unsafe_code)]

mod legacy_schema;
mod mapping;
mod report;

pub use mapping::{migrate_fixture, migrate_legacy_poc, InMemoryTarget};
pub use report::{
    write_reports, AudioReport, CountPair, MigrationReport, QuarantineItem, ReportFiles,
};

#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    #[error("legacy database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
    #[error("report serialization error: {0}")]
    Json(#[from] serde_json::Error),
}
