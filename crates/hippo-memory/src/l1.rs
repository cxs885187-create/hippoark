use hippo_domain::SubjectId;
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::l0::{source_binding, update};
use crate::{MemoryError, SourceSpan, map_write_error, validate_subject};

pub const MAX_ATOM_CONTENT_BYTES: usize = 16 * 1024;

macro_rules! string_enum {
    ($name:ident { $($variant:ident => $value:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub enum $name { $($variant),+ }
        impl $name {
            pub const fn as_str(self) -> &'static str {
                match self { $(Self::$variant => $value),+ }
            }
            pub(crate) fn parse(value: &str) -> Option<Self> {
                match value { $($value => Some(Self::$variant),)+ _ => None }
            }
        }
    };
}

string_enum!(L1AtomType {
    BiographicalFact => "biographical_fact",
    EpisodicEvent => "episodic_event",
    TacitKnowledge => "tacit_knowledge",
    Relationship => "relationship",
    Preference => "preference",
    SensitiveBoundary => "sensitive_boundary",
    InteractionInstruction => "interaction_instruction",
    WisdomCandidate => "wisdom_candidate",
});

impl L1AtomType {
    pub const ALL: [Self; 8] = [
        Self::BiographicalFact,
        Self::EpisodicEvent,
        Self::TacitKnowledge,
        Self::Relationship,
        Self::Preference,
        Self::SensitiveBoundary,
        Self::InteractionInstruction,
        Self::WisdomCandidate,
    ];
}

string_enum!(Sensitivity {
    Standard => "standard",
    Sensitive => "sensitive",
    HighlySensitive => "highly_sensitive",
});
string_enum!(AuthorizationScope {
    LocalAgentUse => "local_agent_use",
    FamilyAuthorized => "family_authorized",
    ResearchAuthorized => "research_authorized",
});
string_enum!(ReviewStatus {
    PendingReview => "pending_review",
    Approved => "approved",
    Rejected => "rejected",
});

pub struct L1AtomInput {
    atom_type: L1AtomType,
    content: String,
    confidence: f64,
    importance: f64,
    sensitivity: Sensitivity,
    authorization_scope: AuthorizationScope,
    review_status: ReviewStatus,
    conflict_group_id: Option<Uuid>,
    created_by_run_id: Uuid,
    source: SourceSpan,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl L1AtomInput {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        atom_type: L1AtomType,
        content: String,
        confidence: f64,
        importance: f64,
        sensitivity: Sensitivity,
        authorization_scope: AuthorizationScope,
        review_status: ReviewStatus,
        conflict_group_id: Option<Uuid>,
        created_by_run_id: Uuid,
        source: SourceSpan,
    ) -> Self {
        Self {
            atom_type,
            content,
            confidence,
            importance,
            sensitivity,
            authorization_scope,
            review_status,
            conflict_group_id,
            created_by_run_id,
            source,
            expires_at: None,
        }
    }

    pub fn with_expiration(mut self, expires_at: chrono::DateTime<chrono::Utc>) -> Self {
        self.expires_at = Some(expires_at);
        self
    }
}

impl std::fmt::Debug for L1AtomInput {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("L1AtomInput")
            .field("atom_type", &self.atom_type)
            .field("content", &"REDACTED")
            .field("confidence", &self.confidence)
            .field("importance", &self.importance)
            .field("sensitivity", &self.sensitivity)
            .field("authorization_scope", &self.authorization_scope)
            .field("review_status", &self.review_status)
            .field("source", &"REDACTED")
            .finish()
    }
}

#[derive(Clone, PartialEq)]
pub struct L1AtomRecord {
    atom_id: Uuid,
    subject_id: SubjectId,
    l0_id: Uuid,
    atom_type: L1AtomType,
    confidence: f64,
    importance: f64,
    sensitivity: Sensitivity,
    authorization_scope: AuthorizationScope,
    review_status: ReviewStatus,
    conflict_group_id: Option<Uuid>,
    created_by_run_id: Uuid,
    source_segment_id: Uuid,
    source_start_byte: u32,
    source_end_byte: u32,
}

