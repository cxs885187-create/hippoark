use std::fmt;

use hippo_domain::SubjectId;
use rusqlite::{OptionalExtension, Transaction, params};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::{MemoryError, ReviewStatus, map_write_error, schema, validate_subject};

const MAX_PERSONA_FIELDS: usize = 64;
const MAX_PERSONA_VALUE_BYTES: usize = 512;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PersonaFieldKind {
    PreferredName,
    LanguageOrDialect,
    CommunicationPace,
    InterestEntry,
    SensitiveBoundary,
    NarrativeTheme,
    CompletedTheme,
    UnfinishedTheme,
}

impl PersonaFieldKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PreferredName => "preferred_name",
            Self::LanguageOrDialect => "language_or_dialect",
            Self::CommunicationPace => "communication_pace",
            Self::InterestEntry => "interest_entry",
            Self::SensitiveBoundary => "sensitive_boundary",
            Self::NarrativeTheme => "narrative_theme",
            Self::CompletedTheme => "completed_theme",
            Self::UnfinishedTheme => "unfinished_theme",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "preferred_name" => Some(Self::PreferredName),
            "language_or_dialect" => Some(Self::LanguageOrDialect),
            "communication_pace" => Some(Self::CommunicationPace),
            "interest_entry" => Some(Self::InterestEntry),
            "sensitive_boundary" => Some(Self::SensitiveBoundary),
            "narrative_theme" => Some(Self::NarrativeTheme),
            "completed_theme" => Some(Self::CompletedTheme),
            "unfinished_theme" => Some(Self::UnfinishedTheme),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum PersonaValidationError {
    #[error("persona JSON is invalid")]
    InvalidJson,
    #[error("persona field kind is not whitelisted")]
    UnknownFieldKind,
    #[error("persona field contains a forbidden inference")]
    ForbiddenInference,
    #[error("persona field must cite source atoms")]
    MissingSourceAtoms,
    #[error("persona field value is invalid")]
    InvalidValue,
}

#[derive(Clone, Eq, PartialEq)]
pub struct PersonaCandidate {
    kind: PersonaFieldKind,
    value: String,
    source_atom_ids: Vec<Uuid>,
    confidence: OrderedConfidence,
}

impl PersonaCandidate {
    pub fn new(
        kind: PersonaFieldKind,
        value: String,
        source_atom_ids: Vec<Uuid>,
        confidence: f64,
    ) -> Self {
        Self {
            kind,
            value,
            source_atom_ids,
            confidence: OrderedConfidence(confidence),
        }
    }

    pub fn validate(mut self) -> Result<PersonaFieldRecord, PersonaValidationError> {
        let normalized = self.value.nfkc().collect::<String>();
        self.value = normalized.trim().to_owned();
        self.source_atom_ids.sort();
        self.source_atom_ids.dedup();
        if contains_forbidden_inference(&self.value) {
            return Err(PersonaValidationError::ForbiddenInference);
        }
        if self.source_atom_ids.is_empty() {
            return Err(PersonaValidationError::MissingSourceAtoms);
        }
        if self.value.is_empty()
            || self.value.len() > MAX_PERSONA_VALUE_BYTES
            || self.source_atom_ids.iter().any(|atom_id| atom_id.is_nil())
            || !self.confidence.0.is_finite()
            || !(0.0..=1.0).contains(&self.confidence.0)
        {
            return Err(PersonaValidationError::InvalidValue);
        }
        Ok(PersonaFieldRecord {
            field_id: Uuid::nil(),
            kind: self.kind,
            value: self.value,
            source_atom_ids: self.source_atom_ids,
            confidence: self.confidence.0,
        })
    }
}

impl fmt::Debug for PersonaCandidate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PersonaCandidate")
            .field("kind", &self.kind)
            .field("value", &"REDACTED")
            .field("source_atom_count", &self.source_atom_ids.len())
            .field("confidence", &self.confidence.0)
            .finish()
    }
}

#[derive(Clone, Copy)]
struct OrderedConfidence(f64);

impl PartialEq for OrderedConfidence {
    fn eq(&self, other: &Self) -> bool {
        self.0.to_bits() == other.0.to_bits()
    }
}

impl Eq for OrderedConfidence {}

pub struct PersonaInput {
    review_status: ReviewStatus,
    candidates: Vec<PersonaCandidate>,
}

impl PersonaInput {
    pub fn new(
        review_status: ReviewStatus,
        candidates: impl IntoIterator<Item = PersonaCandidate>,
    ) -> Self {
        Self {
            review_status,
            candidates: candidates.into_iter().collect(),
        }
    }

