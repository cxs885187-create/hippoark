mod audit_repository;
mod connection;
mod consent_repository;
mod encryption;
mod evidence_binding;
mod evidence_store;
mod migrations;
mod recording_repository;
mod subject_repository;

use std::fmt;
use std::path::{Path, PathBuf};

use hippo_domain::{ConsentScope, SubjectId};
use hippo_evidence::{ChunkStatus, CommitReceipt, RecordingManifest, SensitiveBytes};
use hippo_secrets::{DerivedKey, KeyPurpose, KeySource, derive_key};
use sha2::{Digest, Sha256};
use thiserror::Error;
use zeroize::{Zeroize, ZeroizeOnDrop};

use audit_repository::AuditRepository;
use consent_repository::ConsentRepository;
use evidence_binding::EvidenceBindingError;
use evidence_store::{DirectoryGuard, EvidenceStore, EvidenceStoreError};
use recording_repository::RecordingRepository;
pub use recording_repository::{
    RecordingChunkCommitError, RecordingChunkRecord, RecordingSessionRecord,
};
pub use subject_repository::SessionRecord;
use subject_repository::SubjectRepository;

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum LedgerError {
    #[error("ledger key is unavailable")]
    KeyUnavailable,
    #[error("SQLCipher is unavailable")]
    CipherUnavailable,
    #[error("ledger database cannot be opened safely")]
    InvalidDatabase,
    #[error("ledger integrity validation failed")]
    IntegrityCheckFailed,
    #[error("ledger database operation failed")]
    Database,
    #[error("ledger migration failed")]
    Migration,
    #[error("ledger request is invalid")]
    InvalidRequest,
    #[error("ledger request conflicts with an existing request")]
    IdempotencyConflict,
}

#[derive(Debug, Error)]
pub enum FieldEvidenceError {
    #[error("field evidence key is unavailable")]
    KeyUnavailable,
    #[error("field evidence ledger cannot be opened")]
    Ledger(LedgerError),
    #[error("field evidence store cannot be opened")]
    StorageUnavailable,
    #[error("field evidence store binding does not match the authoritative ledger")]
    BindingMismatch,
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum RecordingChunkReadError {
    #[error("authoritative ledger read failed")]
    Ledger(LedgerError),
    #[error("committed recording chunk was not found")]
    NotFound,
    #[error("committed recording chunk failed integrity validation")]
    Integrity,
}

/// The authoritative local fact ledger.
///
/// Filesystem publication cannot be supplied by an external caller.
///
/// ```compile_fail
/// use hippo_ledger::Ledger;
///
/// fn forge(ledger: &Ledger) {
///     let _ = ledger.commit_recording_chunk_with(
///         (),
///         || Ok::<bool, ()>(false),
///         || Ok::<(), ()>(()),
///     );
/// }
/// ```
///
/// Recording commits cannot select an arbitrary evidence store.
///
/// ```compile_fail
/// use hippo_domain::SubjectId;
/// use hippo_evidence::EvidenceStore;
/// use hippo_ledger::Ledger;
///
/// fn choose_store(ledger: &Ledger, evidence: &EvidenceStore, subject: &SubjectId) {
///     let _ = ledger.commit_recording_chunk(evidence, subject, "session-a", 0, b"audio");
/// }
/// ```
pub struct Ledger {
    path: PathBuf,
    key: DerivedKey,
}

impl Ledger {
    pub fn open(path: impl AsRef<Path>, source: &impl KeySource) -> Result<Self, LedgerError> {
        let master_key = source
            .load_or_create()
            .map_err(|_| LedgerError::KeyUnavailable)?;
        let key =
            derive_key(&master_key, KeyPurpose::Ledger).map_err(|_| LedgerError::KeyUnavailable)?;
        Self::open_with_key(path.as_ref(), key)
    }

    fn open_with_key(path: &Path, key: DerivedKey) -> Result<Self, LedgerError> {
        let ledger = Self {
            path: path.to_path_buf(),
            key,
        };
        drop(connection::open_and_validate(&ledger.path, &ledger.key)?);
        Ok(ledger)
    }

    fn connect_ready(&self) -> Result<rusqlite::Connection, LedgerError> {
        connection::connect_ready(&self.path, &self.key)
    }

    pub fn insert_subject(&self, subject: &SubjectId) -> Result<(), LedgerError> {
        SubjectRepository::insert(&self.connect_ready()?, subject)
    }

    pub fn insert_session(
        &self,
        subject: &SubjectId,
        request_id: &str,
    ) -> Result<SessionRecord, LedgerError> {
        SubjectRepository::insert_session(&self.connect_ready()?, subject, request_id)
    }

    pub fn list_sessions(&self, subject: &SubjectId) -> Result<Vec<SessionRecord>, LedgerError> {
        SubjectRepository::list_sessions(&self.connect_ready()?, subject)
    }

    pub fn confirm_consent(
        &self,
        subject: &SubjectId,
        scopes: &[ConsentScope],
        request_id: &str,
    ) -> Result<i64, LedgerError> {
        ConsentRepository::confirm_consent(&mut self.connect_ready()?, subject, scopes, request_id)
    }

