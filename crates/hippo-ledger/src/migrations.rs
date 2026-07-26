use rusqlite::{Connection, TransactionBehavior, params};
use sha2::{Digest, Sha256};

use crate::LedgerError;

struct Migration {
    version: i64,
    source: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        source: include_str!("../migrations/0001_core.sql"),
    },
    Migration {
        version: 2,
        source: include_str!("../migrations/0002_evidence_storage.sql"),
    },
];
const MIGRATION_TABLE: &str = "CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER NOT NULL PRIMARY KEY,
    checksum TEXT NOT NULL,
    applied_at TEXT NOT NULL
);";

pub(crate) fn apply(connection: &mut Connection) -> Result<(), LedgerError> {
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| LedgerError::Migration)?;
    transaction
        .execute_batch(MIGRATION_TABLE)
        .map_err(|_| LedgerError::Migration)?;
    let applied = read_applied_migrations(&transaction)?;
    if applied.len() > MIGRATIONS.len() {
        return Err(LedgerError::Migration);
    }
    for (index, (version, checksum)) in applied.iter().enumerate() {
        let expected = MIGRATIONS.get(index).ok_or(LedgerError::Migration)?;
        if *version != expected.version || checksum != &migration_source_checksum(expected.source) {
            return Err(LedgerError::Migration);
        }
    }
    for migration in MIGRATIONS.iter().skip(applied.len()) {
        transaction
            .execute_batch(migration.source)
            .map_err(|_| LedgerError::Migration)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations(version, checksum, applied_at)
                 VALUES (?1, ?2, ?3)",
                params![
                    migration.version,
                    migration_source_checksum(migration.source),
                    chrono::Utc::now().to_rfc3339()
                ],
            )
            .map_err(|_| LedgerError::Migration)?;
    }

    let expected = compiled_schema_fingerprint()?;
    let actual = database_schema_fingerprint(&transaction)?;
    if actual != expected {
        return Err(LedgerError::Migration);
    }
    transaction.commit().map_err(|_| LedgerError::Migration)
}

fn read_applied_migrations(connection: &Connection) -> Result<Vec<(i64, String)>, LedgerError> {
    let mut statement = connection
        .prepare("SELECT version, checksum FROM schema_migrations ORDER BY version")
        .map_err(|_| LedgerError::Migration)?;
    statement
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|_| LedgerError::Migration)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| LedgerError::Migration)
}

fn migration_source_checksum(source: &str) -> String {
    hex_digest(Sha256::digest(source.as_bytes()).as_slice())
}

fn compiled_schema_fingerprint() -> Result<[u8; 32], LedgerError> {
    let reference = Connection::open_in_memory().map_err(|_| LedgerError::Migration)?;
    reference
        .execute_batch(MIGRATION_TABLE)
        .map_err(|_| LedgerError::Migration)?;
    for migration in MIGRATIONS {
        reference
            .execute_batch(migration.source)
            .map_err(|_| LedgerError::Migration)?;
    }
    database_schema_fingerprint(&reference)
}

fn database_schema_fingerprint(connection: &Connection) -> Result<[u8; 32], LedgerError> {
    let mut statement = connection
        .prepare(
            "SELECT type, name, tbl_name, sql
             FROM sqlite_schema
             WHERE name NOT GLOB 'sqlite_*' AND sql IS NOT NULL
             ORDER BY type, name, tbl_name, sql",
        )
        .map_err(|_| LedgerError::Migration)?;
    let definitions = statement
        .query_map([], |row| {
            Ok([
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
            ])
        })
        .map_err(|_| LedgerError::Migration)?;
    let mut hasher = Sha256::new();
    for definition in definitions {
        for field in definition.map_err(|_| LedgerError::Migration)? {
            hasher.update((field.len() as u64).to_le_bytes());
            hasher.update(field.as_bytes());
        }
    }
    Ok(hasher.finalize().into())
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
