use std::fmt;

use hippo_domain::SubjectId;
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;

use crate::{MemoryError, ReviewStatus, map_write_error, schema, validate_subject};

const MAX_CONFLICT_KIND_BYTES: usize = 128;
const MAX_CONFLICT_NOTE_BYTES: usize = 2048;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConflictStatus {
    Unresolved,
    Resolved,
}

impl ConflictStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unresolved => "unresolved",
            Self::Resolved => "resolved",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "unresolved" => Some(Self::Unresolved),
            "resolved" => Some(Self::Resolved),
            _ => None,
        }
    }
}

pub struct ConflictInput {
    member_ids: Vec<Uuid>,
    kind: String,
    note: String,
    status: ConflictStatus,
    resolved_atom_id: Option<Uuid>,
}

impl ConflictInput {
    pub fn new(
        member_ids: impl IntoIterator<Item = Uuid>,
        kind: String,
        note: String,
        status: ConflictStatus,
        resolved_atom_id: Option<Uuid>,
    ) -> Self {
        Self {
            member_ids: member_ids.into_iter().collect(),
            kind,
            note,
            status,
            resolved_atom_id,
        }
    }

    fn validate(mut self) -> Result<Self, MemoryError> {
        self.member_ids.sort();
        self.member_ids.dedup();
        let kind = self.kind.nfkc().collect::<String>();
        self.kind = kind.trim().to_owned();
        let note = self.note.nfkc().collect::<String>();
        self.note = note.trim().to_owned();
        if self.member_ids.len() < 2
            || self.member_ids.iter().any(|atom_id| atom_id.is_nil())
            || self.kind.is_empty()
            || self.kind.len() > MAX_CONFLICT_KIND_BYTES
            || self.note.is_empty()
            || self.note.len() > MAX_CONFLICT_NOTE_BYTES
            || self
                .resolved_atom_id
                .is_some_and(|atom_id| atom_id.is_nil())
            || (self.status == ConflictStatus::Resolved
                && self
                    .resolved_atom_id
                    .is_none_or(|atom_id| !self.member_ids.contains(&atom_id)))
            || (self.status == ConflictStatus::Unresolved && self.resolved_atom_id.is_some())
        {
            return Err(MemoryError::InvalidRequest);
        }
        Ok(self)
    }
}

impl fmt::Debug for ConflictInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConflictInput")
            .field("member_count", &self.member_ids.len())
            .field("kind", &self.kind)
            .field("note", &"REDACTED")
            .field("status", &self.status)
            .field("resolved_atom_id", &"REDACTED")
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ConflictRecord {
    conflict_id: Uuid,
    conflict_group_id: Uuid,
    subject_id: SubjectId,
    member_ids: Vec<Uuid>,
    kind: String,
    status: ConflictStatus,
    resolved_atom_id: Option<Uuid>,
}

impl ConflictRecord {
    pub fn conflict_id(&self) -> Uuid {
        self.conflict_id
    }
    pub fn conflict_group_id(&self) -> Uuid {
        self.conflict_group_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn member_ids(&self) -> &[Uuid] {
        &self.member_ids
    }
    pub fn kind(&self) -> &str {
        &self.kind
    }
    pub fn status(&self) -> ConflictStatus {
        self.status
    }
    pub fn resolved_atom_id(&self) -> Option<Uuid> {
        self.resolved_atom_id
    }
}

impl fmt::Debug for ConflictRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ConflictRecord")
            .field("conflict_id", &self.conflict_id)
            .field("conflict_group_id", &self.conflict_group_id)
            .field("subject_id", &"REDACTED")
            .field("member_count", &self.member_ids.len())
            .field("kind", &self.kind)
            .field("status", &self.status)
            .field("resolved_atom_id", &"REDACTED")
            .finish()
    }
}

