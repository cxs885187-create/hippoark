use std::fmt;

use hippo_domain::SubjectId;
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{MemoryError, map_write_error, schema, validate_subject};

const MAX_REASON_CODE_BYTES: usize = 64;
const TARGET_KIND: &str = "source_segment";

#[derive(Clone, Eq, PartialEq)]
pub struct SourceRetractionRequest {
    request_id: Uuid,
    subject_id: SubjectId,
    source_segment_id: Uuid,
    reason_code: String,
}

impl SourceRetractionRequest {
    pub fn new(
        request_id: Uuid,
        subject_id: SubjectId,
        source_segment_id: Uuid,
        reason_code: impl AsRef<str>,
    ) -> Result<Self, MemoryError> {
        validate_subject(&subject_id)?;
        let reason_code = reason_code.as_ref();
        if request_id.is_nil() || source_segment_id.is_nil() || !valid_reason_code(reason_code) {
            return Err(MemoryError::InvalidRequest);
        }
        Ok(Self {
            request_id,
            subject_id,
            source_segment_id,
            reason_code: reason_code.to_owned(),
        })
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }

    pub fn source_segment_id(&self) -> Uuid {
        self.source_segment_id
    }

    pub fn reason_code(&self) -> &str {
        &self.reason_code
    }
}

impl fmt::Debug for SourceRetractionRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SourceRetractionRequest")
            .field("request_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("source_segment_id", &"REDACTED")
            .field("reason_code", &self.reason_code)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct SourceRetractionReceipt {
    tombstone_id: Uuid,
    subject_id: SubjectId,
    source_segment_id: Uuid,
    request_id: Uuid,
    reason_code: String,
    affected_l0_rows: u64,
    affected_atom_rows: u64,
    affected_scene_rows: u64,
    affected_persona_rows: u64,
}

impl SourceRetractionReceipt {
    pub fn tombstone_id(&self) -> Uuid {
        self.tombstone_id
    }

    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }

    pub fn source_segment_id(&self) -> Uuid {
        self.source_segment_id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn reason_code(&self) -> &str {
        &self.reason_code
    }

    pub fn affected_l0_rows(&self) -> u64 {
        self.affected_l0_rows
    }

    pub fn affected_atom_rows(&self) -> u64 {
        self.affected_atom_rows
    }

    pub fn affected_scene_rows(&self) -> u64 {
        self.affected_scene_rows
    }

    pub fn affected_persona_rows(&self) -> u64 {
        self.affected_persona_rows
    }
}

impl fmt::Debug for SourceRetractionReceipt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SourceRetractionReceipt")
            .field("tombstone_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("source_segment_id", &"REDACTED")
            .field("request_id", &"REDACTED")
            .field("reason_code", &self.reason_code)
            .field("affected_l0_rows", &self.affected_l0_rows)
            .field("affected_atom_rows", &self.affected_atom_rows)
            .field("affected_scene_rows", &self.affected_scene_rows)
            .field("affected_persona_rows", &self.affected_persona_rows)
            .finish()
    }
}

pub(crate) fn retract_source(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<SourceRetractionReceipt, MemoryError> {
    let payload_digest = retraction_payload_digest(request);
    if let Some(stored) = find_replay(transaction, request.request_id)? {
        if stored.subject_id != request.subject_id.as_str()
            || stored.target_kind != TARGET_KIND
            || stored.target_id != request.source_segment_id.to_string()
            || stored.reason_code != request.reason_code.as_str()
            || stored.request_id != request.request_id.to_string()
            || stored.payload_digest != payload_digest
        {
            return Err(MemoryError::IdempotencyConflict);
        }
        return Ok(SourceRetractionReceipt {
            tombstone_id: parse_uuid(stored.tombstone_id).map_err(|_| MemoryError::Database)?,
            subject_id: request.subject_id.clone(),
            source_segment_id: request.source_segment_id,
            request_id: request.request_id,
            reason_code: request.reason_code.clone(),
            affected_l0_rows: 0,
            affected_atom_rows: 0,
            affected_scene_rows: 0,
            affected_persona_rows: 0,
        });
    }
    if target_already_tombstoned(transaction, request)? {
        return Err(MemoryError::IdempotencyConflict);
    }

    let affected_l0_rows = count_l0(transaction, request)?;
    if affected_l0_rows == 0 {
        return Err(MemoryError::NotFound);
    }
    let affected_atom_rows = count_affected_atoms(transaction, request)?;
    let affected_scene_rows = count_affected_scenes(transaction, request)?;
    let affected_persona_rows = count_affected_personas(transaction, request)?;

    let receipt = SourceRetractionReceipt {
        tombstone_id: Uuid::new_v4(),
        subject_id: request.subject_id.clone(),
        source_segment_id: request.source_segment_id,
        request_id: request.request_id,
        reason_code: request.reason_code.clone(),
        affected_l0_rows,
        affected_atom_rows,
        affected_scene_rows,
        affected_persona_rows,
    };
    transaction
        .execute(
            "INSERT INTO memory_tombstones(
                tombstone_id, subject_id, target_kind, target_id, reason_code,
                request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                receipt.tombstone_id.to_string(),
                request.subject_id.as_str(),
                TARGET_KIND,
                request.source_segment_id.to_string(),
                request.reason_code.as_str(),
                request.request_id.to_string(),
                payload_digest,
                chrono::Utc::now().to_rfc3339(),
            ],
        )
        .map_err(map_write_error)?;

    mark_derived_targets_rebuilding(transaction, request)?;
    delete_derived_payloads(transaction, request)?;
    delete_source_payloads(transaction, request)?;

    Ok(receipt)
}