impl L1AtomRecord {
    pub fn atom_id(&self) -> Uuid {
        self.atom_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn l0_id(&self) -> Uuid {
        self.l0_id
    }
    pub fn atom_type(&self) -> L1AtomType {
        self.atom_type
    }
    pub fn confidence(&self) -> f64 {
        self.confidence
    }
    pub fn importance(&self) -> f64 {
        self.importance
    }
    pub fn sensitivity(&self) -> Sensitivity {
        self.sensitivity
    }
    pub fn authorization_scope(&self) -> AuthorizationScope {
        self.authorization_scope
    }
    pub fn review_status(&self) -> ReviewStatus {
        self.review_status
    }
    pub fn conflict_group_id(&self) -> Option<Uuid> {
        self.conflict_group_id
    }
    pub fn created_by_run_id(&self) -> Uuid {
        self.created_by_run_id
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
}

impl std::fmt::Debug for L1AtomRecord {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("L1AtomRecord")
            .field("atom_id", &self.atom_id)
            .field("subject_id", &"REDACTED")
            .field("l0_id", &self.l0_id)
            .field("atom_type", &self.atom_type)
            .field("content", &"REDACTED")
            .field("sensitivity", &self.sensitivity)
            .field("authorization_scope", &self.authorization_scope)
            .field("review_status", &self.review_status)
            .field("source", &"REDACTED")
            .finish()
    }
}

pub(crate) fn capture(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    l0_id: Uuid,
    request_id: Uuid,
    input: L1AtomInput,
) -> Result<L1AtomRecord, MemoryError> {
    validate_subject(subject_id)?;
    if l0_id.is_nil()
        || request_id.is_nil()
        || input.created_by_run_id.is_nil()
        || input.conflict_group_id.is_some_and(|value| value.is_nil())
        || !input.confidence.is_finite()
        || !(0.0..=1.0).contains(&input.confidence)
        || !input.importance.is_finite()
        || !(0.0..=1.0).contains(&input.importance)
        || input.content.is_empty()
        || input.content.len() > MAX_ATOM_CONTENT_BYTES
    {
        return Err(MemoryError::InvalidRequest);
    }
    let normalized = input.content.nfkc().collect::<String>();
    let normalized = normalized.trim();
    if normalized.is_empty() || normalized.len() > MAX_ATOM_CONTENT_BYTES {
        return Err(MemoryError::InvalidRequest);
    }
    let payload_digest = atom_payload_digest(subject_id, l0_id, normalized, &input);
    if let Some(record) = find_replay(transaction, request_id, subject_id, &payload_digest)? {
        return Ok(record);
    }
    let binding = source_binding(transaction, subject_id, l0_id)?.ok_or(MemoryError::NotFound)?;
    if binding.untrusted_instruction && input.atom_type == L1AtomType::InteractionInstruction {
        return Err(MemoryError::InvalidRequest);
    }
    if input.source.source_segment_id() != binding.source_segment_id
        || input.source.start_byte() < binding.source_start_byte
        || input.source.end_byte() > binding.source_end_byte
    {
        return Err(MemoryError::InvalidSource);
    }

    let atom_id = Uuid::new_v4();
    let link_id = Uuid::new_v4();
    let created_at = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT INTO memory_l1_atoms(
                atom_id, subject_id, l0_id, atom_type, content, confidence, importance,
                sensitivity, authorization_scope, review_status, conflict_group_id,
                created_by_run_id, request_id, payload_sha256, created_at, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                atom_id.to_string(),
                subject_id.as_str(),
                l0_id.to_string(),
                input.atom_type.as_str(),
                normalized,
                input.confidence,
                input.importance,
                input.sensitivity.as_str(),
                input.authorization_scope.as_str(),
                input.review_status.as_str(),
                input.conflict_group_id.map(|value| value.to_string()),
                input.created_by_run_id.to_string(),
                request_id.to_string(),
                payload_digest,
                created_at,
                input.expires_at.map(|value| value.to_rfc3339()),
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "INSERT INTO memory_source_links(
                source_link_id, subject_id, atom_id, l0_id, source_segment_id,
                start_byte, end_byte, request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                link_id.to_string(),
                subject_id.as_str(),
                atom_id.to_string(),
                l0_id.to_string(),
                input.source.source_segment_id().to_string(),
                i64::from(input.source.start_byte()),
                i64::from(input.source.end_byte()),
                request_id.to_string(),
                payload_digest,
                created_at,
            ],
        )
        .map_err(map_write_error)?;
    Ok(record_from_input(
        atom_id,
        subject_id.clone(),
        l0_id,
        &input,
    ))
}

pub(crate) fn list(
    connection: &rusqlite::Connection,
    subject_id: &SubjectId,
) -> Result<Vec<L1AtomRecord>, MemoryError> {
    validate_subject(subject_id)?;
    let mut statement = connection
        .prepare(
            "SELECT a.atom_id, a.subject_id, a.l0_id, a.atom_type, a.confidence,
                    a.importance, a.sensitivity, a.authorization_scope, a.review_status,
                    a.conflict_group_id, a.created_by_run_id, l.source_segment_id,
                    l.start_byte, l.end_byte
             FROM memory_l1_atoms a
             JOIN memory_source_links l ON l.atom_id = a.atom_id AND l.subject_id = a.subject_id
             WHERE a.subject_id = ?1 ORDER BY a.created_at, a.atom_id",
        )
        .map_err(|_| MemoryError::Database)?;
    statement
        .query_map([subject_id.as_str()], row_to_record)
        .map_err(|_| MemoryError::Database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Database)
}

