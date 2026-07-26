#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use hippo_domain::SubjectId;
use hippo_evidence::{ChunkStatus, CommitReceipt, RecordingManifest};
use hippo_secrets::{DerivedKey, KeyPurpose, KeySource, TestKeySource, derive_key};

use crate::evidence_store::{EvidenceStore, ObjectIdentity};

pub const TEST_MASTER_KEY: [u8; 32] = [0x57; 32];
pub const OTHER_MASTER_KEY: [u8; 32] = [0xa3; 32];
pub const SUBJECT: &str = "subject-a";
pub const SESSION: &str = "session-a";

pub struct TestEvidenceStore {
    _directory: tempfile::TempDir,
    evidence_root: PathBuf,
    subject: SubjectId,
    store: EvidenceStore,
}

impl TestEvidenceStore {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let evidence_root = EvidenceStore::bootstrap_root(directory.path(), "evidence").unwrap();
        let subject = SubjectId::parse(SUBJECT).unwrap();
        let store = EvidenceStore::open(&evidence_root, evidence_key(TEST_MASTER_KEY)).unwrap();
        Self {
            _directory: directory,
            evidence_root,
            subject,
            store,
        }
    }

    pub fn store(&self) -> &EvidenceStore {
        &self.store
    }

    pub fn subject(&self) -> &SubjectId {
        &self.subject
    }

    pub fn root(&self) -> &Path {
        &self.evidence_root
    }

    pub fn data_root(&self) -> &Path {
        &self.evidence_root
    }

    pub fn commit_chunk(&self, index: u64, audio: &[u8]) -> CommitReceipt {
        prepare_and_publish(&self.store, &self.subject, SESSION, index, audio).0
    }

    pub fn reopen(&self) -> EvidenceStore {
        open_store(&self.evidence_root, TEST_MASTER_KEY)
    }

    pub fn open_with_evidence_key(&self, master_key: [u8; 32]) -> EvidenceStore {
        open_store(&self.evidence_root, master_key)
    }

    pub fn object_path(&self, index: u64) -> PathBuf {
        object_path(&self.evidence_root, SUBJECT, SESSION, index)
    }
}

pub fn prepare_and_publish(
    store: &EvidenceStore,
    subject: &SubjectId,
    session: &str,
    index: u64,
    audio: &[u8],
) -> (CommitReceipt, bool) {
    let mut prepared = store
        .prepare_recording_chunk(subject, session, index, audio)
        .unwrap();
    let receipt = CommitReceipt {
        manifest: RecordingManifest {
            plaintext_size: prepared.plaintext_size(),
            ciphertext_size: prepared.ciphertext_size(),
            plaintext_sha256: prepared.plaintext_sha256().to_owned(),
            committed_at: prepared.committed_at().to_owned(),
            status: ChunkStatus::Committed,
        },
    };
    let published = store.publish_prepared(&mut prepared).unwrap();
    (receipt, published)
}

pub fn open_store(root: &Path, master_key: [u8; 32]) -> EvidenceStore {
    EvidenceStore::open(root, evidence_key(master_key)).unwrap()
}

pub fn evidence_key(master_key: [u8; 32]) -> DerivedKey {
    let source = TestKeySource::new(master_key);
    let master = source.load_or_create().unwrap();
    derive_key(&master, KeyPurpose::Evidence).unwrap()
}

pub fn object_path(root: &Path, subject: &str, session: &str, index: u64) -> PathBuf {
    let subject = SubjectId::parse(subject).unwrap();
    root.join(
        ObjectIdentity::new(&subject, session, index)
            .unwrap()
            .relative_name(),
    )
}

pub fn recursive_files(root: &Path) -> Vec<PathBuf> {
    fn visit(path: &Path, files: &mut Vec<PathBuf>) {
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    visit(&path, files);
                } else {
                    files.push(path);
                }
            }
        }
    }

    let mut files = Vec::new();
    visit(root, &mut files);
    files
}
