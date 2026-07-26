use std::fmt;

use hippo_domain::SubjectId;
use hippo_evidence::EvidenceError;
use rusqlite::{Connection, DropBehavior, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::LedgerError;
use crate::evidence_store::{EvidenceStore, EvidenceStoreError, PreparedChunk};

#[derive(Clone, Eq, PartialEq)]
pub struct RecordingSessionRecord {
    pub recording_session_id: String,
    pub subject_id: SubjectId,
    pub request_id: String,
    pub created_at: String,
}

impl fmt::Debug for RecordingSessionRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordingSessionRecord")
            .field("recording_session_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("request_id", &"REDACTED")
            .field("created_at", &self.created_at)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct RecordingChunkRecord {
    pub chunk_id: String,
    pub subject_id: SubjectId,
    pub recording_session_id: String,
    pub sequence_number: u64,
    pub request_id: String,
    pub object_name: String,
    pub plaintext_sha256: String,
    pub plaintext_size: u64,
    pub ciphertext_size: u64,
    pub status: String,
    pub committed_at: String,
}

impl fmt::Debug for RecordingChunkRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordingChunkRecord")
            .field("identity", &"REDACTED")
            .field("plaintext_size", &self.plaintext_size)
            .field("ciphertext_size", &self.ciphertext_size)
            .field("status", &self.status)
            .field("committed_at", &self.committed_at)
            .finish()
    }
}

#[derive(Error)]
pub enum RecordingChunkCommitError {
    #[error("authoritative ledger operation failed")]
    Ledger(LedgerError),
    #[error("encrypted evidence operation failed")]
    Evidence(EvidenceError),
    #[error("encrypted evidence storage failed")]
    Storage,
}

impl fmt::Debug for RecordingChunkCommitError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Ledger(_) => "RecordingChunkCommitError::Ledger(REDACTED)",
            Self::Evidence(_) => "RecordingChunkCommitError::Evidence(REDACTED)",
            Self::Storage => "RecordingChunkCommitError::Storage(REDACTED)",
        })
    }
}

