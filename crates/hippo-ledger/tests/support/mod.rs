#![allow(dead_code)]

use std::path::{Path, PathBuf};

use hippo_domain::{ConsentScope, SubjectId};
use hippo_ledger::{FieldEvidence, Ledger, LedgerError, SessionRecord};
use hippo_secrets::{KeyPurpose, KeySource, TestKeySource, derive_key};
use rusqlite::{Connection, ffi};
use sha2::{Digest, Sha256};

const TEST_MASTER_KEY: [u8; 32] = [0x42; 32];
const SUBJECT_COMPONENT_DOMAIN: &[u8] = b"hippoark/evidence-path/subject/v1";
const SESSION_COMPONENT_DOMAIN: &[u8] = b"hippoark/evidence-path/session/v1";

pub struct TestLedger {
    _directory: tempfile::TempDir,
    path: PathBuf,
    evidence_root: PathBuf,
    ledger: Ledger,
    field: FieldEvidence,
}

impl TestLedger {
    pub fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("authoritative.db");
        let evidence_root_token =
            FieldEvidence::bootstrap_evidence_root(directory.path(), "evidence").unwrap();
        let evidence_root = evidence_root_token.path().to_path_buf();
        let ledger = Ledger::open(&path, &TestKeySource::new(TEST_MASTER_KEY)).unwrap();
        let field = FieldEvidence::open(
            &path,
            evidence_root_token,
            &TestKeySource::new(TEST_MASTER_KEY),
        )
        .unwrap();
        Self {
            _directory: directory,
            path,
            evidence_root,
            ledger,
            field,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }

    pub fn field(&self) -> &FieldEvidence {
        &self.field
    }

    pub fn evidence_root(&self) -> &Path {
        &self.evidence_root
    }

    pub fn object_path(&self, subject: &str, session: &str, index: u64) -> PathBuf {
        evidence_object_path(&self.evidence_root, subject, session, index)
    }

    pub fn raw_connection(&self) -> Connection {
        open_raw_connection(&self.path)
    }

    pub fn reopen(&self) -> Result<Ledger, LedgerError> {
        Ledger::open(&self.path, &TestKeySource::new(TEST_MASTER_KEY))
    }

    pub fn open_with_wrong_key(path: &Path) -> Result<Ledger, LedgerError> {
        Ledger::open(path, &TestKeySource::new([0x99; 32]))
    }

    pub fn insert_subject(&self, value: &str) -> SubjectId {
        let subject = SubjectId::parse(value).unwrap();
        self.ledger.insert_subject(&subject).unwrap();
        subject
    }

    pub fn insert_session(&self, subject: &SubjectId, request_id: &str) -> SessionRecord {
        self.ledger.insert_session(subject, request_id).unwrap()
    }

    pub fn list_sessions(&self, subject: &SubjectId) -> Vec<SessionRecord> {
        self.ledger.list_sessions(subject).unwrap()
    }

    pub fn confirm_consent(
        &self,
        subject: &SubjectId,
        scopes: &[ConsentScope],
        request_id: &str,
    ) -> Result<i64, LedgerError> {
        self.ledger.confirm_consent(subject, scopes, request_id)
    }

    pub fn consent_version_count(&self, subject: &SubjectId) -> i64 {
        self.ledger.consent_version_count(subject).unwrap()
    }

    pub fn scope_event_count(&self, subject: &SubjectId) -> i64 {
        self.ledger.scope_event_count(subject).unwrap()
    }

    pub fn audit_count(&self, subject: &SubjectId, event_type: &str) -> i64 {
        self.ledger.audit_count(subject, event_type).unwrap()
    }
}

pub fn test_master_key() -> [u8; 32] {
    TEST_MASTER_KEY
}

pub fn evidence_object_path(root: &Path, subject: &str, session: &str, index: u64) -> PathBuf {
    root.join("objects")
        .join(derive_identity_component(SUBJECT_COMPONENT_DOMAIN, subject))
        .join(derive_identity_component(SESSION_COMPONENT_DOMAIN, session))
        .join(format!("{index:020}.hpae"))
}

fn derive_identity_component(domain: &[u8], value: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update((value.len() as u64).to_le_bytes());
    hasher.update(value.as_bytes());
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn open_raw_connection(path: &Path) -> Connection {
    let source = TestKeySource::new(TEST_MASTER_KEY);
    let master_key = source.load_or_create().unwrap();
    let key = derive_key(&master_key, KeyPurpose::Ledger).unwrap();
    let connection = Connection::open(path).unwrap();
    // SAFETY: the connection handle and key buffer remain valid for the duration of the call.
    let result = unsafe {
        ffi::sqlite3_key_v2(
            connection.handle(),
            c"main".as_ptr(),
            key.as_bytes().as_ptr().cast(),
            i32::try_from(key.as_bytes().len()).unwrap(),
        )
    };
    assert_eq!(result, ffi::SQLITE_OK);
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .unwrap();
    connection
}

pub fn open_test_ledger(path: &Path) -> Ledger {
    Ledger::open(path, &TestKeySource::new(TEST_MASTER_KEY)).unwrap()
}

pub fn open_test_field(path: &Path, evidence_root: &Path) -> FieldEvidence {
    let evidence_root = FieldEvidence::open_evidence_root(evidence_root).unwrap();
    FieldEvidence::open(path, evidence_root, &TestKeySource::new(TEST_MASTER_KEY)).unwrap()
}
