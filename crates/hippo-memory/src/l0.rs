use hippo_domain::SubjectId;
use hippo_redaction::{ApprovedTurn, ContentOrigin};
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{
    MAX_SUBJECT_ID_BYTES, MemoryCaptureAuthorization, MemoryCaptureRequest, MemoryError,
    map_write_error, validate_subject,
};

#[derive(Clone, Eq, PartialEq)]
pub struct L0TurnRecord {
    l0_id: Uuid,
    subject_id: SubjectId,
    session_id: Uuid,
    source_turn_id: Uuid,
    source_segment_id: Uuid,
    source_start_byte: u32,
    source_end_byte: u32,
    content_origin: String,
    untrusted_instruction: bool,
}

impl L0TurnRecord {
    pub fn l0_id(&self) -> Uuid {
        self.l0_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn session_id(&self) -> Uuid {
        self.session_id
    }
    pub fn source_turn_id(&self) -> Uuid {
        self.source_turn_id
    }
    pub fn source_segment_id(&self) -> Uuid {
        self.source_segment_id
    }
    pub fn source_start_byte(&self) -> u32 {
        self.source_start_byte
    }
    pub fn source_end_byte(&self) -> u32 {
        self.source_end_byte
    }
    pub fn content_origin(&self) -> &str {
        &self.content_origin
    }
    pub fn untrusted_instruction(&self) -> bool {
        self.untrusted_instruction
    }
}

impl std::fmt::Debug for L0TurnRecord {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("L0TurnRecord")
            .field("l0_id", &self.l0_id)
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("source_turn_id", &"REDACTED")
            .field("source_segment_id", &self.source_segment_id)
            .field("source_span", &"REDACTED")
            .field("content_origin", &self.content_origin)
            .field("untrusted_instruction", &self.untrusted_instruction)
            .finish()
    }
}

pub(crate) fn capture_request(
    subject_id: &SubjectId,
    approved: &ApprovedTurn,
    capture_request_id: Uuid,
) -> Result<MemoryCaptureRequest, MemoryError> {
    validate_subject(subject_id)?;
    if capture_request_id.is_nil() {
        return Err(MemoryError::InvalidRequest);
    }
    let event = approved.event();
    let candidate = approved.memory_candidate();
    let text = candidate.redacted_text();
    if event.subject_id() != subject_id
        || candidate.subject_id() != subject_id
        || event.session_id() != candidate.session_id()
        || event.turn_id() != candidate.turn_id()
        || event.event_id().is_nil()
        || event.request_id().is_nil()
        || candidate.session_id().is_nil()
        || candidate.turn_id().is_nil()
        || text.trim().is_empty()
        || text.len() > hippo_redaction::MAX_TRANSCRIPT_BYTES
        || candidate.metadata().source_version_id().is_nil()
        || candidate.metadata().source_revision() == 0
        || candidate.metadata().artifact_id().is_nil()
        || candidate.metadata().epoch() == 0
        || event.reviewer_auth_epoch() == 0
    {
        return Err(MemoryError::InvalidRequest);
    }
    MemoryCaptureRequest::from_approved(subject_id.clone(), approved)
}