impl From<EvidenceStoreError> for RecordingChunkCommitError {
    fn from(error: EvidenceStoreError) -> Self {
        match error {
            EvidenceStoreError::EmptyAudio => Self::Evidence(EvidenceError::EmptyAudio),
            EvidenceStoreError::ChunkTooLarge => Self::Evidence(EvidenceError::ChunkTooLarge),
            EvidenceStoreError::Encryption => Self::Evidence(EvidenceError::Encryption),
            EvidenceStoreError::AuthenticationFailed => {
                Self::Evidence(EvidenceError::AuthenticationFailed)
            }
            EvidenceStoreError::InvalidObject => Self::Evidence(EvidenceError::InvalidObject),
            EvidenceStoreError::IdempotencyConflict => {
                Self::Ledger(LedgerError::IdempotencyConflict)
            }
            EvidenceStoreError::InvalidIdentity
            | EvidenceStoreError::UnsafePath
            | EvidenceStoreError::NotFound
            | EvidenceStoreError::Io => Self::Storage,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct RecordingChunkPayload {
    object_name: String,
    plaintext_sha256: String,
    plaintext_size: u64,
    ciphertext_size: u64,
}

pub(crate) struct RecordingRepository;

impl RecordingRepository {
    pub(crate) fn start_session(
        connection: &mut Connection,
        subject: &SubjectId,
        recording_session_id: &str,
        request_id: &str,
    ) -> Result<RecordingSessionRecord, LedgerError> {
        if recording_session_id.trim().is_empty() || request_id.trim().is_empty() {
            return Err(LedgerError::InvalidRequest);
        }

        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| LedgerError::Database)?;
        let existing = transaction
            .query_row(
                "SELECT recording_session_id, subject_id, request_id, created_at
                 FROM recording_sessions
                 WHERE recording_session_id = ?1 OR request_id = ?2
                 ORDER BY recording_session_id
                 LIMIT 1",
                params![recording_session_id, request_id],
                map_session,
            )
            .optional()
            .map_err(|_| LedgerError::Database)?;
        if let Some(existing) = existing {
            if existing.recording_session_id == recording_session_id
                && existing.subject_id == *subject
                && existing.request_id == request_id
            {
                transaction.commit().map_err(|_| LedgerError::Database)?;
                return Ok(existing);
            }
            return Err(LedgerError::IdempotencyConflict);
        }

        let created_at = chrono::Utc::now().to_rfc3339();
        transaction
            .execute(
                "INSERT INTO recording_sessions(
                     recording_session_id, subject_id, field_session_id, status,
                     request_id, payload_json, created_at
                 ) VALUES (?1, ?2, NULL, 'created', ?3, '{}', ?4)",
                params![
                    recording_session_id,
                    subject.as_str(),
                    request_id,
                    created_at
                ],
            )
            .map_err(|_| LedgerError::Database)?;
        transaction.commit().map_err(|_| LedgerError::Database)?;
        Ok(RecordingSessionRecord {
            recording_session_id: recording_session_id.to_owned(),
            subject_id: subject.clone(),
            request_id: request_id.to_owned(),
            created_at,
        })
    }

    pub(crate) fn commit_chunk(
        connection: &mut Connection,
        evidence: &EvidenceStore,
        prepared: &mut PreparedChunk,
    ) -> Result<RecordingChunkRecord, RecordingChunkCommitError> {
        let sequence_number = i64::try_from(prepared.sequence_number())
            .map_err(|_| RecordingChunkCommitError::Ledger(LedgerError::InvalidRequest))?;
        let mut transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RecordingChunkCommitError::Ledger(LedgerError::Database))?;

        if let Some(existing) = find_by_identity(
            &transaction,
            prepared.recording_session_id(),
            sequence_number,
        )
        .map_err(RecordingChunkCommitError::Ledger)?
        {
            if same_payload(&existing, prepared) {
                evidence
                    .publish_prepared(prepared)
                    .map_err(RecordingChunkCommitError::from)?;
                transaction
                    .commit()
                    .map_err(|_| RecordingChunkCommitError::Ledger(LedgerError::Database))?;
                return Ok(existing);
            }
            return Err(RecordingChunkCommitError::Ledger(
                LedgerError::IdempotencyConflict,
            ));
        }

        let payload = RecordingChunkPayload {
            object_name: prepared.object_name().to_owned(),
            plaintext_sha256: prepared.plaintext_sha256().to_owned(),
            plaintext_size: prepared.plaintext_size(),
            ciphertext_size: prepared.ciphertext_size(),
        };
        let payload_json = serde_json::to_string(&payload)
            .map_err(|_| RecordingChunkCommitError::Ledger(LedgerError::InvalidRequest))?;
        evidence
            .publish_prepared(prepared)
            .map_err(RecordingChunkCommitError::from)?;
        let chunk_id = uuid::Uuid::new_v4().to_string();
        let inserted = transaction.execute(
            "INSERT INTO recording_chunks(
                 chunk_id, subject_id, recording_session_id, sequence_number, status,
                 request_id, payload_json, created_at
             ) VALUES (?1, ?2, ?3, ?4, 'committed', ?5, ?6, ?7)",
            params![
                chunk_id,
                prepared.subject_id().as_str(),
                prepared.recording_session_id(),
                sequence_number,
                prepared.request_id(),
                payload_json,
                prepared.committed_at()
            ],
        );
        if inserted.is_err() {
            return Err(RecordingChunkCommitError::Ledger(LedgerError::Database));
        }

        let record = RecordingChunkRecord {
            chunk_id,
            subject_id: prepared.subject_id().clone(),
            recording_session_id: prepared.recording_session_id().to_owned(),
            sequence_number: prepared.sequence_number(),
            request_id: prepared.request_id().to_owned(),
            object_name: prepared.object_name().to_owned(),
            plaintext_sha256: prepared.plaintext_sha256().to_owned(),
            plaintext_size: prepared.plaintext_size(),
            ciphertext_size: prepared.ciphertext_size(),
            status: "committed".to_owned(),
            committed_at: prepared.committed_at().to_owned(),
        };

        // Published evidence is immutable. A failed INSERT or COMMIT leaves an encrypted
        // orphan that a later identical request can authenticate and reconcile.
        if transaction.execute_batch("COMMIT").is_ok() {
            transaction.set_drop_behavior(DropBehavior::Ignore);
            return Ok(record);
        }

        if !transaction.is_autocommit() {
            return Err(RecordingChunkCommitError::Ledger(LedgerError::Database));
        }

        transaction.set_drop_behavior(DropBehavior::Ignore);
        drop(transaction);