    fn validate(self) -> Result<Vec<PersonaFieldRecord>, PersonaValidationError> {
        if self.candidates.is_empty() || self.candidates.len() > MAX_PERSONA_FIELDS {
            return Err(PersonaValidationError::InvalidValue);
        }
        self.candidates
            .into_iter()
            .map(PersonaCandidate::validate)
            .collect()
    }
}

impl fmt::Debug for PersonaInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PersonaInput")
            .field("review_status", &self.review_status)
            .field("field_count", &self.candidates.len())
            .finish()
    }
}

#[derive(Clone, PartialEq)]
pub struct PersonaFieldRecord {
    field_id: Uuid,
    kind: PersonaFieldKind,
    value: String,
    source_atom_ids: Vec<Uuid>,
    confidence: f64,
}

impl PersonaFieldRecord {
    pub fn field_id(&self) -> Uuid {
        self.field_id
    }
    pub fn kind(&self) -> PersonaFieldKind {
        self.kind
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    pub fn source_atom_ids(&self) -> &[Uuid] {
        &self.source_atom_ids
    }
    pub fn confidence(&self) -> f64 {
        self.confidence
    }
}

impl fmt::Debug for PersonaFieldRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PersonaFieldRecord")
            .field("field_id", &self.field_id)
            .field("kind", &self.kind)
            .field("value", &"REDACTED")
            .field("source_atom_count", &self.source_atom_ids.len())
            .field("confidence", &self.confidence)
            .finish()
    }
}

#[derive(Clone, PartialEq)]
pub struct PersonaProfileRecord {
    profile_id: Uuid,
    subject_id: SubjectId,
    version: u64,
    review_status: ReviewStatus,
    fields: Vec<PersonaFieldRecord>,
}

impl PersonaProfileRecord {
    pub fn profile_id(&self) -> Uuid {
        self.profile_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn version(&self) -> u64 {
        self.version
    }
    pub fn review_status(&self) -> ReviewStatus {
        self.review_status
    }
    pub fn fields(&self) -> &[PersonaFieldRecord] {
        &self.fields
    }
}

impl fmt::Debug for PersonaProfileRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PersonaProfileRecord")
            .field("profile_id", &self.profile_id)
            .field("subject_id", &"REDACTED")
            .field("version", &self.version)
            .field("review_status", &self.review_status)
            .field("field_count", &self.fields.len())
            .finish()
    }
}

pub struct PersonaJsonDraft {
    candidates: Vec<PersonaCandidate>,
}

impl PersonaJsonDraft {
    pub fn parse(source: &str) -> Result<Self, PersonaValidationError> {
        let raw: RawPersonaDraft =
            serde_json::from_str(source).map_err(|_| PersonaValidationError::InvalidJson)?;
        if raw.fields.is_empty() || raw.fields.len() > MAX_PERSONA_FIELDS {
            return Err(PersonaValidationError::InvalidValue);
        }
        let candidates = raw
            .fields
            .into_iter()
            .map(|field| {
                let kind = PersonaFieldKind::parse(&field.kind)
                    .ok_or(PersonaValidationError::UnknownFieldKind)?;
                let candidate = PersonaCandidate::new(
                    kind,
                    field.value,
                    field.source_atom_ids,
                    field.confidence,
                );
                candidate.clone().validate()?;
                Ok(candidate)
            })
            .collect::<Result<Vec<_>, PersonaValidationError>>()?;
        Ok(Self { candidates })
    }

    pub fn into_input(
        self,
        review_status: ReviewStatus,
    ) -> Result<PersonaInput, PersonaValidationError> {
        Ok(PersonaInput::new(review_status, self.candidates))
    }
}

