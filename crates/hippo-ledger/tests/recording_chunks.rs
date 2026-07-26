mod support;

use std::collections::BTreeSet;
use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;

use hippo_domain::SubjectId;
use hippo_evidence::EvidenceError;
use hippo_ledger::{LedgerError, RecordingChunkCommitError};
use support::TestLedger;

const SUBJECT: &str = "subject-a";
const SESSION: &str = "session-a";

fn start_session(test: &TestLedger) -> SubjectId {
    let subject = test.insert_subject(SUBJECT);
    test.field()
        .start_recording_session(&subject, SESSION, "session-request-a")
        .unwrap();
    subject
}

#[test]
fn recording_session_id_accepts_arbitrary_nonblank_text() {
    let long_id = "a".repeat(1024);
    for (index, valid) in [
        ".",
        "..",
        "a/b",
        "a\\b",
        "C:drive",
        "会话 空格/斜杠",
        long_id.as_str(),
    ]
    .into_iter()
    .enumerate()
    {
        let test = TestLedger::new();
        let subject = test.insert_subject(SUBJECT);
        let record = test
            .field()
            .start_recording_session(&subject, valid, &format!("session-request-{index}"))
            .unwrap();
        assert_eq!(record.recording_session_id, valid);
    }

    for invalid in ["", " \t\r\n"] {
        let test = TestLedger::new();
        let subject = test.insert_subject(SUBJECT);
        assert!(matches!(
            test.field()
                .start_recording_session(&subject, invalid, "session-request-invalid"),
            Err(LedgerError::InvalidRequest)
        ));
    }
}

#[test]
fn public_commit_api_creates_an_encrypted_object_before_the_authoritative_fact() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    test.field()
        .commit_recording_chunk(&subject, SESSION, 0, b"audio")
        .unwrap();

    assert!(test.object_path(SUBJECT, SESSION, 0).is_file());
    assert_eq!(test.field().recording_chunk_count(&subject).unwrap(), 1);
}

#[test]
fn recording_chunk_transaction_is_idempotent_by_subject_session_index_and_hash() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    let first = test
        .field()
        .commit_recording_chunk(&subject, SESSION, 0, b"same-audio")
        .unwrap();
    let first_object = fs::read(test.object_path(SUBJECT, SESSION, 0)).unwrap();
    let second = test
        .field()
        .commit_recording_chunk(&subject, SESSION, 0, b"same-audio")
        .unwrap();

    assert_eq!(second, first);
    assert_eq!(
        fs::read(test.object_path(SUBJECT, SESSION, 0)).unwrap(),
        first_object
    );
    assert_eq!(test.field().recording_chunk_count(&subject).unwrap(), 1);
}

#[test]
fn recording_chunk_transaction_rejects_a_different_hash_before_publication() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    test.field()
        .commit_recording_chunk(&subject, SESSION, 0, b"first")
        .unwrap();
    let first_object = fs::read(test.object_path(SUBJECT, SESSION, 0)).unwrap();

    let result = test
        .field()
        .commit_recording_chunk(&subject, SESSION, 0, b"second");

    assert!(matches!(
        result,
        Err(RecordingChunkCommitError::Ledger(
            LedgerError::IdempotencyConflict
        ))
    ));
    assert_eq!(
        fs::read(test.object_path(SUBJECT, SESSION, 0)).unwrap(),
        first_object
    );
}

#[test]
fn committed_chunk_survives_ledger_and_store_reopen() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    test.field()
        .commit_recording_chunk(&subject, SESSION, 0, b"audio-0")
        .unwrap();

    let reopened = support::open_test_field(test.path(), test.evidence_root());
    let replay = reopened
        .commit_recording_chunk(&subject, SESSION, 0, b"audio-0")
        .unwrap();
    let stored = reopened.read_recording_chunk(&subject, SESSION, 0).unwrap();

    assert_eq!(stored.plaintext(), b"audio-0");
    assert_eq!(stored.ciphertext_size(), replay.manifest.ciphertext_size);
}

#[test]
fn published_orphan_is_reconciled_into_a_new_ledger_without_rewriting() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    test.field()
        .commit_recording_chunk(&subject, SESSION, 0, b"orphan-audio")
        .unwrap();
    let original_object = fs::read(test.object_path(SUBJECT, SESSION, 0)).unwrap();
    let recovery_path = test.path().with_file_name("recovery.db");
    let recovery = support::open_test_field(&recovery_path, test.evidence_root());
    recovery.insert_subject(&subject).unwrap();
    recovery
        .start_recording_session(&subject, SESSION, "recovery-session")
        .unwrap();

    recovery
        .commit_recording_chunk(&subject, SESSION, 0, b"orphan-audio")
        .unwrap();

    assert_eq!(
        fs::read(test.object_path(SUBJECT, SESSION, 0)).unwrap(),
        original_object
    );
    assert_eq!(recovery.recording_chunk_count(&subject).unwrap(), 1);
}

#[test]
fn invalid_audio_never_creates_an_object_or_fact() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    let empty = test
        .field()
        .commit_recording_chunk(&subject, SESSION, 0, b"");
    let oversized_audio = vec![0x5a; 8 * 1024 * 1024 + 1];
    let oversized = test
        .field()
        .commit_recording_chunk(&subject, SESSION, 0, &oversized_audio);

    assert!(matches!(
        empty,
        Err(RecordingChunkCommitError::Evidence(
            EvidenceError::EmptyAudio
        ))
    ));
    assert!(matches!(
        oversized,
        Err(RecordingChunkCommitError::Evidence(
            EvidenceError::ChunkTooLarge
        ))
    ));
    assert!(!test.object_path(SUBJECT, SESSION, 0).exists());
    assert_eq!(test.field().recording_chunk_count(&subject).unwrap(), 0);
}