        // Some SQLite I/O errors can leave COMMIT's outcome ambiguous. Reacquire the
        // writer reservation before deciding whether the object may be removed.
        let recovery = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| RecordingChunkCommitError::Ledger(LedgerError::Database))?;
        let recovered =
            find_by_identity(&recovery, prepared.recording_session_id(), sequence_number)
                .map_err(RecordingChunkCommitError::Ledger)?;
        if let Some(recovered) = recovered {
            if same_payload(&recovered, prepared) {
                recovery
                    .commit()
                    .map_err(|_| RecordingChunkCommitError::Ledger(LedgerError::Database))?;
                return Ok(recovered);
            }
            return Err(RecordingChunkCommitError::Ledger(
                LedgerError::IdempotencyConflict,
            ));
        }
        Err(RecordingChunkCommitError::Ledger(LedgerError::Database))
    }

    pub(crate) fn find_chunk(
        connection: &Connection,
        subject: &SubjectId,
        recording_session_id: &str,
        sequence_number: u64,
    ) -> Result<Option<RecordingChunkRecord>, LedgerError> {
        let sequence_number =
            i64::try_from(sequence_number).map_err(|_| LedgerError::InvalidRequest)?;
        connection
            .query_row(
                "SELECT chunk_id, subject_id, recording_session_id, sequence_number,
                        request_id, payload_json, status, created_at
                 FROM recording_chunks
                 WHERE subject_id = ?1 AND recording_session_id = ?2
                   AND sequence_number = ?3",
                params![subject.as_str(), recording_session_id, sequence_number],
                map_chunk,
            )
            .optional()
            .map_err(|_| LedgerError::Database)
    }

    pub(crate) fn chunk_count(
        connection: &Connection,
        subject: &SubjectId,
    ) -> Result<i64, LedgerError> {
        connection
            .query_row(
                "SELECT COUNT(*) FROM recording_chunks WHERE subject_id = ?1",
                [subject.as_str()],
                |row| row.get(0),
            )
            .map_err(|_| LedgerError::Database)
    }
}

fn find_by_identity(
    connection: &Connection,
    recording_session_id: &str,
    sequence_number: i64,
) -> Result<Option<RecordingChunkRecord>, LedgerError> {
    connection
        .query_row(
            "SELECT chunk_id, subject_id, recording_session_id, sequence_number,
                    request_id, payload_json, status, created_at
             FROM recording_chunks
             WHERE recording_session_id = ?1 AND sequence_number = ?2",
            params![recording_session_id, sequence_number],
            map_chunk,
        )
        .optional()
        .map_err(|_| LedgerError::Database)
}

fn same_payload(existing: &RecordingChunkRecord, proposed: &PreparedChunk) -> bool {
    existing.subject_id == *proposed.subject_id()
        && existing.recording_session_id == proposed.recording_session_id()
        && existing.sequence_number == proposed.sequence_number()
        && existing.request_id == proposed.request_id()
        && existing.object_name == proposed.object_name()
        && existing.plaintext_sha256 == proposed.plaintext_sha256()
        && existing.plaintext_size == proposed.plaintext_size()
        && existing.ciphertext_size == proposed.ciphertext_size()
}

fn map_session(row: &rusqlite::Row<'_>) -> rusqlite::Result<RecordingSessionRecord> {
    let subject_id = parse_subject(row.get(1)?, 1)?;
    Ok(RecordingSessionRecord {
        recording_session_id: row.get(0)?,
        subject_id,
        request_id: row.get(2)?,
        created_at: row.get(3)?,
    })
}

fn map_chunk(row: &rusqlite::Row<'_>) -> rusqlite::Result<RecordingChunkRecord> {
    let subject_id = parse_subject(row.get(1)?, 1)?;
    let sequence_number = u64::try_from(row.get::<_, i64>(3)?).map_err(|_| {
        rusqlite::Error::IntegralValueOutOfRange(3, row.get::<_, i64>(3).unwrap_or(-1))
    })?;
    let payload_json = row.get::<_, String>(5)?;
    let payload =
        serde_json::from_str::<RecordingChunkPayload>(&payload_json).map_err(|error| {
            rusqlite::Error::FromSqlConversionFailure(
                5,
                rusqlite::types::Type::Text,
                Box::new(error),
            )
        })?;
    Ok(RecordingChunkRecord {
        chunk_id: row.get(0)?,
        subject_id,
        recording_session_id: row.get(2)?,
        sequence_number,
        request_id: row.get(4)?,
        object_name: payload.object_name,
        plaintext_sha256: payload.plaintext_sha256,
        plaintext_size: payload.plaintext_size,
        ciphertext_size: payload.ciphertext_size,
        status: row.get(6)?,
        committed_at: row.get(7)?,
    })
}

fn parse_subject(value: String, column: usize) -> rusqlite::Result<SubjectId> {
    SubjectId::parse(value).map_err(|message| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            message.into(),
        )
    })
}
