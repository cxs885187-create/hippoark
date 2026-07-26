mod support;

use std::cell::Cell;
use std::fs;
use std::path::{Path, PathBuf};

use hippo_domain::SubjectId;
use hippo_ledger::{EvidenceRoot, FieldEvidence, FieldEvidenceError, RecordingChunkReadError};
use hippo_secrets::{KeySource, MasterKey, SecretError, TestKeySource};
use rusqlite::ffi;

const SUBJECT: &str = "subject-a";
const SESSION: &str = "session-a";

struct FieldFixture {
    _directory: tempfile::TempDir,
    ledger_path: PathBuf,
    evidence_root: PathBuf,
}

impl FieldFixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let ledger_path = directory.path().join("authoritative.db");
        let evidence_root =
            FieldEvidence::bootstrap_evidence_root(directory.path(), "evidence").unwrap();
        let evidence_root = evidence_root.path().to_path_buf();
        Self {
            _directory: directory,
            ledger_path,
            evidence_root,
        }
    }

    fn open(&self) -> FieldEvidence {
        FieldEvidence::open(
            &self.ledger_path,
            self.root_handle(),
            &TestKeySource::new(support::test_master_key()),
        )
        .unwrap()
    }

    fn root_handle(&self) -> EvidenceRoot {
        FieldEvidence::open_evidence_root(&self.evidence_root).unwrap()
    }

    fn start_session(&self, field: &FieldEvidence) -> SubjectId {
        let subject = SubjectId::parse(SUBJECT).unwrap();
        field.insert_subject(&subject).unwrap();
        field
            .start_recording_session(&subject, SESSION, "session-request-a")
            .unwrap();
        subject
    }

    fn object_path(&self, index: u64) -> PathBuf {
        support::evidence_object_path(&self.evidence_root, SUBJECT, SESSION, index)
    }

    fn committed_field(&self) -> (FieldEvidence, SubjectId) {
        let field = self.open();
        let subject = self.start_session(&field);
        field
            .commit_recording_chunk(&subject, SESSION, 0, b"committed-audio")
            .unwrap();
        (field, subject)
    }
}

#[cfg(windows)]
#[test]
fn bootstrap_token_holds_the_root_until_the_aggregate_consumes_it() {
    let directory = tempfile::tempdir().unwrap();
    let ledger_path = directory.path().join("authoritative.db");
    let root = FieldEvidence::bootstrap_evidence_root(directory.path(), "evidence").unwrap();
    let root_path = root.path().to_path_buf();
    let moved = directory.path().join("moved-evidence");

    assert!(fs::rename(&root_path, &moved).is_err());
    let field = FieldEvidence::open(
        &ledger_path,
        root,
        &TestKeySource::new(support::test_master_key()),
    )
    .unwrap();
    drop(field);
}

#[test]
fn aggregate_loads_the_master_key_once_and_owns_both_stores() {
    let fixture = FieldFixture::new();
    let source = SingleLoadKeySource::new(support::test_master_key());

    FieldEvidence::open(&fixture.ledger_path, fixture.root_handle(), &source).unwrap();

    assert_eq!(source.load_count(), 1);
}

#[test]
fn aggregate_reopens_only_with_the_persistently_bound_root_and_key() {
    let fixture = FieldFixture::new();
    drop(fixture.open());

    FieldEvidence::open(
        &fixture.ledger_path,
        fixture.root_handle(),
        &TestKeySource::new(support::test_master_key()),
    )
    .unwrap();

    let other_root =
        FieldEvidence::bootstrap_evidence_root(fixture._directory.path(), "other-evidence")
            .unwrap();
    assert!(matches!(
        FieldEvidence::open(
            &fixture.ledger_path,
            other_root,
            &TestKeySource::new(support::test_master_key()),
        ),
        Err(FieldEvidenceError::BindingMismatch)
    ));
    assert!(
        FieldEvidence::open(
            &fixture.ledger_path,
            fixture.root_handle(),
            &TestKeySource::new([0x99; 32]),
        )
        .is_err()
    );
}