    pub fn consent_version_count(&self, subject: &SubjectId) -> Result<i64, LedgerError> {
        ConsentRepository::version_count(&self.connect_ready()?, subject)
    }

    pub fn scope_event_count(&self, subject: &SubjectId) -> Result<i64, LedgerError> {
        ConsentRepository::scope_event_count(&self.connect_ready()?, subject)
    }

    pub fn audit_count(&self, subject: &SubjectId, event_type: &str) -> Result<i64, LedgerError> {
        AuditRepository::count_by_event_type(&self.connect_ready()?, subject, event_type)
    }

    pub fn start_recording_session(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        request_id: &str,
    ) -> Result<RecordingSessionRecord, LedgerError> {
        RecordingRepository::start_session(
            &mut self.connect_ready()?,
            subject,
            recording_session_id,
            request_id,
        )
    }

    pub(crate) fn commit_recording_chunk(
        &self,
        evidence: &EvidenceStore,
        subject: &SubjectId,
        recording_session_id: &str,
        sequence_number: u64,
        audio: &[u8],
    ) -> Result<CommitReceipt, RecordingChunkCommitError> {
        let mut prepared = evidence
            .prepare_recording_chunk(subject, recording_session_id, sequence_number, audio)
            .map_err(RecordingChunkCommitError::from)?;
        let record = RecordingRepository::commit_chunk(
            &mut self
                .connect_ready()
                .map_err(RecordingChunkCommitError::Ledger)?,
            evidence,
            &mut prepared,
        )?;
        Ok(CommitReceipt {
            manifest: RecordingManifest {
                plaintext_size: record.plaintext_size,
                ciphertext_size: record.ciphertext_size,
                plaintext_sha256: record.plaintext_sha256,
                committed_at: record.committed_at,
                status: ChunkStatus::Committed,
            },
        })
    }

    pub fn find_recording_chunk(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        sequence_number: u64,
    ) -> Result<Option<RecordingChunkRecord>, LedgerError> {
        RecordingRepository::find_chunk(
            &self.connect_ready()?,
            subject,
            recording_session_id,
            sequence_number,
        )
    }

    pub fn recording_chunk_count(&self, subject: &SubjectId) -> Result<i64, LedgerError> {
        RecordingRepository::chunk_count(&self.connect_ready()?, subject)
    }
}

/// The authoritative aggregate for ledger-backed encrypted recordings.
///
/// The first successful open permanently binds the ledger to the evidence
/// store identifier, its canonical root, and the evidence-key fingerprint.
/// Moving or copying that directory is deliberately not a restore mechanism:
/// reopening it at another path fails closed. Backup recovery must use a future
/// controlled restore/rebind flow that verifies the complete ledger and store.
pub struct FieldEvidence {
    ledger: Ledger,
    evidence: EvidenceStore,
}

/// An opaque, validated evidence-root capability.
///
/// The held directory handle prevents the validated root from being renamed or
/// replaced before [`FieldEvidence::open`] consumes it on Windows. Obtain a
/// token only through [`FieldEvidence::bootstrap_evidence_root`] or
/// [`FieldEvidence::open_evidence_root`].
pub struct EvidenceRoot {
    guard: DirectoryGuard,
}

impl EvidenceRoot {
    pub fn path(&self) -> &Path {
        self.guard.canonical_path()
    }
}

impl fmt::Debug for EvidenceRoot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("EvidenceRoot(REDACTED)")
    }
}

impl FieldEvidence {
    /// Creates or verifies an evidence root beneath a trusted parent directory.
    ///
    /// The parent directory must be controlled by the current user or another
    /// trusted administrator. Callers must not grant untrusted subjects rename,
    /// reparse-point, or write access to the parent while bootstrapping.
    pub fn bootstrap_evidence_root(
        trusted_parent: impl AsRef<Path>,
        root_component: &str,
    ) -> Result<EvidenceRoot, FieldEvidenceError> {
        let guard = EvidenceStore::bootstrap_root_guard(trusted_parent.as_ref(), root_component)
            .map_err(|_| FieldEvidenceError::StorageUnavailable)?;
        Ok(EvidenceRoot { guard })
    }

    /// Opens an existing root as an opaque capability before aggregate startup.
    ///
    /// Path validation and handle acquisition are adjacent but cannot be one
    /// universal atomic operation on every supported platform. The trusted
    /// parent requirement therefore remains part of the security boundary; the
    /// returned token closes the later root-open-to-ledger-binding window.
    pub fn open_evidence_root(
        evidence_root: impl AsRef<Path>,
    ) -> Result<EvidenceRoot, FieldEvidenceError> {
        let guard = EvidenceStore::open_root_guard(evidence_root.as_ref())
            .map_err(|_| FieldEvidenceError::StorageUnavailable)?;
        Ok(EvidenceRoot { guard })
    }