impl fmt::Debug for PersonaJsonDraft {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PersonaJsonDraft")
            .field("field_count", &self.candidates.len())
            .finish()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPersonaDraft {
    fields: Vec<RawPersonaField>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPersonaField {
    kind: String,
    value: String,
    source_atom_ids: Vec<Uuid>,
    confidence: f64,
}

pub(crate) fn create_profile(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    request_id: Uuid,
    input: PersonaInput,
) -> Result<PersonaProfileRecord, MemoryError> {
    validate_subject(subject_id)?;
    if request_id.is_nil() {
        return Err(MemoryError::InvalidRequest);
    }
    let review_status = input.review_status;
    let fields = input.validate().map_err(|_| MemoryError::InvalidRequest)?;
    validate_source_atoms(transaction, subject_id, &fields)?;
    let version = next_version(transaction, subject_id)?;
    let payload_digest =
        profile_payload_digest(subject_id, request_id, review_status, version, &fields);
    if let Some(record) = replay(transaction, request_id, subject_id, &payload_digest)? {
        return Ok(record);
    }
    let profile_id = Uuid::new_v4();
    let created_at = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT INTO memory_l3_profiles(
                profile_id, subject_id, version, review_status, request_id,
                payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                profile_id.to_string(),
                subject_id.as_str(),
                i64::try_from(version).map_err(|_| MemoryError::InvalidRequest)?,
                review_status.as_str(),
                request_id.to_string(),
                payload_digest,
                created_at,
            ],
        )
        .map_err(map_write_error)?;
    for field in fields {
        let field_id = Uuid::new_v4();
        let field_digest = field_payload_digest(subject_id, profile_id, field_id, &field);
        transaction
            .execute(
                "INSERT INTO memory_l3_profile_fields(
                    field_id, profile_id, subject_id, field_kind, field_value,
                    confidence, request_id, payload_sha256, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    field_id.to_string(),
                    profile_id.to_string(),
                    subject_id.as_str(),
                    field.kind.as_str(),
                    field.value,
                    field.confidence,
                    Uuid::new_v4().to_string(),
                    field_digest,
                    created_at,
                ],
            )
            .map_err(map_write_error)?;
        for atom_id in field.source_atom_ids {
            let source_digest = field_source_payload_digest(subject_id, field_id, atom_id);
            transaction
                .execute(
                    "INSERT INTO memory_l3_profile_field_sources(
                        field_source_id, field_id, subject_id, atom_id, payload_sha256, created_at
                     ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![
                        Uuid::new_v4().to_string(),
                        field_id.to_string(),
                        subject_id.as_str(),
                        atom_id.to_string(),
                        source_digest,
                        created_at,
                    ],
                )
                .map_err(map_write_error)?;
        }
    }
    load_profile(transaction, subject_id, profile_id)
}