#[test]
fn concurrent_identical_commits_share_one_object_and_one_fact() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    let field = Arc::new(support::open_test_field(test.path(), test.evidence_root()));
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|_| {
            let subject = subject.clone();
            let field = Arc::clone(&field);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                field.commit_recording_chunk(&subject, SESSION, 0, b"same-concurrent-audio")
            })
        })
        .collect::<Vec<_>>();

    let receipts = handles
        .into_iter()
        .map(|handle| handle.join().unwrap().unwrap())
        .collect::<Vec<_>>();

    assert!(receipts.iter().all(|receipt| receipt == &receipts[0]));
    assert_eq!(field.recording_chunk_count(&subject).unwrap(), 1);
    let stored = field.read_recording_chunk(&subject, SESSION, 0).unwrap();
    let record = field
        .find_recording_chunk(&subject, SESSION, 0)
        .unwrap()
        .unwrap();
    assert_eq!(stored.plaintext(), b"same-concurrent-audio");
    assert_eq!(
        record.plaintext_sha256,
        receipts[0].manifest.plaintext_sha256
    );
    assert_eq!(record.plaintext_size, stored.plaintext().len() as u64);
    assert_eq!(record.ciphertext_size, stored.ciphertext_size());
    let session_directory = test.object_path(SUBJECT, SESSION, 0);
    let session_directory = session_directory.parent().unwrap();
    assert_eq!(
        fs::read_dir(session_directory)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry
                .path()
                .extension()
                .is_some_and(|value| value == "hpae"))
            .count(),
        1
    );
}

#[test]
fn concurrent_different_commits_have_one_hash_winner_and_one_fact() {
    let test = TestLedger::new();
    let subject = start_session(&test);
    let field = Arc::new(support::open_test_field(test.path(), test.evidence_root()));
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|index| {
            let subject = subject.clone();
            let field = Arc::clone(&field);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                let audio = if index % 2 == 0 {
                    b"candidate-a".as_slice()
                } else {
                    b"candidate-b".as_slice()
                };
                barrier.wait();
                field.commit_recording_chunk(&subject, SESSION, 0, audio)
            })
        })
        .collect::<Vec<_>>();

    let results = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();
    let successful_hashes = results
        .iter()
        .filter_map(|result| result.as_ref().ok())
        .map(|receipt| receipt.manifest.plaintext_sha256.clone())
        .collect::<BTreeSet<_>>();

    assert_eq!(successful_hashes.len(), 1);
    assert!(results.iter().any(Result::is_ok));
    assert!(
        results
            .iter()
            .filter_map(|result| result.as_ref().err())
            .all(|error| matches!(
                error,
                RecordingChunkCommitError::Ledger(LedgerError::IdempotencyConflict)
            ))
    );
    assert_eq!(field.recording_chunk_count(&subject).unwrap(), 1);
    let stored = field.read_recording_chunk(&subject, SESSION, 0).unwrap();
    let record = field
        .find_recording_chunk(&subject, SESSION, 0)
        .unwrap()
        .unwrap();
    assert!(matches!(
        stored.plaintext(),
        b"candidate-a" | b"candidate-b"
    ));
    assert_eq!(
        Some(&record.plaintext_sha256),
        successful_hashes.iter().next()
    );
    assert_eq!(record.plaintext_size, stored.plaintext().len() as u64);
    assert_eq!(record.ciphertext_size, stored.ciphertext_size());
}

#[test]
fn failed_insert_leaves_an_encrypted_orphan_that_an_identical_retry_reconciles() {
    let test = TestLedger::new();
    let subject = test.insert_subject(SUBJECT);
    test.ledger()
        .start_recording_session(&subject, SESSION, "session-request-a")
        .unwrap();
    let raw = test.raw_connection();
    raw.execute_batch(
        "CREATE TRIGGER test_fail_recording_chunk_insert
         BEFORE INSERT ON recording_chunks
         BEGIN
             SELECT RAISE(ABORT, 'injected recording chunk failure');
         END;",
    )
    .unwrap();
    let marker = b"orphan-secret-audio-marker";

    let failed = test
        .field()
        .commit_recording_chunk(&subject, SESSION, 0, marker);

    assert!(matches!(
        failed,
        Err(RecordingChunkCommitError::Ledger(LedgerError::Database))
    ));
    assert_eq!(test.field().recording_chunk_count(&subject).unwrap(), 0);
    let object_path = test.object_path(SUBJECT, SESSION, 0);
    let orphan = fs::read(&object_path).unwrap();
    assert!(!orphan.windows(marker.len()).any(|window| window == marker));

    raw.execute_batch("DROP TRIGGER test_fail_recording_chunk_insert;")
        .unwrap();
    test.field()
        .commit_recording_chunk(&subject, SESSION, 0, marker)
        .unwrap();

    assert_eq!(fs::read(&object_path).unwrap(), orphan);
    assert_eq!(test.field().recording_chunk_count(&subject).unwrap(), 1);
    assert_eq!(
        test.field()
            .read_recording_chunk(&subject, SESSION, 0)
            .unwrap()
            .plaintext(),
        marker
    );
}
