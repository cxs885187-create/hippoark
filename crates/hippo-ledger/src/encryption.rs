use hippo_secrets::DerivedKey;
use rusqlite::{Connection, ffi};

use crate::LedgerError;

pub(crate) fn apply_key(connection: &Connection, key: &DerivedKey) -> Result<(), LedgerError> {
    let key_length =
        i32::try_from(key.as_bytes().len()).map_err(|_| LedgerError::KeyUnavailable)?;
    // SAFETY: the connection handle is valid for this call, "main" is NUL-terminated, and the
    // key pointer references key_length live bytes. SQLCipher copies the key before returning.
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
        Err(LedgerError::InvalidDatabase)
    }
}

pub(crate) fn require_sqlcipher(connection: &Connection) -> Result<(), LedgerError> {
    let version = connection
        .pragma_query_value(None, "cipher_version", |row| row.get::<_, String>(0))
        .map_err(|_| LedgerError::CipherUnavailable)?;
    if version.trim().is_empty() {
        Err(LedgerError::CipherUnavailable)
    } else {
        Ok(())
    }
}

pub(crate) fn quick_check(connection: &Connection) -> Result<(), LedgerError> {
    let mut statement = connection
        .prepare("PRAGMA quick_check")
        .map_err(|_| LedgerError::IntegrityCheckFailed)?;
    let mut rows = statement
        .query([])
        .map_err(|_| LedgerError::IntegrityCheckFailed)?;
    let mut saw_ok = false;
    while let Some(row) = rows.next().map_err(|_| LedgerError::IntegrityCheckFailed)? {
        let result = row
            .get::<_, String>(0)
            .map_err(|_| LedgerError::IntegrityCheckFailed)?;
        if result != "ok" || saw_ok {
            return Err(LedgerError::IntegrityCheckFailed);
        }
        saw_ok = true;
    }
    if saw_ok {
        Ok(())
    } else {
        Err(LedgerError::IntegrityCheckFailed)
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::{CStr, c_char, c_int, c_void};
    use std::ptr;

    use hippo_secrets::{KeyPurpose, KeySource, TestKeySource, derive_key};
    use rusqlite::{Connection, ffi};

    use super::apply_key;

    unsafe extern "C" fn deny_key_pragma(
        _context: *mut c_void,
        action: c_int,
        first_argument: *const c_char,
        _second_argument: *const c_char,
        _database: *const c_char,
        _trigger: *const c_char,
    ) -> c_int {
        if action != ffi::SQLITE_PRAGMA || first_argument.is_null() {
            return ffi::SQLITE_OK;
        }
        // SAFETY: SQLite provides a valid NUL-terminated argument for SQLITE_PRAGMA.
        let pragma = unsafe { CStr::from_ptr(first_argument) };
        if pragma.to_bytes().eq_ignore_ascii_case(b"key") {
            ffi::SQLITE_DENY
        } else {
            ffi::SQLITE_OK
        }
    }

    #[test]
    fn applying_a_key_does_not_execute_pragma_key_sql() {
        let source = TestKeySource::new([0x42; 32]);
        let master = source.load_or_create().unwrap();
        let key = derive_key(&master, KeyPurpose::Ledger).unwrap();
        let connection = Connection::open_in_memory().unwrap();
        // SAFETY: the callback has the required lifetime and signature, and the connection
        // remains alive until after apply_key returns.
        let result = unsafe {
            ffi::sqlite3_set_authorizer(connection.handle(), Some(deny_key_pragma), ptr::null_mut())
        };
        assert_eq!(result, ffi::SQLITE_OK);

        assert!(apply_key(&connection, &key).is_ok());
    }
}