pub(crate) fn record(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    request_id: Uuid,
    input: ConflictInput,
) -> Result<ConflictRecord, MemoryError> {
    validate_subject(subject_id)?;
    if request_id.is_nil() {
        return Err(MemoryError::InvalidRequest);
    }
    let input = input.validate()?;
    validate_member_atoms(transaction, subject_id, &input.member_ids)?;
    let payload_digest = payload_digest(subject_id, request_id, &input);
    if let Some(record) = replay(transaction, request_id, subject_id, &payload_digest)? {
        return Ok(record);
    }
    let conflict_id = Uuid::new_v4();
    let conflict_group_id = Uuid::new_v4();
    let created_at = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT INTO memory_conflicts(
                conflict_id, subject_id, conflict_group_id, status, request_id,
                payload_sha256, created_at, conflict_kind, resolved_atom_id
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                conflict_id.to_string(),
                subject_id.as_str(),
                conflict_group_id.to_string(),
                input.status.as_str(),
                request_id.to_string(),
                payload_digest,
                created_at,
                input.kind,
                input.resolved_atom_id.map(|atom_id| atom_id.to_string()),
            ],
        )
        .map_err(map_write_error)?;
    for atom_id in &input.member_ids {
        let member_digest = member_payload_digest(subject_id, conflict_group_id, *atom_id);
        transaction
            .execute(
                "INSERT INTO memory_conflict_members(
                    conflict_member_id, subject_id, conflict_group_id, atom_id,
                    payload_sha256, created_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    Uuid::new_v4().to_string(),
                    subject_id.as_str(),
                    conflict_group_id.to_string(),
                    atom_id.to_string(),
                    member_digest,
                    created_at,
                ],
            )
            .map_err(map_write_error)?;
    }
    Ok(ConflictRecord {
        conflict_id,
        conflict_group_id,
        subject_id: subject_id.clone(),
        member_ids: input.member_ids,
        kind: input.kind,
        status: input.status,
        resolved_atom_id: input.resolved_atom_id,
    })
}

fn validate_member_atoms(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    member_ids: &[Uuid],
) -> Result<(), MemoryError> {
    for atom_id in member_ids {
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

fn replay(
    transaction: &Transaction<'_>,
    request_id: Uuid,
    subject_id: &SubjectId,
    payload_digest: &str,
) -> Result<Option<ConflictRecord>, MemoryError> {
    let row = transaction
        .query_row(
            "SELECT conflict_id, subject_id, conflict_group_id, status, conflict_kind,
                    resolved_atom_id, payload_sha256
             FROM memory_conflicts WHERE request_id = ?1",
            [request_id.to_string()],
            |row| {
                Ok((
                    parse_uuid(row.get(0)?)?,
                    SubjectId::parse(row.get::<_, String>(1)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                    parse_uuid(row.get(2)?)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?
                        .map(parse_uuid)
                        .transpose()?,
                    row.get::<_, String>(6)?,
                ))
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    let Some((conflict_id, stored_subject, group_id, status, kind, resolved, digest)) = row else {
        return Ok(None);
    };
    if &stored_subject != subject_id || digest != payload_digest {
        return Err(MemoryError::IdempotencyConflict);
    }
    let mut members = members(transaction, subject_id, group_id)?;
    members.sort();
    Ok(Some(ConflictRecord {
        conflict_id,
        conflict_group_id: group_id,
        subject_id: stored_subject,
        member_ids: members,
        kind,
        status: ConflictStatus::parse(&status).ok_or(MemoryError::Database)?,
        resolved_atom_id: resolved,
    }))
}

fn members(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    group_id: Uuid,
) -> Result<Vec<Uuid>, MemoryError> {
    let mut statement = transaction
        .prepare(
            "SELECT atom_id FROM memory_conflict_members
             WHERE subject_id = ?1 AND conflict_group_id = ?2
             ORDER BY atom_id",
        )
        .map_err(|_| MemoryError::Database)?;
    statement
        .query_map(params![subject_id.as_str(), group_id.to_string()], |row| {
            parse_uuid(row.get(0)?)
        })
        .map_err(|_| MemoryError::Database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Database)
}

fn payload_digest(subject_id: &SubjectId, request_id: Uuid, input: &ConflictInput) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/conflict/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, request_id.as_bytes());
    update(&mut hasher, input.kind.as_bytes());
    update(&mut hasher, input.note.as_bytes());
    update(&mut hasher, input.status.as_str().as_bytes());
    for atom_id in &input.member_ids {
        update(&mut hasher, atom_id.as_bytes());
    }
    match input.resolved_atom_id {
        Some(atom_id) => update(&mut hasher, atom_id.as_bytes()),
        None => update(&mut hasher, &[]),
    }
    schema::hex(&hasher.finalize())
}

fn member_payload_digest(subject_id: &SubjectId, group_id: Uuid, atom_id: Uuid) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/conflict-member/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, group_id.as_bytes());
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