pub(crate) fn capture(
    transaction: &Transaction<'_>,
    authorization: &MemoryCaptureAuthorization,
    subject_id: &SubjectId,
    approved: &ApprovedTurn,
    capture_request_id: Uuid,
) -> Result<L0TurnRecord, MemoryError> {
    let event = approved.event();
    let candidate = approved.memory_candidate();
    let text = candidate.redacted_text();
    let source_is_tombstoned = transaction
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM memory_tombstones
                WHERE subject_id = ?1 AND target_kind = 'source_segment' AND target_id = ?2
             )",
            params![
                subject_id.as_str(),
                authorization.source_segment_id().to_string()
            ],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    if source_is_tombstoned {
        return Err(MemoryError::InvalidSource);
    }
    let payload_digest = l0_payload_digest(subject_id, approved);
    if let Some(record) = find_replay(
        transaction,
        "capture_request_id",
        capture_request_id,
        subject_id,
        &payload_digest,
    )? {
        return Ok(record);
    }
    if let Some(record) = find_replay(
        transaction,
        "source_turn_id",
        candidate.turn_id(),
        subject_id,
        &payload_digest,
    )? {
        return Ok(record);
    }
    if let Some(record) = find_replay(
        transaction,
        "accepted_event_id",
        event.event_id(),
        subject_id,
        &payload_digest,
    )? {
        return Ok(record);
    }

    let l0_id = Uuid::new_v4();
    let content_origin = match candidate.origin() {
        ContentOrigin::QuotedParticipantSpeech => "quoted_participant_speech",
    };
    transaction
        .execute(
            "INSERT INTO memory_l0_turns(
                l0_id, subject_id, session_id, source_turn_id, source_version_id,
                source_revision, redaction_artifact_id, redaction_epoch, accepted_event_id,
                approval_request_id, capture_request_id, payload_sha256, redacted_text,
                content_origin, untrusted_instruction, consent_version, source_segment_id,
                source_generation, source_start_byte, source_end_byte, created_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13,
                ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21
             )",
            params![
                l0_id.to_string(),
                subject_id.as_str(),
                candidate.session_id().to_string(),
                candidate.turn_id().to_string(),
                candidate.metadata().source_version_id().to_string(),
                i64::try_from(candidate.metadata().source_revision())
                    .map_err(|_| MemoryError::InvalidRequest)?,
                candidate.metadata().artifact_id().to_string(),
                i64::try_from(candidate.metadata().epoch())
                    .map_err(|_| MemoryError::InvalidRequest)?,
                event.event_id().to_string(),
                event.request_id().to_string(),
                capture_request_id.to_string(),
                payload_digest,
                text,
                content_origin,
                i64::from(candidate.untrusted_instruction()),
                authorization.consent_version().get(),
                authorization.source_segment_id().to_string(),
                i64::try_from(authorization.source_generation())
                    .map_err(|_| MemoryError::InvalidAuthorization)?,
                i64::from(authorization.source_start_byte()),
                i64::from(authorization.source_end_byte()),
                chrono::Utc::now().to_rfc3339(),
            ],
        )
        .map_err(map_write_error)?;
    Ok(L0TurnRecord {
        l0_id,
        subject_id: subject_id.clone(),
        session_id: candidate.session_id(),
        source_turn_id: candidate.turn_id(),
        source_segment_id: authorization.source_segment_id(),
        source_start_byte: authorization.source_start_byte(),
        source_end_byte: authorization.source_end_byte(),
        content_origin: content_origin.to_owned(),
        untrusted_instruction: candidate.untrusted_instruction(),
    })
}

pub(crate) fn list(
    connection: &rusqlite::Connection,
    subject_id: &SubjectId,
) -> Result<Vec<L0TurnRecord>, MemoryError> {
    validate_subject(subject_id)?;
    let mut statement = connection
        .prepare(
            "SELECT l0_id, subject_id, session_id, source_turn_id, source_segment_id,
                    source_start_byte, source_end_byte, content_origin, untrusted_instruction
             FROM memory_l0_turns WHERE subject_id = ?1 ORDER BY created_at, l0_id",
        )
        .map_err(|_| MemoryError::Database)?;
    statement
        .query_map([subject_id.as_str()], row_to_record)
        .map_err(|_| MemoryError::Database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Database)
}

pub(crate) struct L0SourceBinding {
    pub source_segment_id: Uuid,
    pub source_start_byte: u32,
    pub source_end_byte: u32,
    pub untrusted_instruction: bool,
}