#[test]
fn persisted_store_binding_is_a_singleton_and_is_immutable() {
    let fixture = FieldFixture::new();
    drop(fixture.open());
    let connection = support::open_raw_connection(&fixture.ledger_path);

    let binding = connection
        .query_row(
            "SELECT store_id, canonical_root_fingerprint, key_fingerprint
             FROM evidence_store_binding
             WHERE binding_id = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .unwrap();

    assert!(!binding.0.is_empty());
    assert!(!binding.1.is_empty());
    assert_eq!(binding.2.len(), 64);
    assert!(
        connection
            .execute(
                "UPDATE evidence_store_binding SET store_id = 'forged' WHERE binding_id = 1",
                [],
            )
            .is_err()
    );
    assert!(
        connection
            .execute(
                "DELETE FROM evidence_store_binding WHERE binding_id = 1",
                []
            )
            .is_err()
    );
}

#[test]
fn moving_a_bound_root_requires_a_future_controlled_restore_flow() {
    let fixture = FieldFixture::new();
    drop(fixture.open());
    let moved_root = fixture._directory.path().join("moved-evidence");
    fs::rename(&fixture.evidence_root, &moved_root).unwrap();

    let moved_root = FieldEvidence::open_evidence_root(&moved_root).unwrap();
    let result = FieldEvidence::open(
        &fixture.ledger_path,
        moved_root,
        &TestKeySource::new(support::test_master_key()),
    );

    assert!(matches!(result, Err(FieldEvidenceError::BindingMismatch)));
}

#[test]
fn replacing_a_root_at_the_same_canonical_path_is_rejected_by_store_id() {
    let fixture = FieldFixture::new();
    drop(fixture.open());
    let displaced = fixture._directory.path().join("displaced-evidence");
    fs::rename(&fixture.evidence_root, &displaced).unwrap();
    let replacement =
        FieldEvidence::bootstrap_evidence_root(fixture._directory.path(), "evidence").unwrap();
    assert_eq!(replacement.path(), fixture.evidence_root);

    let result = FieldEvidence::open(
        &fixture.ledger_path,
        replacement,
        &TestKeySource::new(support::test_master_key()),
    );

    assert!(matches!(result, Err(FieldEvidenceError::BindingMismatch)));
}

#[test]
fn key_fingerprint_drift_is_rejected_even_when_the_ledger_key_is_valid() {
    let fixture = FieldFixture::new();
    drop(fixture.open());
    let connection = support::open_raw_connection(&fixture.ledger_path);
    set_triggers_enabled(&connection, false);
    connection
        .execute(
            "UPDATE evidence_store_binding
             SET key_fingerprint = '0000000000000000000000000000000000000000000000000000000000000000'",
            [],
        )
        .unwrap();
    set_triggers_enabled(&connection, true);
    drop(connection);

    let result = FieldEvidence::open(
        &fixture.ledger_path,
        fixture.root_handle(),
        &TestKeySource::new(support::test_master_key()),
    );

    assert!(matches!(result, Err(FieldEvidenceError::BindingMismatch)));
}

fn set_triggers_enabled(connection: &rusqlite::Connection, enabled: bool) {
    let mut previous = 0;
    // SAFETY: the connection remains live and sqlite3_db_config writes one integer result.
    let result = unsafe {
        ffi::sqlite3_db_config(
            connection.handle(),
            ffi::SQLITE_DBCONFIG_ENABLE_TRIGGER,
            i32::from(enabled),
            &mut previous,
        )
    };
    assert_eq!(result, ffi::SQLITE_OK);
}

#[test]
fn authoritative_read_returns_only_committed_bound_evidence() {
    let fixture = FieldFixture::new();
    let field = fixture.open();
    let subject = fixture.start_session(&field);

    field
        .commit_recording_chunk(&subject, SESSION, 0, b"committed-audio")
        .unwrap();
    let stored = field.read_recording_chunk(&subject, SESSION, 0).unwrap();

    assert_eq!(stored.plaintext(), b"committed-audio");
}

#[test]
fn authoritative_read_rejects_non_committed_status() {
    let fixture = FieldFixture::new();
    let (field, subject) = fixture.committed_field();
    tamper_chunk_row(&fixture.ledger_path, "status = 'prepared'");

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::Integrity)));
}

