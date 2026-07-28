use rusqlite::{Connection, TransactionBehavior, params};
use sha2::{Digest, Sha256};

use crate::MemoryError;

const LATEST_MIGRATION_VERSION: i64 = 4;
const MIGRATIONS: &[(i64, &str)] = &[
    (1, include_str!("../migrations/0001_memory.sql")),
    (2, include_str!("../migrations/0002_retrieval.sql")),
    (3, include_str!("../migrations/0003_layering.sql")),
    (4, include_str!("../migrations/0004_retraction_rebuild.sql")),
];
const MIGRATION_TABLE: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER NOT NULL PRIMARY KEY,
    checksum TEXT NOT NULL,
    applied_at TEXT NOT NULL
);";

pub(crate) fn apply(connection: &mut Connection) -> Result<(), MemoryError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| MemoryError::Migration)?;
    transaction
        .execute_batch(MIGRATION_TABLE)
        .map_err(|_| MemoryError::Migration)?;
    let applied = read_applied(&transaction)?;
    if applied.len() > MIGRATIONS.len()
        || applied.iter().zip(MIGRATIONS).any(
            |((stored_version, stored_checksum), (compiled_version, source))| {
                stored_version != compiled_version || stored_checksum != &checksum(source)
            },
        )
    {
        return Err(MemoryError::Migration);
    }
    let user_version: i64 = transaction
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|_| MemoryError::Migration)?;
    let expected_applied_version = applied.last().map_or(0, |(version, _)| *version);
    if user_version != expected_applied_version {
        return Err(MemoryError::Migration);
    }
    for (version, source) in MIGRATIONS.iter().skip(applied.len()) {
        transaction
            .execute_batch(source)
            .map_err(|_| MemoryError::Migration)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations(version, checksum, applied_at) VALUES (?1, ?2, ?3)",
                params![version, checksum(source), chrono::Utc::now().to_rfc3339()],
            )
            .map_err(|_| MemoryError::Migration)?;
    }
    let user_version: i64 = transaction
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .map_err(|_| MemoryError::Migration)?;
    if user_version != LATEST_MIGRATION_VERSION
        || database_fingerprint(&transaction)? != compiled_fingerprint()?
    {
        return Err(MemoryError::Migration);
    }
    transaction.commit().map_err(|_| MemoryError::Migration)
}

fn read_applied(connection: &Connection) -> Result<Vec<(i64, String)>, MemoryError> {
    let mut statement = connection
        .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")
        .map_err(|_| MemoryError::Migration)?;
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(|_| MemoryError::Migration)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Migration)
}

fn compiled_fingerprint() -> Result<[u8; 32], MemoryError> {
    let reference = Connection::open_in_memory().map_err(|_| MemoryError::Migration)?;
    reference
        .execute_batch(MIGRATION_TABLE)
        .map_err(|_| MemoryError::Migration)?;
    for (_, source) in MIGRATIONS {
        reference
            .execute_batch(source)
            .map_err(|_| MemoryError::Migration)?;
    }
    database_fingerprint(&reference)
}

fn database_fingerprint(connection: &Connection) -> Result<[u8; 32], MemoryError> {
    let mut statement = connection
        .prepare(
            "SELECT type, name, tbl_name, sql FROM sqlite_schema
             WHERE name NOT GLOB 'sqlite_*' AND sql IS NOT NULL
             ORDER BY type, name, tbl_name, sql",
        )
        .map_err(|_| MemoryError::Migration)?;
    let definitions = statement
        .query_map([], |row| {
            Ok([
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ])
        })
        .map_err(|_| MemoryError::Migration)?;
    let mut hasher = Sha256::new();
    for definition in definitions {
        for field in definition.map_err(|_| MemoryError::Migration)? {
            hasher.update((field.len() as u64).to_le_bytes());
            hasher.update(field.as_bytes());
        }
    }
    Ok(hasher.finalize().into())
}

fn checksum(source: &str) -> String {
    hex(Sha256::digest(source.as_bytes()).as_slice())
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
