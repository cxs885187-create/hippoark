mod audit_repository;
mod connection;
mod consent_repository;
mod encryption;
mod migrations;
mod subject_repository;

use std::fmt;
use std::path::{Path, PathBuf};

use hippo_domain::{ConsentScope, SubjectId};
use hippo_secrets::{DerivedKey, KeyPurpose, KeySource, derive_key};
use thiserror::Error;

use audit_repository::AuditRepository;
use consent_repository::ConsentRepository;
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
        let ledger = Self {
            path: path.as_ref().to_path_buf(),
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
}

impl fmt::Debug for Ledger {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Ledger(REDACTED)")
    }
}