#[test]
fn authoritative_read_rejects_object_name_drift() {
    let fixture = FieldFixture::new();
    let (field, subject) = fixture.committed_field();
    tamper_chunk_row(
        &fixture.ledger_path,
        "payload_json = json_set(
             payload_json,
             '$.object_name',
             'objects/subject-a/session-a/00000000000000000001.hpae'
         )",
    );

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::Integrity)));
}

#[test]
fn authoritative_read_rejects_plaintext_hash_drift() {
    let fixture = FieldFixture::new();
    let (field, subject) = fixture.committed_field();
    tamper_chunk_row(
        &fixture.ledger_path,
        "payload_json = json_set(
             payload_json,
             '$.plaintext_sha256',
             '0000000000000000000000000000000000000000000000000000000000000000'
         )",
    );

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::Integrity)));
}

#[test]
fn authoritative_read_rejects_plaintext_size_drift() {
    let fixture = FieldFixture::new();
    let (field, subject) = fixture.committed_field();
    tamper_chunk_row(
        &fixture.ledger_path,
        "payload_json = json_set(payload_json, '$.plaintext_size', 999)",
    );

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::Integrity)));
}

#[test]
fn authoritative_read_rejects_ciphertext_size_drift() {
    let fixture = FieldFixture::new();
    let (field, subject) = fixture.committed_field();
    tamper_chunk_row(
        &fixture.ledger_path,
        "payload_json = json_set(payload_json, '$.ciphertext_size', 999)",
    );

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::Integrity)));
}

#[test]
fn authoritative_read_reports_a_missing_committed_object() {
    let fixture = FieldFixture::new();
    let (field, subject) = fixture.committed_field();
    fs::remove_file(fixture.object_path(0)).unwrap();

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::NotFound)));
}

#[test]
fn untracked_object_file_is_not_readable_through_the_authoritative_api() {
    let fixture = FieldFixture::new();
    let field = fixture.open();
    let subject = fixture.start_session(&field);
    let object_path = fixture.object_path(0);
    fs::create_dir_all(object_path.parent().unwrap()).unwrap();
    fs::write(object_path, b"untracked-object").unwrap();

    let result = field.read_recording_chunk(&subject, SESSION, 0);

    assert!(matches!(result, Err(RecordingChunkReadError::NotFound)));
}

fn tamper_chunk_row(ledger_path: &Path, assignment: &str) {
    let connection = support::open_raw_connection(ledger_path);
    connection
        .execute_batch("DROP TRIGGER trg_recording_chunks_block_update;")
        .unwrap();
    connection
        .execute(
            &format!("UPDATE recording_chunks SET {assignment} WHERE sequence_number = 0"),
            [],
        )
        .unwrap();
    connection
        .execute_batch(
            "CREATE TRIGGER trg_recording_chunks_block_update
             BEFORE UPDATE ON recording_chunks
             BEGIN
                 SELECT RAISE(ABORT, 'recording_chunks is append-only');
             END;",
        )
        .unwrap();
}

struct SingleLoadKeySource {
    key: [u8; 32],
    load_count: Cell<usize>,
}

impl SingleLoadKeySource {
    fn new(key: [u8; 32]) -> Self {
        Self {
            key,
            load_count: Cell::new(0),
        }
    }

    fn load_count(&self) -> usize {
        self.load_count.get()
    }
}

impl KeySource for SingleLoadKeySource {
    fn load_or_create(&self) -> Result<MasterKey, SecretError> {
        let calls = self.load_count.get();
        self.load_count.set(calls + 1);
        if calls > 0 {
            return Err(SecretError::StorageIo);
        }
        TestKeySource::new(self.key).load_or_create()
    }
}
