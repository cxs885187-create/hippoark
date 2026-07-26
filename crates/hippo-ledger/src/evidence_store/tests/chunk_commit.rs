use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;
use std::{path::Path, process::Command};

use crate::evidence_store::{EvidenceStore, EvidenceStoreError as EvidenceError};
use hippo_domain::SubjectId;

use super::support::{
    SESSION, SUBJECT, TEST_MASTER_KEY, TestEvidenceStore, evidence_key, open_store,
    prepare_and_publish, recursive_files,
};

#[test]
fn published_chunk_survives_store_reopen() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"audio-0");

    let reopened = evidence.reopen();

    assert_eq!(
        reopened
            .read_chunk(evidence.subject(), SESSION, 0)
            .unwrap()
            .plaintext
            .as_slice(),
        b"audio-0"
    );
}

#[test]
fn duplicate_object_with_different_hash_is_rejected() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"first");
    let mut conflicting = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"second")
        .unwrap();

    let result = evidence.store().publish_prepared(&mut conflicting);

    assert_eq!(result, Err(EvidenceError::IdempotencyConflict));
    assert!(
        recursive_files(evidence.root())
            .iter()
            .all(|path| !is_temp_file(path))
    );
}

#[test]
fn duplicate_object_with_same_hash_is_reconciled_without_rewriting() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"same-audio");
    let path = evidence.object_path(0);
    let first_object = fs::read(&path).unwrap();
    let mut duplicate = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"same-audio")
        .unwrap();

    let published = evidence.store().publish_prepared(&mut duplicate).unwrap();

    assert!(!published);
    assert_eq!(fs::read(path).unwrap(), first_object);
    assert!(
        recursive_files(evidence.root())
            .iter()
            .all(|path| !is_temp_file(path))
    );
}

#[test]
fn empty_audio_is_rejected_without_creating_an_object() {
    let evidence = TestEvidenceStore::new();

    let result = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"");

    assert!(matches!(result, Err(EvidenceError::EmptyAudio)));
    assert!(!evidence.root().join("objects").exists());
}

#[test]
fn oversized_audio_is_rejected_before_encryption() {
    let evidence = TestEvidenceStore::new();
    let audio = vec![0x5a; 8 * 1024 * 1024 + 1];

    let result = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, &audio);

    assert!(matches!(result, Err(EvidenceError::ChunkTooLarge)));
    assert!(!evidence.root().join("objects").exists());
}

#[test]
fn arbitrary_nonblank_raw_identities_are_encoded_as_safe_components() {
    let evidence = TestEvidenceStore::new();
    let long_id = "a".repeat(1024);
    for raw in [
        "..",
        ".",
        "a/b",
        "a\\b",
        "C:drive",
        "nul\0x",
        "老人 空格/斜杠",
        long_id.as_str(),
    ] {
        let subject = SubjectId::parse(raw).unwrap();
        let prepared = evidence
            .store()
            .prepare_recording_chunk(&subject, raw, 0, b"audio")
            .unwrap();
        let components = prepared.object_name().split('/').collect::<Vec<_>>();
        assert_eq!(components.len(), 4);
        assert_eq!(components[0], "objects");
        for component in &components[1..=2] {
            assert_eq!(component.len(), 64);
            assert!(
                component
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
            );
        }
        assert_ne!(components[1], components[2]);
        assert_ne!(components[1], raw);
        assert_ne!(components[2], raw);
    }

    for blank in ["", " \t\r\n"] {
        assert!(matches!(
            evidence
                .store()
                .prepare_recording_chunk(evidence.subject(), blank, 0, b"audio"),
            Err(EvidenceError::InvalidIdentity)
        ));
    }
}

#[test]
fn concurrent_identical_publications_share_one_object() {
    let evidence = TestEvidenceStore::new();
    let root = evidence.root().to_path_buf();
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|_| {
            let root = root.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                let store = open_store(&root, TEST_MASTER_KEY);
                let subject = SubjectId::parse(SUBJECT).unwrap();
                barrier.wait();
                prepare_and_publish(&store, &subject, SESSION, 0, b"same-audio").1
            })
        })
        .collect::<Vec<_>>();

    let outcomes = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();

    assert_eq!(outcomes.iter().filter(|published| **published).count(), 1);
    assert_eq!(
        recursive_files(evidence.root())
            .iter()
            .filter(|path| path.extension().is_some_and(|value| value == "hpae"))
            .count(),
        1
    );
    assert!(
        recursive_files(evidence.root())
            .iter()
            .all(|path| !is_temp_file(path))
    );
}

