use std::fs;
#[cfg(windows)]
use std::sync::{Arc, Barrier};

#[cfg(feature = "test-utils")]
use hippo_secrets::TestKeySource;
use hippo_secrets::{
    DpapiKeySource, KeyPurpose, KeySource, MasterKey, MemoryDatabaseKey, ProtectedBlob,
    RedactedArtifactStorageKey, RestrictedRawKey, ReviewApprovalStorageKey, derive_key,
    derive_memory_database_key, derive_redacted_artifact_storage_key, derive_restricted_raw_key,
    derive_review_approval_storage_key, protect_for_current_user, unprotect_for_current_user,
};

const MASTER_A: [u8; 32] = [0x11; 32];
const MASTER_B: [u8; 32] = [0x22; 32];

#[cfg(any(windows, feature = "test-utils"))]
#[test]
fn hkdf_outputs_are_deterministic_distinct_and_32_bytes() {
    let master = test_master_key(MASTER_A);

    let ledger = derive_key(&master, KeyPurpose::Ledger).unwrap();
    let memory = derive_key(&master, KeyPurpose::Memory).unwrap();
    let evidence = derive_key(&master, KeyPurpose::Evidence).unwrap();
    let memory_database = derive_memory_database_key(&master).unwrap();
    let restricted_raw = derive_restricted_raw_key(&master).unwrap();
    let artifact_storage = derive_redacted_artifact_storage_key(&master).unwrap();
    let approval_storage = derive_review_approval_storage_key(&master).unwrap();

    assert_eq!(KeyPurpose::Ledger.context(), b"hippo-ledger-v1");
    assert_eq!(KeyPurpose::Memory.context(), b"hippo-memory-v1");
    assert_eq!(KeyPurpose::Evidence.context(), b"hippo-evidence-v1");
    assert_eq!(RestrictedRawKey::context(), b"hippo-restricted-raw-v1");
    assert_eq!(
        RedactedArtifactStorageKey::context(),
        b"hippo-redacted-artifact-storage-v1"
    );
    assert_eq!(
        ReviewApprovalStorageKey::context(),
        b"hippo-review-approval-storage-v1"
    );
    assert_eq!(MemoryDatabaseKey::context(), b"hippo-memory-v1");
    assert_eq!(ledger.as_bytes().len(), 32);
    assert_eq!(memory.as_bytes().len(), 32);
    assert_eq!(evidence.as_bytes().len(), 32);
    assert_eq!(ledger, derive_key(&master, KeyPurpose::Ledger).unwrap());
    assert_ne!(ledger, memory);
    assert_ne!(ledger, evidence);
    assert_ne!(memory, evidence);
    assert_eq!(memory_database.as_bytes(), memory.as_bytes());
    assert_ne!(memory_database.as_bytes(), ledger.as_bytes());
    assert_ne!(restricted_raw.as_bytes(), ledger.as_bytes());
    assert_ne!(artifact_storage.as_bytes(), restricted_raw.as_bytes());
    assert_ne!(approval_storage.as_bytes(), restricted_raw.as_bytes());
    assert_ne!(artifact_storage.as_bytes(), approval_storage.as_bytes());
    assert_eq!(format!("{restricted_raw:?}"), "RestrictedRawKey(REDACTED)");
    assert_eq!(
        format!("{artifact_storage:?}"),
        "RedactedArtifactStorageKey(REDACTED)"
    );
    assert_eq!(
        format!("{approval_storage:?}"),
        "ReviewApprovalStorageKey(REDACTED)"
    );
    assert_eq!(
        format!("{memory_database:?}"),
        "MemoryDatabaseKey(REDACTED)"
    );
}

#[cfg(any(windows, feature = "test-utils"))]
#[test]
fn hkdf_output_changes_with_the_master_key() {
    let first = derive_key(&test_master_key(MASTER_A), KeyPurpose::Ledger).unwrap();
    let second = derive_key(&test_master_key(MASTER_B), KeyPurpose::Ledger).unwrap();

    assert_ne!(first, second);
}

#[test]
fn public_purpose_parser_rejects_empty_and_unknown_contexts() {
    assert!(KeyPurpose::try_from("").is_err());
    assert!(KeyPurpose::try_from("hippo-unknown-v1").is_err());
    assert_eq!(
        KeyPurpose::try_from("hippo-ledger-v1").unwrap(),
        KeyPurpose::Ledger
    );
    assert!(KeyPurpose::try_from("hippo-restricted-raw-v1").is_err());
}

#[cfg(feature = "test-utils")]
#[test]
fn explicit_test_key_source_returns_only_its_configured_key() {
    let source = TestKeySource::new(MASTER_A);
    let first = source.load_or_create().unwrap();
    let second = source.load_or_create().unwrap();

    assert_eq!(
        derive_key(&first, KeyPurpose::Ledger).unwrap(),
        derive_key(&second, KeyPurpose::Ledger).unwrap()
    );
}

