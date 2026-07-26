mod support;

use std::fs;

use hippo_memory::MemoryDatabase;
use hippo_secrets::{KeyPurpose, KeySource, TestKeySource, derive_key};
use rusqlite::ffi;
use support::{
    SyntheticMemoryAuthority, TEST_MASTER_KEY, TestMemory, open_raw_connection_with_bytes,
    open_raw_memory_connection,
};

#[test]
fn memory_database_is_encrypted_and_ledger_key_cannot_open_it() {
    let memory = TestMemory::new();
    let bytes = fs::read(memory.path()).unwrap();
    assert_ne!(&bytes[..16], b"SQLite format 3\0");

    let master = TestKeySource::new(TEST_MASTER_KEY)
        .load_or_create()
        .unwrap();
    let ledger_key = derive_key(&master, KeyPurpose::Ledger).unwrap();
    let connection = open_raw_connection_with_bytes(memory.path(), ledger_key.as_bytes());
    assert!(
        connection
            .query_row("SELECT COUNT(*) FROM sqlite_schema", [], |row| {
                row.get::<_, i64>(0)
            })
            .is_err()
    );
}

#[test]
fn correct_key_reopens_and_sqlcipher_reports_a_version() {
    let memory = TestMemory::new();
    drop(memory.reopen().unwrap());
    let connection = open_raw_memory_connection(memory.path());
    let cipher_version: String = connection
        .pragma_query_value(None, "cipher_version", |row| row.get(0))
        .unwrap();
    assert!(!cipher_version.trim().is_empty());
}

#[test]
fn wrong_raw_key_plaintext_empty_and_damaged_files_fail_closed() {
    let memory = TestMemory::new();
    assert!(
        MemoryDatabase::open(
            memory.path(),
            &TestKeySource::new([0x98; 32]),
            std::sync::Arc::new(SyntheticMemoryAuthority::default()),
        )
        .is_err()
    );

    let directory = tempfile::tempdir().unwrap();
    let plaintext = directory.path().join("plaintext.db");
    rusqlite::Connection::open(&plaintext)
        .unwrap()
        .execute_batch("CREATE TABLE plaintext(value TEXT);")
        .unwrap();
    assert!(
        MemoryDatabase::open(
            &plaintext,
            &TestKeySource::new(TEST_MASTER_KEY),
            std::sync::Arc::new(SyntheticMemoryAuthority::default()),
        )
        .is_err()
    );

    let empty = directory.path().join("empty.db");
    fs::File::create(&empty).unwrap();
    assert!(
        MemoryDatabase::open(
            &empty,
            &TestKeySource::new(TEST_MASTER_KEY),
            std::sync::Arc::new(SyntheticMemoryAuthority::default()),
        )
        .is_err()
    );

    let mut damaged = fs::read(memory.path()).unwrap();
    let upper = damaged.len().min(1024);
    for byte in &mut damaged[100..upper] {
        *byte ^= 0x5a;
    }
    fs::write(memory.path(), damaged).unwrap();
    assert!(memory.reopen().is_err());
}

#[test]
fn future_schema_checksum_drift_and_missing_required_objects_are_rejected() {
    let memory = TestMemory::new();
    let connection = open_raw_memory_connection(memory.path());
    connection
        .execute(
            "UPDATE schema_migrations SET version = 99 WHERE version = 1",
            [],
        )
        .unwrap();
    drop(connection);
    assert!(memory.reopen().is_err());

    let second = TestMemory::new();
    let connection = open_raw_memory_connection(second.path());
    connection
        .execute(
            "UPDATE schema_migrations SET checksum = 'drifted' WHERE version = 1",
            [],
        )
        .unwrap();
    drop(connection);
    assert!(second.reopen().is_err());

    let third = TestMemory::new();
    let connection = open_raw_memory_connection(third.path());
    connection
        .execute_batch("DROP TABLE memory_l3_profiles;")
        .unwrap();
    drop(connection);
    assert!(third.reopen().is_err());
}

#[test]
fn sqlcipher_key_is_applied_without_pragma_key_sql() {
    let source = include_str!("../src/connection.rs");
    assert!(source.contains("sqlite3_key_v2"));
    assert!(!source.contains("PRAGMA key"));
    assert!(!source.contains("HIPPO_MEMORY_KEY"));
    let _ = ffi::SQLITE_OK;
}