pub(crate) fn source_binding(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    l0_id: Uuid,
) -> Result<Option<L0SourceBinding>, MemoryError> {
    transaction
        .query_row(
            "SELECT source_segment_id, source_start_byte, source_end_byte, untrusted_instruction
             FROM memory_l0_turns WHERE subject_id = ?1 AND l0_id = ?2",
            params![subject_id.as_str(), l0_id.to_string()],
            |row| {
                Ok(L0SourceBinding {
                    source_segment_id: parse_uuid(row.get::<_, String>(0)?)?,
                    source_start_byte: parse_u32(row.get::<_, i64>(1)?)?,
                    source_end_byte: parse_u32(row.get::<_, i64>(2)?)?,
                    untrusted_instruction: row.get::<_, i64>(3)? == 1,
                })
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)
}

fn find_replay(
    transaction: &Transaction<'_>,
    column: &str,
    identity: Uuid,
    subject_id: &SubjectId,
    payload_digest: &str,
) -> Result<Option<L0TurnRecord>, MemoryError> {
    let query = match column {
        "capture_request_id" => {
            "SELECT l0_id, subject_id, session_id, source_turn_id, source_segment_id,
                    source_start_byte, source_end_byte, content_origin, untrusted_instruction,
                    payload_sha256
             FROM memory_l0_turns WHERE capture_request_id = ?1"
        }
        "source_turn_id" => {
            "SELECT l0_id, subject_id, session_id, source_turn_id, source_segment_id,
                    source_start_byte, source_end_byte, content_origin, untrusted_instruction,
                    payload_sha256
             FROM memory_l0_turns WHERE source_turn_id = ?1"
        }
        "accepted_event_id" => {
            "SELECT l0_id, subject_id, session_id, source_turn_id, source_segment_id,
                    source_start_byte, source_end_byte, content_origin, untrusted_instruction,
                    payload_sha256
             FROM memory_l0_turns WHERE accepted_event_id = ?1"
        }
        _ => return Err(MemoryError::Database),
    };
    let replay = transaction
        .query_row(query, [identity.to_string()], |row| {
            Ok((row_to_record(row)?, row.get::<_, String>(9)?))
        })
        .optional()
        .map_err(|_| MemoryError::Database)?;
    match replay {
        Some((record, stored_digest))
            if record.subject_id() == subject_id && stored_digest == payload_digest =>
        {
            Ok(Some(record))
        }
        Some(_) => Err(MemoryError::IdempotencyConflict),
        None => Ok(None),
    }
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<L0TurnRecord> {
    let subject_id =
        SubjectId::parse(row.get::<_, String>(1)?).map_err(|_| rusqlite::Error::InvalidQuery)?;
    Ok(L0TurnRecord {
        l0_id: parse_uuid(row.get::<_, String>(0)?)?,
        subject_id,
        session_id: parse_uuid(row.get::<_, String>(2)?)?,
        source_turn_id: parse_uuid(row.get::<_, String>(3)?)?,
        source_segment_id: parse_uuid(row.get::<_, String>(4)?)?,
        source_start_byte: parse_u32(row.get::<_, i64>(5)?)?,
        source_end_byte: parse_u32(row.get::<_, i64>(6)?)?,
        content_origin: row.get(7)?,
        untrusted_instruction: row.get::<_, i64>(8)? == 1,
    })
}

fn parse_uuid(value: String) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn parse_u32(value: i64) -> rusqlite::Result<u32> {
    u32::try_from(value).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn l0_payload_digest(subject_id: &SubjectId, approved: &ApprovedTurn) -> String {
    let candidate = approved.memory_candidate();
    let event = approved.event();
    let mut hasher = Sha256::new();
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, candidate.session_id().as_bytes());
    update(&mut hasher, candidate.turn_id().as_bytes());
    update(&mut hasher, event.event_id().as_bytes());
    update(&mut hasher, event.request_id().as_bytes());
    update(&mut hasher, candidate.redacted_text().as_bytes());
    update(
        &mut hasher,
        candidate.metadata().source_version_id().as_bytes(),
    );
    update(
        &mut hasher,
        &candidate.metadata().source_revision().to_be_bytes(),
    );
    update(&mut hasher, candidate.metadata().artifact_id().as_bytes());
    update(&mut hasher, &candidate.metadata().epoch().to_be_bytes());
    update(&mut hasher, &[u8::from(candidate.untrusted_instruction())]);
    crate::schema::hex(&hasher.finalize())
}

pub(crate) fn update(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

const _: usize = MAX_SUBJECT_ID_BYTES;