    pub fn open(
        ledger_path: impl AsRef<Path>,
        evidence_root: EvidenceRoot,
        source: &impl KeySource,
    ) -> Result<Self, FieldEvidenceError> {
        let master_key = source
            .load_or_create()
            .map_err(|_| FieldEvidenceError::KeyUnavailable)?;
        let ledger_key = derive_key(&master_key, KeyPurpose::Ledger)
            .map_err(|_| FieldEvidenceError::KeyUnavailable)?;
        let evidence_key = derive_key(&master_key, KeyPurpose::Evidence)
            .map_err(|_| FieldEvidenceError::KeyUnavailable)?;
        let evidence = EvidenceStore::open_with_root_guard(evidence_root.guard, evidence_key)
            .map_err(|_| FieldEvidenceError::StorageUnavailable)?;
        let ledger = Ledger::open_with_key(ledger_path.as_ref(), ledger_key)
            .map_err(FieldEvidenceError::Ledger)?;
        let mut connection = ledger.connect_ready().map_err(FieldEvidenceError::Ledger)?;
        evidence_binding::bind_or_verify(&mut connection, evidence.binding()).map_err(|error| {
            match error {
                EvidenceBindingError::Ledger(error) => FieldEvidenceError::Ledger(error),
                EvidenceBindingError::Mismatch => FieldEvidenceError::BindingMismatch,
            }
        })?;
        drop(connection);
        Ok(Self { ledger, evidence })
    }

    pub fn insert_subject(&self, subject: &SubjectId) -> Result<(), LedgerError> {
        self.ledger.insert_subject(subject)
    }

    pub fn start_recording_session(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        request_id: &str,
    ) -> Result<RecordingSessionRecord, LedgerError> {
        self.ledger
            .start_recording_session(subject, recording_session_id, request_id)
    }

    pub fn commit_recording_chunk(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        sequence_number: u64,
        audio: &[u8],
    ) -> Result<CommitReceipt, RecordingChunkCommitError> {
        self.ledger.commit_recording_chunk(
            &self.evidence,
            subject,
            recording_session_id,
            sequence_number,
            audio,
        )
    }

    pub fn read_recording_chunk(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        sequence_number: u64,
    ) -> Result<StoredChunk, RecordingChunkReadError> {
        let record = self
            .ledger
            .find_recording_chunk(subject, recording_session_id, sequence_number)
            .map_err(RecordingChunkReadError::Ledger)?
            .ok_or(RecordingChunkReadError::NotFound)?;
        if record.status != "committed" {
            return Err(RecordingChunkReadError::Integrity);
        }
        let expected_name =
            EvidenceStore::expected_object_name(subject, recording_session_id, sequence_number)
                .map_err(|_| RecordingChunkReadError::Integrity)?;
        if record.object_name != expected_name {
            return Err(RecordingChunkReadError::Integrity);
        }
        let stored = self
            .evidence
            .read_chunk(subject, recording_session_id, sequence_number)
            .map_err(|error| match error {
                EvidenceStoreError::NotFound => RecordingChunkReadError::NotFound,
                _ => RecordingChunkReadError::Integrity,
            })?;
        let actual_hash = hex_digest(&Sha256::digest(stored.plaintext.as_slice()));
        if actual_hash != record.plaintext_sha256
            || stored.plaintext.len() as u64 != record.plaintext_size
            || stored.ciphertext_size != record.ciphertext_size
        {
            return Err(RecordingChunkReadError::Integrity);
        }
        Ok(StoredChunk {
            plaintext: stored.plaintext,
            ciphertext_size: stored.ciphertext_size,
        })
    }

    pub fn find_recording_chunk(
        &self,
        subject: &SubjectId,
        recording_session_id: &str,
        sequence_number: u64,
    ) -> Result<Option<RecordingChunkRecord>, LedgerError> {
        self.ledger
            .find_recording_chunk(subject, recording_session_id, sequence_number)
    }

    pub fn recording_chunk_count(&self, subject: &SubjectId) -> Result<i64, LedgerError> {
        self.ledger.recording_chunk_count(subject)
    }
}

impl fmt::Debug for FieldEvidence {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("FieldEvidence(REDACTED)")
    }
}

pub struct StoredChunk {
    plaintext: SensitiveBytes,
    ciphertext_size: u64,
}

impl StoredChunk {
    pub fn plaintext(&self) -> &[u8] {
        self.plaintext.as_slice()
    }

    pub fn ciphertext_size(&self) -> u64 {
        self.ciphertext_size
    }
}

impl Zeroize for StoredChunk {
    fn zeroize(&mut self) {
        self.plaintext.zeroize();
        self.ciphertext_size.zeroize();
    }
}

impl ZeroizeOnDrop for StoredChunk {}

impl Drop for StoredChunk {
    fn drop(&mut self) {
        self.zeroize();
    }
}

impl fmt::Debug for StoredChunk {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("StoredChunk")
            .field("plaintext", &"REDACTED")
            .field("ciphertext_size", &self.ciphertext_size)
            .finish()
    }
}

impl fmt::Debug for Ledger {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Ledger(REDACTED)")
    }
}

fn hex_digest(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