fn mark_derived_targets_rebuilding(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<(), MemoryError> {
    let now = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT OR IGNORE INTO memory_rebuild_targets(
                subject_id, source_segment_id, target_kind, target_id, status, request_id, created_at
             )
             SELECT ?1, ?2, 'l2_scene', sm.scene_id, 'rebuilding', ?3, ?4
             FROM memory_scene_members sm
             JOIN memory_source_links s
               ON s.atom_id = sm.atom_id AND s.subject_id = sm.subject_id
             WHERE sm.subject_id = ?1 AND s.source_segment_id = ?2
             GROUP BY sm.scene_id",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string(),
                request.request_id.to_string(),
                now.as_str(),
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "INSERT OR IGNORE INTO memory_rebuild_targets(
                subject_id, source_segment_id, target_kind, target_id, status, request_id, created_at
             )
             SELECT ?1, ?2, 'l3_profile', f.profile_id, 'rebuilding', ?3, ?4
             FROM memory_l3_profile_fields f
             JOIN memory_l3_profile_field_sources fs
               ON fs.field_id = f.field_id AND fs.subject_id = f.subject_id
             JOIN memory_source_links s
               ON s.atom_id = fs.atom_id AND s.subject_id = fs.subject_id
             WHERE f.subject_id = ?1 AND s.source_segment_id = ?2
             GROUP BY f.profile_id",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string(),
                request.request_id.to_string(),
                now.as_str(),
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "UPDATE memory_l2_scenes
             SET rebuild_status = 'rebuilding', title = '[rebuilding]'
             WHERE subject_id = ?1
               AND scene_id IN (
                   SELECT target_id
                   FROM memory_rebuild_targets
                   WHERE subject_id = ?1 AND source_segment_id = ?2 AND target_kind = 'l2_scene'
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "UPDATE memory_l3_profiles
             SET rebuild_status = 'rebuilding'
             WHERE subject_id = ?1
               AND profile_id IN (
                   SELECT target_id
                   FROM memory_rebuild_targets
                   WHERE subject_id = ?1 AND source_segment_id = ?2 AND target_kind = 'l3_profile'
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    Ok(())
}

fn delete_derived_payloads(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<(), MemoryError> {
    transaction
        .execute(
            "DELETE FROM memory_scene_members
             WHERE subject_id = ?1
               AND scene_id IN (
                   SELECT target_id
                   FROM memory_rebuild_targets
                   WHERE subject_id = ?1 AND source_segment_id = ?2 AND target_kind = 'l2_scene'
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_l3_profile_field_sources
             WHERE subject_id = ?1
               AND field_id IN (
                   SELECT field_id FROM memory_l3_profile_fields
                   WHERE subject_id = ?1
                     AND profile_id IN (
                         SELECT target_id
                         FROM memory_rebuild_targets
                         WHERE subject_id = ?1 AND source_segment_id = ?2
                           AND target_kind = 'l3_profile'
                     )
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_l3_profile_fields
             WHERE subject_id = ?1
               AND profile_id IN (
                   SELECT target_id
                   FROM memory_rebuild_targets
                   WHERE subject_id = ?1 AND source_segment_id = ?2
                     AND target_kind = 'l3_profile'
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_conflict_members
             WHERE subject_id = ?1
               AND atom_id IN (
                   SELECT a.atom_id
                   FROM memory_l1_atoms a
                   JOIN memory_source_links s
                     ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
                   WHERE a.subject_id = ?1 AND s.source_segment_id = ?2
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "UPDATE memory_conflicts
             SET resolved_atom_id = NULL
             WHERE subject_id = ?1
               AND resolved_atom_id IN (
                   SELECT a.atom_id
                   FROM memory_l1_atoms a
                   JOIN memory_source_links s
                     ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
                   WHERE a.subject_id = ?1 AND s.source_segment_id = ?2
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    Ok(())
}

fn delete_source_payloads(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<(), MemoryError> {
    transaction
        .execute(
            "DELETE FROM memory_embeddings
             WHERE subject_id = ?1
               AND atom_id IN (
                   SELECT a.atom_id
                   FROM memory_l1_atoms a
                   JOIN memory_source_links s
                     ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
                   WHERE a.subject_id = ?1 AND s.source_segment_id = ?2
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_source_links
             WHERE subject_id = ?1 AND source_segment_id = ?2",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "DELETE FROM memory_l1_atoms
             WHERE subject_id = ?1
               AND l0_id IN (
                   SELECT l0_id FROM memory_l0_turns
                   WHERE subject_id = ?1 AND source_segment_id = ?2
               )",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    let deleted_l0_rows = transaction
        .execute(
            "DELETE FROM memory_l0_turns
             WHERE subject_id = ?1 AND source_segment_id = ?2",
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
        )
        .map_err(map_write_error)?;
    if deleted_l0_rows == 0 {
        return Err(MemoryError::Database);
    }
    Ok(())
}

fn count_l0(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<u64, MemoryError> {
    count(
        transaction,
        "SELECT COUNT(*)
         FROM memory_l0_turns
         WHERE subject_id = ?1 AND source_segment_id = ?2",
        request,
    )
}

fn count_affected_atoms(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<u64, MemoryError> {
    count(
        transaction,
        "SELECT COUNT(DISTINCT a.atom_id)
         FROM memory_l1_atoms a
         JOIN memory_source_links s
           ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
         WHERE a.subject_id = ?1 AND s.source_segment_id = ?2",
        request,
    )
}

fn count_affected_scenes(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<u64, MemoryError> {
    count(
        transaction,
        "SELECT COUNT(DISTINCT sm.scene_id)
         FROM memory_scene_members sm
         JOIN memory_source_links s
           ON s.atom_id = sm.atom_id AND s.subject_id = sm.subject_id
         WHERE sm.subject_id = ?1 AND s.source_segment_id = ?2",
        request,
    )
}

fn count_affected_personas(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<u64, MemoryError> {
    count(
        transaction,
        "SELECT COUNT(DISTINCT f.profile_id)
         FROM memory_l3_profile_fields f
         JOIN memory_l3_profile_field_sources fs
           ON fs.field_id = f.field_id AND fs.subject_id = f.subject_id
         JOIN memory_source_links s
           ON s.atom_id = fs.atom_id AND s.subject_id = fs.subject_id
         WHERE f.subject_id = ?1 AND s.source_segment_id = ?2",
        request,
    )
}

fn count(
    transaction: &Transaction<'_>,
    sql: &str,
    request: &SourceRetractionRequest,
) -> Result<u64, MemoryError> {
    let value = transaction
        .query_row(
            sql,
            params![
                request.subject_id.as_str(),
                request.source_segment_id.to_string()
            ],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    u64::try_from(value).map_err(|_| MemoryError::Database)
}

fn target_already_tombstoned(
    transaction: &Transaction<'_>,
    request: &SourceRetractionRequest,
) -> Result<bool, MemoryError> {
    transaction
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM memory_tombstones
                WHERE subject_id = ?1 AND target_kind = ?2 AND target_id = ?3
             )",
            params![
                request.subject_id.as_str(),
                TARGET_KIND,
                request.source_segment_id.to_string(),
            ],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| MemoryError::Database)
}

fn find_replay(
    transaction: &Transaction<'_>,
    request_id: Uuid,
) -> Result<Option<StoredTombstone>, MemoryError> {
    transaction
        .query_row(
            "SELECT tombstone_id, subject_id, target_kind, target_id, reason_code,
                    request_id, payload_sha256
             FROM memory_tombstones WHERE request_id = ?1",
            [request_id.to_string()],
            |row| {
                Ok(StoredTombstone {
                    tombstone_id: row.get(0)?,
                    subject_id: row.get(1)?,
                    target_kind: row.get(2)?,
                    target_id: row.get(3)?,
                    reason_code: row.get(4)?,
                    request_id: row.get(5)?,
                    payload_digest: row.get(6)?,
                })
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)
}

struct StoredTombstone {
    tombstone_id: String,
    subject_id: String,
    target_kind: String,
    target_id: String,
    reason_code: String,
    request_id: String,
    payload_digest: String,
}

fn valid_reason_code(reason_code: &str) -> bool {
    !reason_code.is_empty()
        && reason_code.len() <= MAX_REASON_CODE_BYTES
        && reason_code
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
}

fn retraction_payload_digest(request: &SourceRetractionRequest) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/source-retraction/v1");
    update(&mut hasher, request.subject_id.as_str().as_bytes());
    update(&mut hasher, request.source_segment_id.as_bytes());
    update(&mut hasher, request.reason_code.as_bytes());
    schema::hex(&hasher.finalize())
}

fn update(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

fn parse_uuid(value: String) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}