#[cfg(windows)]
#[test]
fn dpapi_round_trip_uses_the_current_windows_user() {
    let master = test_master_key(MASTER_A);
    let protected = protect_for_current_user(&master).unwrap();
    let recovered = unprotect_for_current_user(&protected).unwrap();

    assert_eq!(
        derive_key(&master, KeyPurpose::Ledger).unwrap(),
        derive_key(&recovered, KeyPurpose::Ledger).unwrap()
    );
}

#[cfg(windows)]
#[test]
fn tampering_with_a_dpapi_blob_prevents_unsealing() {
    let master = test_master_key(MASTER_A);
    let protected = protect_for_current_user(&master).unwrap();
    let mut bytes = protected.as_bytes().to_vec();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x80;

    assert!(unprotect_for_current_user(&ProtectedBlob::new(bytes)).is_err());
}

#[cfg(all(windows, feature = "test-utils"))]
#[test]
fn protected_blob_does_not_contain_the_plaintext_master_key() {
    let master = TestKeySource::new(MASTER_A).load_or_create().unwrap();
    let protected = protect_for_current_user(&master).unwrap();

    assert!(
        !protected
            .as_bytes()
            .windows(MASTER_A.len())
            .any(|window| window == MASTER_A)
    );
}

#[cfg(windows)]
#[test]
fn production_key_store_creates_only_a_dpapi_blob_and_reloads_the_same_key() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("master-key.dpapi");
    let source = DpapiKeySource::new(&path);

    let first = source.load_or_create().unwrap();
    let file_bytes = fs::read(&path).unwrap();
    let second = source.load_or_create().unwrap();
    let stored = unprotect_for_current_user(&ProtectedBlob::new(file_bytes.clone())).unwrap();

    assert_ne!(file_bytes.len(), 32);
    assert_eq!(
        derive_key(&first, KeyPurpose::Ledger).unwrap(),
        derive_key(&second, KeyPurpose::Ledger).unwrap()
    );
    assert_eq!(
        derive_key(&first, KeyPurpose::Ledger).unwrap(),
        derive_key(&stored, KeyPurpose::Ledger).unwrap()
    );
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[cfg(windows)]
#[test]
fn concurrent_first_creation_publishes_one_key_without_temporary_files() {
    const THREADS: usize = 16;

    let directory = tempfile::tempdir().unwrap();
    let path = Arc::new(directory.path().join("master-key.dpapi"));
    let barrier = Arc::new(Barrier::new(THREADS));
    let handles = (0..THREADS)
        .map(|_| {
            let path = Arc::clone(&path);
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                barrier.wait();
                let master = DpapiKeySource::new(path.as_ref()).load_or_create().unwrap();
                derive_key(&master, KeyPurpose::Ledger).unwrap()
            })
        })
        .collect::<Vec<_>>();
    let keys = handles
        .into_iter()
        .map(|handle| handle.join().unwrap())
        .collect::<Vec<_>>();

    assert!(keys.windows(2).all(|pair| pair[0] == pair[1]));
    let entries = fs::read_dir(directory.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect::<Vec<_>>();
    assert_eq!(entries, vec!["master-key.dpapi"]);
}

#[cfg(windows)]
#[test]
fn windows_key_publication_is_write_through_and_never_replace_existing() {
    let implementation = include_str!("../src/dpapi.rs");

    assert!(implementation.contains("MoveFileExW("));
    assert!(implementation.contains("MOVEFILE_WRITE_THROUGH"));
    assert!(implementation.contains("FlushFileBuffers("));
    assert!(!implementation.contains("MOVEFILE_REPLACE_EXISTING"));
}

#[cfg(windows)]
#[test]
fn malformed_existing_key_blob_is_rejected_without_a_fallback() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("master-key.dpapi");
    fs::write(&path, b"not a DPAPI blob").unwrap();

    assert!(DpapiKeySource::new(path).load_or_create().is_err());
}

#[cfg(not(windows))]
#[test]
fn production_key_store_is_unsupported_off_windows() {
    let directory = tempfile::tempdir().unwrap();
    let source = DpapiKeySource::new(directory.path().join("master-key.dpapi"));

    assert!(source.load_or_create().is_err());
}

#[cfg(windows)]
fn test_master_key(_bytes: [u8; 32]) -> MasterKey {
    let directory = tempfile::tempdir().unwrap();
    DpapiKeySource::new(directory.path().join("test-master-key.dpapi"))
        .load_or_create()
        .unwrap()
}

#[cfg(all(not(windows), feature = "test-utils"))]
fn test_master_key(bytes: [u8; 32]) -> MasterKey {
    TestKeySource::new(bytes).load_or_create().unwrap()
}
