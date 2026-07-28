use std::fmt;

use chrono::{DateTime, Utc};
use hippo_domain::SubjectId;
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::{MemoryError, ReviewStatus, map_write_error, schema, validate_subject};

const MAX_SCENE_TITLE_BYTES: usize = 256;
const MAX_SCENE_MEMBERS: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum L2SceneKind {
    LifeEvent,
    WorkMemory,
    RelationshipMemory,
    ConversationCue,
}

impl L2SceneKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LifeEvent => "life_event",
            Self::WorkMemory => "work_memory",
            Self::RelationshipMemory => "relationship_memory",
            Self::ConversationCue => "conversation_cue",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "life_event" => Some(Self::LifeEvent),
            "work_memory" => Some(Self::WorkMemory),
            "relationship_memory" => Some(Self::RelationshipMemory),
            "conversation_cue" => Some(Self::ConversationCue),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SceneRevisionReason {
    InitialDraft,
    HumanMerge,
    HumanSplit,
    HumanFreeze,
    ModelRegeneration,
}

impl SceneRevisionReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InitialDraft => "initial_draft",
            Self::HumanMerge => "human_merge",
            Self::HumanSplit => "human_split",
            Self::HumanFreeze => "human_freeze",
            Self::ModelRegeneration => "model_regeneration",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "initial_draft" => Some(Self::InitialDraft),
            "human_merge" => Some(Self::HumanMerge),
            "human_split" => Some(Self::HumanSplit),
            "human_freeze" => Some(Self::HumanFreeze),
            "model_regeneration" => Some(Self::ModelRegeneration),
            _ => None,
        }
    }

    const fn is_automatic(self) -> bool {
        matches!(self, Self::ModelRegeneration)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SceneTimeRange {
    starts_at: DateTime<Utc>,
    ends_at: DateTime<Utc>,
}

impl SceneTimeRange {
    pub fn new(starts_at: DateTime<Utc>, ends_at: DateTime<Utc>) -> Result<Self, MemoryError> {
        if starts_at > ends_at {
            return Err(MemoryError::InvalidRequest);
        }
        Ok(Self { starts_at, ends_at })
    }

    pub fn starts_at(&self) -> DateTime<Utc> {
        self.starts_at
    }
    pub fn ends_at(&self) -> DateTime<Utc> {
        self.ends_at
    }
}

pub struct L2SceneInput {
    title: String,
    kind: L2SceneKind,
    time_range: Option<SceneTimeRange>,
    review_status: ReviewStatus,
    atom_ids: Vec<Uuid>,
}

impl L2SceneInput {
    pub fn new(
        title: String,
        kind: L2SceneKind,
        time_range: Option<SceneTimeRange>,
        review_status: ReviewStatus,
        atom_ids: impl IntoIterator<Item = Uuid>,
    ) -> Self {
        Self {
            title,
            kind,
            time_range,
            review_status,
            atom_ids: atom_ids.into_iter().collect(),
        }
    }

    fn validate(mut self) -> Result<Self, MemoryError> {
        let normalized = self.title.nfkc().collect::<String>();
        self.title = normalized.trim().to_owned();
        self.atom_ids.sort();
        self.atom_ids.dedup();
        if self.title.is_empty()
            || self.title.len() > MAX_SCENE_TITLE_BYTES
            || self.atom_ids.is_empty()
            || self.atom_ids.len() > MAX_SCENE_MEMBERS
            || self.atom_ids.iter().any(|atom_id| atom_id.is_nil())
        {
            return Err(MemoryError::InvalidRequest);
        }
        Ok(self)
    }
}

impl fmt::Debug for L2SceneInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("L2SceneInput")
            .field("title", &"REDACTED")
            .field("kind", &self.kind)
            .field("time_range", &self.time_range)
            .field("review_status", &self.review_status)
            .field("atom_count", &self.atom_ids.len())
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct L2SceneRecord {
    scene_id: Uuid,
    lineage_id: Uuid,
    parent_scene_id: Option<Uuid>,
    subject_id: SubjectId,
    title: String,
    kind: L2SceneKind,
    time_range: Option<SceneTimeRange>,
    review_status: ReviewStatus,
    revision: u64,
    revision_reason: SceneRevisionReason,
    frozen: bool,
    atom_ids: Vec<Uuid>,
}

impl L2SceneRecord {
    pub fn scene_id(&self) -> Uuid {
        self.scene_id
    }
    pub fn lineage_id(&self) -> Uuid {
        self.lineage_id
    }
    pub fn parent_scene_id(&self) -> Option<Uuid> {
        self.parent_scene_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn kind(&self) -> L2SceneKind {
        self.kind
    }
    pub fn time_range(&self) -> Option<&SceneTimeRange> {
        self.time_range.as_ref()
    }
    pub fn review_status(&self) -> ReviewStatus {
        self.review_status
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn revision_reason(&self) -> SceneRevisionReason {
        self.revision_reason
    }
    pub fn frozen(&self) -> bool {
        self.frozen
    }
    pub fn atom_ids(&self) -> &[Uuid] {
        &self.atom_ids
    }
}

impl fmt::Debug for L2SceneRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("L2SceneRecord")
            .field("scene_id", &self.scene_id)
            .field("lineage_id", &self.lineage_id)
            .field("parent_scene_id", &self.parent_scene_id)
            .field("subject_id", &"REDACTED")
            .field("title", &"REDACTED")
            .field("kind", &self.kind)
            .field("time_range", &self.time_range)
            .field("review_status", &self.review_status)
            .field("revision", &self.revision)
            .field("revision_reason", &self.revision_reason)
            .field("frozen", &self.frozen)
            .field("atom_count", &self.atom_ids.len())
            .finish()
    }
}

pub(crate) fn create(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    request_id: Uuid,
    input: L2SceneInput,
) -> Result<L2SceneRecord, MemoryError> {
    insert_scene(
        transaction,
        subject_id,
        request_id,
        input,
        SceneInsertContext {
            lineage_id: None,
            parent_scene_id: None,
            revision: 1,
            reason: SceneRevisionReason::InitialDraft,
            frozen: false,
        },
    )
}

pub(crate) fn revise(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    scene_id: Uuid,
    request_id: Uuid,
    reason: SceneRevisionReason,
    input: L2SceneInput,
) -> Result<L2SceneRecord, MemoryError> {
    validate_subject(subject_id)?;
    if scene_id.is_nil() || request_id.is_nil() || reason == SceneRevisionReason::InitialDraft {
        return Err(MemoryError::InvalidRequest);
    }
    let lineage_id =
        scene_lineage(transaction, subject_id, scene_id)?.ok_or(MemoryError::NotFound)?;
    if reason.is_automatic() && lineage_is_frozen(transaction, subject_id, lineage_id)? {
        return Err(MemoryError::SceneFrozen);
    }
    let revision = latest_revision(transaction, subject_id, lineage_id)? + 1;
    insert_scene(
        transaction,
        subject_id,
        request_id,
        input,
        SceneInsertContext {
            lineage_id: Some(lineage_id),
            parent_scene_id: Some(scene_id),
            revision,
            reason,
            frozen: reason == SceneRevisionReason::HumanFreeze,
        },
    )
}

struct SceneInsertContext {
    lineage_id: Option<Uuid>,
    parent_scene_id: Option<Uuid>,
    revision: u64,
    reason: SceneRevisionReason,
    frozen: bool,
}

fn insert_scene(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    request_id: Uuid,
    input: L2SceneInput,
    context: SceneInsertContext,
) -> Result<L2SceneRecord, MemoryError> {
    validate_subject(subject_id)?;
    if request_id.is_nil() {
        return Err(MemoryError::InvalidRequest);
    }
    let input = input.validate()?;
    validate_member_atoms(transaction, subject_id, &input.atom_ids)?;
    let scene_id = Uuid::new_v4();
    let lineage_id = context.lineage_id.unwrap_or(scene_id);
    let payload_digest = payload_digest(subject_id, request_id, &input, &context, lineage_id);
    if let Some(record) = replay(transaction, request_id, subject_id, &payload_digest)? {
        return Ok(record);
    }
    let created_at = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT INTO memory_l2_scenes(
                scene_id, subject_id, title, review_status, request_id, payload_sha256,
                created_at, scene_kind, starts_at, ends_at, revision, lineage_id,
                parent_scene_id, revision_reason, frozen
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                scene_id.to_string(),
                subject_id.as_str(),
                input.title,
                input.review_status.as_str(),
                request_id.to_string(),
                payload_digest,
                created_at,
                input.kind.as_str(),
                input
                    .time_range
                    .as_ref()
                    .map(|range| range.starts_at.to_rfc3339()),
                input
                    .time_range
                    .as_ref()
                    .map(|range| range.ends_at.to_rfc3339()),
                i64::try_from(context.revision).map_err(|_| MemoryError::InvalidRequest)?,
                lineage_id.to_string(),
                context.parent_scene_id.map(|value| value.to_string()),
                context.reason.as_str(),
                i64::from(context.frozen),
            ],
        )
        .map_err(map_write_error)?;
    for atom_id in &input.atom_ids {
        let member_digest = member_payload_digest(subject_id, scene_id, *atom_id);
        transaction
            .execute(
                "INSERT INTO memory_scene_members(
                    scene_member_id, subject_id, scene_id, atom_id, request_id,
                    payload_sha256, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    Uuid::new_v4().to_string(),
                    subject_id.as_str(),
                    scene_id.to_string(),
                    atom_id.to_string(),
                    Uuid::new_v4().to_string(),
                    member_digest,
                    created_at,
                ],
            )
            .map_err(map_write_error)?;
    }
    load_scene(transaction, subject_id, scene_id)
}