fn validate_source_atoms(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    fields: &[PersonaFieldRecord],
) -> Result<(), MemoryError> {
    for atom_id in fields.iter().flat_map(PersonaFieldRecord::source_atom_ids) {
        let status = transaction
            .query_row(
                "SELECT review_status FROM memory_l1_atoms
                 WHERE subject_id = ?1 AND atom_id = ?2
                   AND NOT EXISTS (
                       SELECT 1 FROM memory_tombstones t
                       WHERE t.subject_id = memory_l1_atoms.subject_id
                         AND ((t.target_kind = 'l1_atom' AND t.target_id = memory_l1_atoms.atom_id)
                           OR (t.target_kind = 'l0_turn' AND t.target_id = memory_l1_atoms.l0_id))
                   )",
                params![subject_id.as_str(), atom_id.to_string()],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(|_| MemoryError::Database)?;
        if status.as_deref() != Some(ReviewStatus::Approved.as_str()) {
            return Err(MemoryError::InvalidSource);
        }
    }
    Ok(())
}

fn next_version(transaction: &Transaction<'_>, subject_id: &SubjectId) -> Result<u64, MemoryError> {
    let version = transaction
        .query_row(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM memory_l3_profiles WHERE subject_id = ?1",
            [subject_id.as_str()],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    u64::try_from(version).map_err(|_| MemoryError::Database)
}

fn replay(
    transaction: &Transaction<'_>,
    request_id: Uuid,
    subject_id: &SubjectId,
    payload_digest: &str,
) -> Result<Option<PersonaProfileRecord>, MemoryError> {
    let row = transaction
        .query_row(
            "SELECT profile_id, subject_id, payload_sha256
             FROM memory_l3_profiles WHERE request_id = ?1",
            [request_id.to_string()],
            |row| {
                Ok((
                    parse_uuid(row.get(0)?)?,
                    SubjectId::parse(row.get::<_, String>(1)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                    row.get::<_, String>(2)?,
                ))
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    let Some((profile_id, stored_subject, digest)) = row else {
        return Ok(None);
    };
    if &stored_subject != subject_id || digest != payload_digest {
        return Err(MemoryError::IdempotencyConflict);
    }
    load_profile(transaction, subject_id, profile_id).map(Some)
}

fn load_profile(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    profile_id: Uuid,
) -> Result<PersonaProfileRecord, MemoryError> {
    let (stored_subject, version, review_status) = transaction
        .query_row(
            "SELECT subject_id, version, review_status FROM memory_l3_profiles
             WHERE subject_id = ?1 AND profile_id = ?2 AND rebuild_status = 'ready'",
            params![subject_id.as_str(), profile_id.to_string()],
            |row| {
                Ok((
                    SubjectId::parse(row.get::<_, String>(0)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                    parse_u64(row.get::<_, i64>(1)?)?,
                    ReviewStatus::parse(&row.get::<_, String>(2)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                ))
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)?
        .ok_or(MemoryError::NotFound)?;
    let fields = load_fields(transaction, subject_id, profile_id)?;
    Ok(PersonaProfileRecord {
        profile_id,
        subject_id: stored_subject,
        version,
        review_status,
        fields,
    })
}

fn load_fields(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    profile_id: Uuid,
) -> Result<Vec<PersonaFieldRecord>, MemoryError> {
    let mut statement = transaction
        .prepare(
            "SELECT field_id, field_kind, field_value, confidence
             FROM memory_l3_profile_fields
             WHERE subject_id = ?1 AND profile_id = ?2
             ORDER BY field_kind, field_id",
        )
        .map_err(|_| MemoryError::Database)?;
    let fields = statement
        .query_map(
            params![subject_id.as_str(), profile_id.to_string()],
            |row| {
                Ok(PersonaFieldRecord {
                    field_id: parse_uuid(row.get(0)?)?,
                    kind: PersonaFieldKind::parse(&row.get::<_, String>(1)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    value: row.get(2)?,
                    confidence: row.get(3)?,
                    source_atom_ids: Vec::new(),
                })
            },
        )
        .map_err(|_| MemoryError::Database)?;
    fields
        .map(|field| {
            let mut field = field.map_err(|_| MemoryError::Database)?;
            field.source_atom_ids = field_sources(transaction, subject_id, field.field_id)?;
            Ok(field)
        })
        .collect()
}

fn field_sources(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    field_id: Uuid,
) -> Result<Vec<Uuid>, MemoryError> {
    let mut statement = transaction
        .prepare(
            "SELECT atom_id FROM memory_l3_profile_field_sources
             WHERE subject_id = ?1 AND field_id = ?2
             ORDER BY atom_id",
        )
        .map_err(|_| MemoryError::Database)?;
    statement
        .query_map(params![subject_id.as_str(), field_id.to_string()], |row| {
            parse_uuid(row.get(0)?)
        })
        .map_err(|_| MemoryError::Database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Database)
}

fn contains_forbidden_inference(value: &str) -> bool {
    const TERMS: &[&str] = &[
        "阿尔茨海默",
        "认知障碍",
        "健忘症",
        "痴呆",
        "抑郁",
        "焦虑",
        "焦虑症",
        "精神病",
        "精神状态",
        "心理",
        "人格",
        "性格",
        "性格缺陷",
        "创伤",
        "依恋",
        "害怕被家人抛弃",
        "家庭动机",
        "控制家人",
        "不爱子女",
        "怨恨家人",
        "ptsd",
    ];
    let normalized = value.nfkc().collect::<String>().to_lowercase();
    TERMS.iter().any(|term| normalized.contains(term))
}

fn profile_payload_digest(
    subject_id: &SubjectId,
    request_id: Uuid,
    review_status: ReviewStatus,
    version: u64,
    fields: &[PersonaFieldRecord],
) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/persona-profile/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, request_id.as_bytes());
    update(&mut hasher, review_status.as_str().as_bytes());
    update(&mut hasher, &version.to_be_bytes());
    for field in fields {
        update(&mut hasher, field.kind.as_str().as_bytes());
        update(&mut hasher, field.value.as_bytes());
        update(&mut hasher, &field.confidence.to_bits().to_be_bytes());
        for atom_id in &field.source_atom_ids {
            update(&mut hasher, atom_id.as_bytes());
        }
    }
    schema::hex(&hasher.finalize())
}

fn field_payload_digest(
    subject_id: &SubjectId,
    profile_id: Uuid,
    field_id: Uuid,
    field: &PersonaFieldRecord,
) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/persona-field/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, profile_id.as_bytes());
    update(&mut hasher, field_id.as_bytes());
    update(&mut hasher, field.kind.as_str().as_bytes());
    update(&mut hasher, field.value.as_bytes());
    update(&mut hasher, &field.confidence.to_bits().to_be_bytes());
    schema::hex(&hasher.finalize())
}

fn field_source_payload_digest(subject_id: &SubjectId, field_id: Uuid, atom_id: Uuid) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/persona-field-source/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, field_id.as_bytes());
    update(&mut hasher, atom_id.as_bytes());
    schema::hex(&hasher.finalize())
}

fn update(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

fn parse_uuid(value: String) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}

fn parse_u64(value: i64) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|_| rusqlite::Error::InvalidQuery)
}