#[test]
fn concurrent_different_publications_have_one_hash_winner() {
    let evidence = TestEvidenceStore::new();
    let root = evidence.root().to_path_buf();
    let barrier = Arc::new(Barrier::new(8));
    let handles = (0..8)
        .map(|index| {
            let root = root.clone();
            let barrier = barrier.clone();
            thread::spawn(move || {
                let store = open_store(&root, TEST_MASTER_KEY);
                let subject = SubjectId::parse(SUBJECT).unwrap();
                let audio = if index % 2 == 0 {
                    b"candidate-a".as_slice()
                } else {
                    b"candidate-b".as_slice()
                };
                let mut prepared = store
                    .prepare_recording_chunk(&subject, SESSION, 0, audio)
                    .unwrap();
                let hash = prepared.plaintext_sha256().to_owned();
                barrier.wait();
                store.publish_prepared(&mut prepared).map(|_| hash)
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
        .cloned()
        .collect::<BTreeSet<_>>();

    assert_eq!(successful_hashes.len(), 1);
    assert!(results.iter().any(Result::is_ok));
    assert!(
        results
            .iter()
            .filter_map(|result| result.as_ref().err())
            .all(|error| matches!(error, EvidenceError::IdempotencyConflict))
    );
}

#[test]
fn dropping_a_successful_preparation_never_deletes_its_published_object() {
    let evidence = TestEvidenceStore::new();
    let mut prepared = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"audio")
        .unwrap();
    assert!(evidence.store().publish_prepared(&mut prepared).unwrap());

    drop(prepared);

    assert!(evidence.object_path(0).exists());
    assert_eq!(
        evidence
            .store()
            .read_chunk(evidence.subject(), SESSION, 0)
            .unwrap()
            .plaintext
            .as_slice(),
        b"audio"
    );
}

#[test]
fn object_directory_symlink_cannot_escape_the_store_root() {
    let evidence = TestEvidenceStore::new();
    let outside = tempfile::tempdir().unwrap();
    let object_path = evidence.object_path(0);
    let subject_link = object_path.parent().unwrap().parent().unwrap();
    let objects = subject_link.parent().unwrap();
    fs::create_dir_all(objects).unwrap();

    create_directory_link(outside.path(), subject_link);

    let result = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"audio");

    assert!(matches!(result, Err(EvidenceError::UnsafePath)));
    assert!(recursive_files(outside.path()).is_empty());
}

#[test]
fn recording_session_junction_cannot_escape_the_store_root() {
    let evidence = TestEvidenceStore::new();
    let outside = tempfile::tempdir().unwrap();
    let object_path = evidence.object_path(0);
    let session_link = object_path.parent().unwrap();
    let subject = session_link.parent().unwrap();
    fs::create_dir_all(subject).unwrap();
    create_directory_link(outside.path(), session_link);

    let result = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"audio");

    assert!(matches!(result, Err(EvidenceError::UnsafePath)));
    assert!(recursive_files(outside.path()).is_empty());
}

#[test]
fn evidence_root_must_be_explicitly_bootstrapped_before_open() {
    let directory = tempfile::tempdir().unwrap();
    let missing = directory.path().join("missing-evidence");

    let result = EvidenceStore::open(&missing, evidence_key(TEST_MASTER_KEY));

    assert!(matches!(result, Err(EvidenceError::NotFound)));
    assert!(!missing.exists());
}

#[test]
fn root_junction_is_rejected() {
    let directory = tempfile::tempdir().unwrap();
    let root = EvidenceStore::bootstrap_root(directory.path(), "real-evidence").unwrap();
    let junction = directory.path().join("junction-evidence");
    create_directory_link(&root, &junction);

    let result = EvidenceStore::open(&junction, evidence_key(TEST_MASTER_KEY));

    assert!(matches!(result, Err(EvidenceError::UnsafePath)));
}

#[test]
fn junction_in_a_root_ancestor_is_rejected() {
    let real_parent = tempfile::tempdir().unwrap();
    EvidenceStore::bootstrap_root(real_parent.path(), "evidence").unwrap();
    let alias_parent = tempfile::tempdir().unwrap();
    let ancestor_junction = alias_parent.path().join("linked-parent");
    create_directory_link(real_parent.path(), &ancestor_junction);

    let result = EvidenceStore::open(
        &ancestor_junction.join("evidence"),
        evidence_key(TEST_MASTER_KEY),
    );

    assert!(matches!(result, Err(EvidenceError::UnsafePath)));
}

#[cfg(windows)]
#[test]
fn open_store_handle_prevents_root_rename_for_its_lifetime() {
    let directory = tempfile::tempdir().unwrap();
    let root = EvidenceStore::bootstrap_root(directory.path(), "evidence").unwrap();
    let moved = directory.path().join("moved-evidence");
    let store = EvidenceStore::open(&root, evidence_key(TEST_MASTER_KEY)).unwrap();

    assert!(fs::rename(&root, &moved).is_err());
    drop(store);
    fs::rename(&root, &moved).unwrap();
}

#[cfg(windows)]
#[test]
fn prepared_chunk_handles_prevent_subject_and_session_swaps_until_drop() {
    let evidence = TestEvidenceStore::new();
    let mut prepared = evidence
        .store()
        .prepare_recording_chunk(evidence.subject(), SESSION, 0, b"audio")
        .unwrap();
    let object_path = evidence.object_path(0);
    let session = object_path.parent().unwrap();
    let subject = session.parent().unwrap();
    let moved_subject = evidence.root().join("objects").join("moved-subject");
    let moved_session = subject.join("moved-session");

    assert!(fs::rename(session, &moved_session).is_err());
    assert!(fs::rename(subject, &moved_subject).is_err());
    evidence.store().publish_prepared(&mut prepared).unwrap();
    drop(prepared);
    fs::rename(session, &moved_session).unwrap();
}

#[cfg(windows)]
fn create_directory_link(target: &Path, link: &Path) {
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "junction fixture failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn is_temp_file(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| name.contains(".tmp-"))
}

#[cfg(unix)]
fn create_directory_link(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}