fn validate_member_atoms(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    atom_ids: &[Uuid],
) -> Result<(), MemoryError> {
    for atom_id in atom_ids {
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

fn scene_lineage(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    scene_id: Uuid,
) -> Result<Option<Uuid>, MemoryError> {
    transaction
        .query_row(
            "SELECT lineage_id FROM memory_l2_scenes
             WHERE subject_id = ?1 AND scene_id = ?2 AND rebuild_status = 'ready'",
            params![subject_id.as_str(), scene_id.to_string()],
            |row| parse_uuid(row.get(0)?),
        )
        .optional()
        .map_err(|_| MemoryError::Database)
}

fn latest_revision(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    lineage_id: Uuid,
) -> Result<u64, MemoryError> {
    let revision = transaction
        .query_row(
            "SELECT COALESCE(MAX(revision), 0) FROM memory_l2_scenes
             WHERE subject_id = ?1 AND lineage_id = ?2 AND rebuild_status = 'ready'",
            params![subject_id.as_str(), lineage_id.to_string()],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    u64::try_from(revision).map_err(|_| MemoryError::Database)
}

fn lineage_is_frozen(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    lineage_id: Uuid,
) -> Result<bool, MemoryError> {
    transaction
        .query_row(
            "SELECT EXISTS (
                 SELECT 1 FROM memory_l2_scenes
                 WHERE subject_id = ?1 AND lineage_id = ?2 AND frozen = 1
                   AND rebuild_status = 'ready'
             )",
            params![subject_id.as_str(), lineage_id.to_string()],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| MemoryError::Database)
}

fn replay(
    transaction: &Transaction<'_>,
    request_id: Uuid,
    subject_id: &SubjectId,
    payload_digest: &str,
) -> Result<Option<L2SceneRecord>, MemoryError> {
    let row = transaction
        .query_row(
            "SELECT scene_id, subject_id, payload_sha256
             FROM memory_l2_scenes WHERE request_id = ?1",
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
    let Some((scene_id, stored_subject, digest)) = row else {
        return Ok(None);
    };
    if &stored_subject != subject_id || digest != payload_digest {
        return Err(MemoryError::IdempotencyConflict);
    }
    load_scene(transaction, subject_id, scene_id).map(Some)
}

fn load_scene(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    scene_id: Uuid,
) -> Result<L2SceneRecord, MemoryError> {
    let mut record = transaction
        .query_row(
            "SELECT scene_id, lineage_id, parent_scene_id, subject_id, title, scene_kind,
                    starts_at, ends_at, review_status, revision, revision_reason, frozen
             FROM memory_l2_scenes
             WHERE subject_id = ?1 AND scene_id = ?2 AND rebuild_status = 'ready'",
            params![subject_id.as_str(), scene_id.to_string()],
            |row| {
                let starts_at = row.get::<_, Option<String>>(6)?;
                let ends_at = row.get::<_, Option<String>>(7)?;
                let time_range = match (starts_at, ends_at) {
                    (Some(start), Some(end)) => Some(SceneTimeRange {
                        starts_at: parse_time(&start)?,
                        ends_at: parse_time(&end)?,
                    }),
                    (None, None) => None,
                    _ => return Err(rusqlite::Error::InvalidQuery),
                };
                Ok(L2SceneRecord {
                    scene_id: parse_uuid(row.get(0)?)?,
                    lineage_id: parse_uuid(row.get(1)?)?,
                    parent_scene_id: row
                        .get::<_, Option<String>>(2)?
                        .map(parse_uuid)
                        .transpose()?,
                    subject_id: SubjectId::parse(row.get::<_, String>(3)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                    title: row.get(4)?,
                    kind: L2SceneKind::parse(&row.get::<_, String>(5)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    time_range,
                    review_status: ReviewStatus::parse(&row.get::<_, String>(8)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    revision: parse_u64(row.get::<_, i64>(9)?)?,
                    revision_reason: SceneRevisionReason::parse(&row.get::<_, String>(10)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    frozen: row.get::<_, bool>(11)?,
                    atom_ids: Vec::new(),
                })
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)?
        .ok_or(MemoryError::NotFound)?;
    record.atom_ids = scene_members(transaction, subject_id, scene_id)?;
    Ok(record)
}

fn scene_members(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    scene_id: Uuid,
) -> Result<Vec<Uuid>, MemoryError> {
    let mut statement = transaction
        .prepare(
            "SELECT atom_id FROM memory_scene_members
             WHERE subject_id = ?1 AND scene_id = ?2
             ORDER BY atom_id",
        )
        .map_err(|_| MemoryError::Database)?;
    statement
        .query_map(params![subject_id.as_str(), scene_id.to_string()], |row| {
            parse_uuid(row.get(0)?)
        })
        .map_err(|_| MemoryError::Database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Database)
}

fn payload_digest(
    subject_id: &SubjectId,
    request_id: Uuid,
    input: &L2SceneInput,
    context: &SceneInsertContext,
    lineage_id: Uuid,
) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/l2-scene/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, request_id.as_bytes());
    update(&mut hasher, input.title.as_bytes());
    update(&mut hasher, input.kind.as_str().as_bytes());
    update(&mut hasher, input.review_status.as_str().as_bytes());
    update(&mut hasher, &context.revision.to_be_bytes());
    update(&mut hasher, context.reason.as_str().as_bytes());
    update(&mut hasher, &[u8::from(context.frozen)]);
    update(&mut hasher, lineage_id.as_bytes());
    match context.parent_scene_id {
        Some(parent) => update(&mut hasher, parent.as_bytes()),
        None => update(&mut hasher, &[]),
    }
    match &input.time_range {
        Some(range) => {
            update(&mut hasher, range.starts_at.to_rfc3339().as_bytes());
            update(&mut hasher, range.ends_at.to_rfc3339().as_bytes());
        }
        None => {
            update(&mut hasher, &[]);
            update(&mut hasher, &[]);
        }
    }
    for atom_id in &input.atom_ids {
        update(&mut hasher, atom_id.as_bytes());
    }
    schema::hex(&hasher.finalize())
}

fn member_payload_digest(subject_id: &SubjectId, scene_id: Uuid, atom_id: Uuid) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/scene-member/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, scene_id.as_bytes());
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

fn parse_time(value: &str) -> rusqlite::Result<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value)
        .map(|value| value.with_timezone(&Utc))
        .map_err(|_| rusqlite::Error::InvalidQuery)
}

fn parse_u64(value: i64) -> rusqlite::Result<u64> {
    u64::try_from(value).map_err(|_| rusqlite::Error::InvalidQuery)
}