fn find_replay(
    transaction: &Transaction<'_>,
    request_id: Uuid,
    subject_id: &SubjectId,
    payload_digest: &str,
) -> Result<Option<L1AtomRecord>, MemoryError> {
    let replay = transaction
        .query_row(
            "SELECT a.atom_id, a.subject_id, a.l0_id, a.atom_type, a.confidence,
                    a.importance, a.sensitivity, a.authorization_scope, a.review_status,
                    a.conflict_group_id, a.created_by_run_id, l.source_segment_id,
                    l.start_byte, l.end_byte, a.payload_sha256
             FROM memory_l1_atoms a
             JOIN memory_source_links l ON l.atom_id = a.atom_id AND l.subject_id = a.subject_id
             WHERE a.request_id = ?1",
            [request_id.to_string()],
            |row| Ok((row_to_record(row)?, row.get::<_, String>(14)?)),
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    match replay {
        Some((record, digest)) if record.subject_id() == subject_id && digest == payload_digest => {
            Ok(Some(record))
        }
        Some(_) => Err(MemoryError::IdempotencyConflict),
        None => Ok(None),
    }
}

fn record_from_input(
    atom_id: Uuid,
    subject_id: SubjectId,
    l0_id: Uuid,
    input: &L1AtomInput,
) -> L1AtomRecord {
    L1AtomRecord {
        atom_id,
        subject_id,
        l0_id,
        atom_type: input.atom_type,
        confidence: input.confidence,
        importance: input.importance,
        sensitivity: input.sensitivity,
        authorization_scope: input.authorization_scope,
        review_status: input.review_status,
        conflict_group_id: input.conflict_group_id,
        created_by_run_id: input.created_by_run_id,
        source_segment_id: input.source.source_segment_id(),
        source_start_byte: input.source.start_byte(),
        source_end_byte: input.source.end_byte(),
    }
}

fn row_to_record(row: &rusqlite::Row<'_>) -> rusqlite::Result<L1AtomRecord> {
    Ok(L1AtomRecord {
        atom_id: parse_uuid(row.get::<_, String>(0)?)?,
        subject_id: SubjectId::parse(row.get::<_, String>(1)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        l0_id: parse_uuid(row.get::<_, String>(2)?)?,
        atom_type: L1AtomType::parse(&row.get::<_, String>(3)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        confidence: row.get(4)?,
        importance: row.get(5)?,
        sensitivity: Sensitivity::parse(&row.get::<_, String>(6)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        authorization_scope: AuthorizationScope::parse(&row.get::<_, String>(7)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        review_status: ReviewStatus::parse(&row.get::<_, String>(8)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        conflict_group_id: row
            .get::<_, Option<String>>(9)?
            .map(parse_uuid)
            .transpose()?,
        created_by_run_id: parse_uuid(row.get::<_, String>(10)?)?,
        source_segment_id: parse_uuid(row.get::<_, String>(11)?)?,
        source_start_byte: parse_u32(row.get::<_, i64>(12)?)?,
        source_end_byte: parse_u32(row.get::<_, i64>(13)?)?,
    })
}

fn atom_payload_digest(
    subject_id: &SubjectId,
    l0_id: Uuid,
    normalized: &str,
    input: &L1AtomInput,
) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, l0_id.as_bytes());
    update(&mut hasher, input.atom_type.as_str().as_bytes());
    update(&mut hasher, input.content.as_bytes());
    update(&mut hasher, normalized.as_bytes());
    update(&mut hasher, &input.confidence.to_bits().to_be_bytes());
    update(&mut hasher, &input.importance.to_bits().to_be_bytes());
    update(&mut hasher, input.sensitivity.as_str().as_bytes());
    update(&mut hasher, input.authorization_scope.as_str().as_bytes());
    update(&mut hasher, input.review_status.as_str().as_bytes());
    match &input.conflict_group_id {
        Some(value) => update(&mut hasher, value.as_bytes()),
        None => update(&mut hasher, &[]),
    }
    update(&mut hasher, input.created_by_run_id.as_bytes());
    update(&mut hasher, input.source.source_segment_id().as_bytes());
    update(&mut hasher, &input.source.start_byte().to_be_bytes());
    update(&mut hasher, &input.source.end_byte().to_be_bytes());
    match input.expires_at {
        Some(value) => update(&mut hasher, value.to_rfc3339().as_bytes()),
        None => update(&mut hasher, &[]),
    }
    crate::schema::hex(&hasher.finalize())
}

fn parse_uuid(value: String) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn parse_u32(value: i64) -> rusqlite::Result<u32> {
    u32::try_from(value).map_err(|_| rusqlite::Error::InvalidQuery)
}
