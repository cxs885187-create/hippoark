use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use hippo_secrets::MemoryDatabaseKey;
use rusqlite::{Connection, OpenFlags, ffi};

use crate::{MemoryError, schema};

pub(crate) fn open_and_validate(
    path: &Path,
    key: &MemoryDatabaseKey,
) -> Result<Connection, MemoryError> {
    let existing = match fs::metadata(path) {
        Ok(metadata) if metadata.len() == 0 => return Err(MemoryError::InvalidDatabase),
        Ok(_) => true,
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(_) => return Err(MemoryError::InvalidDatabase),
    };
    let mut connection = if existing {
        Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_URI
                | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
    } else {
        Connection::open(path)
    }
    .map_err(|_| MemoryError::InvalidDatabase)?;

    apply_key(&connection, key)?;
    require_sqlcipher(&connection)?;
    if existing {
        quick_check(&connection)?;
    }
    configure_startup(&connection)?;
    schema::apply(&mut connection)?;
    if !existing {
        quick_check(&connection)?;
    }
    Ok(connection)
}

pub(crate) fn connect_ready(
    path: &Path,
    key: &MemoryDatabaseKey,
) -> Result<Connection, MemoryError> {
    match fs::metadata(path) {
        Ok(metadata) if metadata.len() > 0 => {}
        _ => return Err(MemoryError::InvalidDatabase),
    }
    let connection = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|_| MemoryError::InvalidDatabase)?;
    apply_key(&connection, key)?;
    require_sqlcipher(&connection)?;
    configure_local(&connection)?;
    let journal_mode: String = connection
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .map_err(|_| MemoryError::Database)?;
    if !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(MemoryError::Database);
    }
    Ok(connection)
}

fn apply_key(connection: &Connection, key: &MemoryDatabaseKey) -> Result<(), MemoryError> {
    let key_length =
        i32::try_from(key.as_bytes().len()).map_err(|_| MemoryError::KeyUnavailable)?;
    // SAFETY: the live connection and key bytes remain valid for this call; SQLCipher copies them.
    let result = unsafe {
        ffi::sqlite3_key_v2(
            connection.handle(),
            c"main".as_ptr(),
            key.as_bytes().as_ptr().cast(),
            key_length,
        )
    };
    if result == ffi::SQLITE_OK {
        Ok(())
    } else {
        Err(MemoryError::InvalidDatabase)
    }
}

fn require_sqlcipher(connection: &Connection) -> Result<(), MemoryError> {
    let version = connection
        .pragma_query_value(None, "cipher_version", |row| row.get::<_, String>(0))
        .map_err(|_| MemoryError::CipherUnavailable)?;
    if version.trim().is_empty() {
        Err(MemoryError::CipherUnavailable)
    } else {
        Ok(())
    }
}

fn quick_check(connection: &Connection) -> Result<(), MemoryError> {
    let mut statement = connection
        .prepare("PRAGMA quick_check")
        .map_err(|_| MemoryError::IntegrityCheckFailed)?;
    let mut rows = statement
        .query([])
        .map_err(|_| MemoryError::IntegrityCheckFailed)?;
    let mut saw_ok = false;
    while let Some(row) = rows.next().map_err(|_| MemoryError::IntegrityCheckFailed)? {
        let result = row
            .get::<_, String>(0)
            .map_err(|_| MemoryError::IntegrityCheckFailed)?;
        if result != "ok" || saw_ok {
            return Err(MemoryError::IntegrityCheckFailed);
        }
        saw_ok = true;
    }
    if saw_ok {
        Ok(())
    } else {
        Err(MemoryError::IntegrityCheckFailed)
    }
}

fn configure_startup(connection: &Connection) -> Result<(), MemoryError> {
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| MemoryError::Database)?;
    let journal_mode: String = connection
        .pragma_update_and_check(None, "journal_mode", "WAL", |row| row.get(0))
        .map_err(|_| MemoryError::Database)?;
    if !journal_mode.eq_ignore_ascii_case("wal") {
        return Err(MemoryError::Database);
    }
    configure_durability(connection)
}

fn configure_local(connection: &Connection) -> Result<(), MemoryError> {
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .map_err(|_| MemoryError::Database)?;
    configure_durability(connection)
}

fn configure_durability(connection: &Connection) -> Result<(), MemoryError> {
    connection
        .pragma_update(None, "synchronous", "FULL")
        .map_err(|_| MemoryError::Database)?;
    connection
        .busy_timeout(Duration::from_secs(5))
        .map_err(|_| MemoryError::Database)
}
