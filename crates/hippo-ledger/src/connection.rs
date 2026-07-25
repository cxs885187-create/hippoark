use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use hippo_secrets::DerivedKey;
use rusqlite::{Connection, OpenFlags};

use crate::{LedgerError, encryption, migrations};

pub(crate) fn open_and_validate(path: &Path, key: &DerivedKey) -> Result<Connection, LedgerError> {
    let existing_database = match fs::metadata(path) {
        Ok(metadata) if metadata.len() == 0 => return Err(LedgerError::InvalidDatabase),
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(_) => return Err(LedgerError::InvalidDatabase),
    };
    let mut connection = if existing_database {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
    } else {
        Connection::open(path)
    }
    .map_err(|_| LedgerError::InvalidDatabase)?;

    encryption::apply_key(&connection, key)?;
    encryption::require_sqlcipher(&connection)?;
    if existing_database {
        encryption::quick_check(&connection)?;
    }

    configure_startup(&connection)?;
    migrations::apply(&mut connection)?;
    if !existing_database {
        encryption::quick_check(&connection)?;
    }
    Ok(connection)
}

pub(crate) fn connect_ready(path: &Path, key: &DerivedKey) -> Result<Connection, LedgerError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.len() > 0 => {}
        Ok(_) => return Err(LedgerError::InvalidDatabase),
        Err(error) if error.kind() == ErrorKind::NotFound => {
            return Err(LedgerError::InvalidDatabase);
        }
        Err(_) => return Err(LedgerError::InvalidDatabase),
    }
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| LedgerError::InvalidDatabase)?;

    encryption::apply_key(&connection, key)?;
    encryption::require_sqlcipher(&connection)?;
    configure_connection_local(&connection)?;
    let journal_mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .map_err(|_| LedgerError::Database)?;
    if !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(LedgerError::Database);
    }
    Ok(connection)
}

fn configure_startup(connection: &Connection) -> Result<(), LedgerError> {
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| LedgerError::Database)?;
    let journal_mode: String = connection
        .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
        .map_err(|_| LedgerError::Database)?;
    if !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(LedgerError::Database);
    }
    configure_durability(connection)
}

fn configure_connection_local(connection: &Connection) -> Result<(), LedgerError> {
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| LedgerError::Database)?;
    configure_durability(connection)
}

fn configure_durability(connection: &Connection) -> Result<(), LedgerError> {
    connection
        .pragma_update(None, "synchronous", "FULL")
        .map_err(|_| LedgerError::Database)?;
    connection
        .busy_timeout(Duration::from_millis(5_000))
        .map_err(|_| LedgerError::Database)?;
    Ok(())
}
