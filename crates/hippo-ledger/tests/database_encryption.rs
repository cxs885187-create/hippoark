mod support;

use std::fs;

use hippo_ledger::Ledger;
use hippo_secrets::TestKeySource;
use support::{TestLedger, test_master_key};

#[test]
fn ledger_is_encrypted_at_rest_and_rejects_the_wrong_key() {
    let ledger = TestLedger::new();
    let bytes = fs::read(ledger.path()).unwrap();

    assert_ne!(&bytes[..16], b"SQLite format 3\0");
    assert!(TestLedger::open_with_wrong_key(ledger.path()).is_err());
}

#[test]
fn sqlcipher_is_present_and_reports_a_nonempty_cipher_version() {
    let ledger = TestLedger::new();
    let connection = ledger.raw_connection();
    let cipher_version: String = connection
        .pragma_query_value(None, "cipher_version", |row| row.get(0))
        .unwrap();

    assert!(!cipher_version.trim().is_empty());
}

#[test]
fn reopening_with_the_correct_key_preserves_committed_data() {
    let ledger = TestLedger::new();
    let subject = ledger.insert_subject("subject-a");
    drop(ledger.reopen().unwrap());

    let subjects: i64 = ledger
        .raw_connection()
        .query_row(
            "SELECT COUNT(*) FROM subjects WHERE subject_id = ?1",
            [subject.as_str()],
            |row| row.get(0),
        )
        .unwrap();

    assert_eq!(subjects, 1);
}

#[test]
fn plaintext_sqlite_database_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("plaintext.db");
    let connection = rusqlite::Connection::open(&path).unwrap();
    connection
        .execute_batch("CREATE TABLE plaintext(value TEXT);")
        .unwrap();
    drop(connection);

    assert_eq!(&fs::read(&path).unwrap()[..16], b"SQLite format 3\0");
    assert!(Ledger::open(&path, &TestKeySource::new(test_master_key())).is_err());
}

#[test]
fn damaged_encrypted_database_is_rejected_by_validation() {
    let ledger = TestLedger::new();
    ledger.insert_subject("subject-a");
    let mut bytes = fs::read(ledger.path()).unwrap();
    let upper = bytes.len().min(1024);
    for byte in &mut bytes[100..upper] {
        *byte ^= 0x5a;
    }
    fs::write(ledger.path(), bytes).unwrap();

    assert!(ledger.reopen().is_err());
}

#[test]
fn an_empty_or_invalid_encrypted_file_is_rejected_without_reinitializing_it() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("damaged.db");
    let original = b"damaged encrypted database";
    fs::write(&path, original).unwrap();

    assert!(Ledger::open(&path, &TestKeySource::new(test_master_key())).is_err());
    assert_eq!(fs::read(path).unwrap(), original);
}

#[test]
fn an_existing_zero_length_database_is_rejected_instead_of_reinitialized() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("empty.db");
    fs::File::create(&path).unwrap();

    assert!(Ledger::open(&path, &TestKeySource::new(test_master_key())).is_err());
    assert_eq!(fs::metadata(path).unwrap().len(), 0);
}
