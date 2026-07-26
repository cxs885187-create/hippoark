use std::fs::{self, OpenOptions};
use std::path::Path;

use super::support::{OTHER_MASTER_KEY, SESSION, TestEvidenceStore, recursive_files};
use crate::StoredChunk;
use crate::evidence_store::EvidenceStoreError as EvidenceError;
use zeroize::{Zeroize, ZeroizeOnDrop};

const MARKER: &[u8] = b"elder-secret-audio-marker";

#[test]
fn returned_plaintext_wrapper_has_a_zeroizing_drop_contract() {
    fn assert_sensitive<T: Zeroize + ZeroizeOnDrop>() {}

    assert_sensitive::<StoredChunk>();
}

#[test]
fn plaintext_audio_never_appears_anywhere_under_the_store() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, MARKER);

    for path in recursive_files(evidence.data_root()) {
        let bytes = fs::read(path).unwrap();
        assert!(!bytes.windows(MARKER.len()).any(|window| window == MARKER));
    }
}

#[test]
fn wrong_key_fails_authentication_without_returning_plaintext() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, MARKER);
    let wrong_key_store = evidence.open_with_evidence_key(OTHER_MASTER_KEY);

    let result = wrong_key_store.read_chunk(evidence.subject(), SESSION, 0);

    assert!(matches!(result, Err(EvidenceError::AuthenticationFailed)));
}

#[test]
fn tampered_ciphertext_fails_authentication() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, MARKER);
    let path = evidence.object_path(0);
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 0x80;
    fs::write(&path, bytes).unwrap();

    let result = evidence.store().read_chunk(evidence.subject(), SESSION, 0);

    assert!(matches!(result, Err(EvidenceError::AuthenticationFailed)));
}

#[test]
fn malformed_magic_version_and_truncated_objects_are_rejected() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, MARKER);
    let path = evidence.object_path(0);
    let original = fs::read(&path).unwrap();

    for malformed in [
        {
            let mut bytes = original.clone();
            bytes[0] ^= 1;
            bytes
        },
        {
            let mut bytes = original.clone();
            bytes[4] = 99;
            bytes
        },
        original[..original.len() - 1].to_vec(),
        original[..16].to_vec(),
        {
            let mut bytes = original.clone();
            bytes.push(0);
            bytes
        },
    ] {
        fs::write(&path, malformed).unwrap();
        let result = evidence.store().read_chunk(evidence.subject(), SESSION, 0);
        assert!(matches!(
            result,
            Err(EvidenceError::InvalidObject | EvidenceError::AuthenticationFailed)
        ));
    }
}

#[test]
fn separate_objects_never_reuse_a_nonce() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"same-plaintext");
    evidence.commit_chunk(1, b"same-plaintext");

    let first = fs::read(evidence.object_path(0)).unwrap();
    let second = fs::read(evidence.object_path(1)).unwrap();

    assert_ne!(&first[5..17], &second[5..17]);
    assert_ne!(first, second);
}

#[test]
fn ciphertext_cannot_be_swapped_between_object_identities() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"audio-zero");
    evidence.commit_chunk(1, b"audio-one");
    let zero_path = evidence.object_path(0);
    let one_path = evidence.object_path(1);
    let zero_bytes = fs::read(&zero_path).unwrap();
    let one_bytes = fs::read(&one_path).unwrap();
    fs::write(&zero_path, one_bytes).unwrap();
    fs::write(&one_path, zero_bytes).unwrap();

    for index in [0, 1] {
        assert!(matches!(
            evidence
                .store()
                .read_chunk(evidence.subject(), SESSION, index),
            Err(EvidenceError::AuthenticationFailed)
        ));
    }
}

#[test]
fn object_has_only_versioned_binary_header_nonce_and_ciphertext() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"short-audio");

    let bytes = fs::read(evidence.object_path(0)).unwrap();

    assert_eq!(&bytes[..4], b"HPAE");
    assert_eq!(bytes[4], 1);
    assert_eq!(bytes.len(), 4 + 1 + 12 + b"short-audio".len() + 16);
}

#[test]
fn maximum_sized_plaintext_can_be_read_back() {
    let evidence = TestEvidenceStore::new();
    let audio = vec![0x5a; 8 * 1024 * 1024];
    evidence.commit_chunk(0, &audio);

    let stored = evidence
        .store()
        .read_chunk(evidence.subject(), SESSION, 0)
        .unwrap();

    assert_eq!(stored.plaintext.as_slice(), audio);
}

#[test]
fn object_one_byte_above_the_ciphertext_limit_is_rejected() {
    let evidence = TestEvidenceStore::new();
    let audio = vec![0x5a; 8 * 1024 * 1024];
    evidence.commit_chunk(0, &audio);
    let path = evidence.object_path(0);
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    std::io::Write::write_all(&mut file, &[0]).unwrap();

    let result = evidence.store().read_chunk(evidence.subject(), SESSION, 0);

    assert!(matches!(result, Err(EvidenceError::ChunkTooLarge)));
}

#[test]
fn large_sparse_object_is_rejected_without_reading_its_logical_size() {
    let evidence = TestEvidenceStore::new();
    evidence.commit_chunk(0, b"short-audio");
    make_sparse_with_logical_size(&evidence.object_path(0), 256 * 1024 * 1024);

    let result = evidence.store().read_chunk(evidence.subject(), SESSION, 0);

    assert!(matches!(result, Err(EvidenceError::ChunkTooLarge)));
}

#[cfg(windows)]
fn make_sparse_with_logical_size(path: &Path, size: u64) {
    use std::os::windows::io::AsRawHandle;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;

    let file = OpenOptions::new().write(true).open(path).unwrap();
    let mut bytes_returned = 0;
    // SAFETY: the file handle remains open for the call and this control code has no buffers.
    let result = unsafe {
        DeviceIoControl(
            file.as_raw_handle().cast(),
            FSCTL_SET_SPARSE,
            null(),
            0,
            null_mut(),
            0,
            &mut bytes_returned,
            null_mut(),
        )
    };
    assert_ne!(result, 0, "test fixture must support sparse files");
    file.set_len(size).unwrap();
}

#[cfg(not(windows))]
fn make_sparse_with_logical_size(path: &Path, size: u64) {
    OpenOptions::new()
        .write(true)
        .open(path)
        .unwrap()
        .set_len(size)
        .unwrap();
}
