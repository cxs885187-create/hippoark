use hippo_domain::SubjectId;
use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{MemoryError, schema, validate_subject};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct RetractionIntegrityReport {
    pub payload_rows: i64,
    pub fts_rows: i64,
    pub vector_rows: i64,
    pub scene_references: i64,
    pub persona_references: i64,
    pub tombstones: i64,
    pub rebuilding_scenes: i64,
    pub rebuilding_personas: i64,
}

pub(crate) fn scan_for_source(
    connection: &Connection,
    subject_id: &SubjectId,
    source_segment_id: Uuid,
) -> Result<RetractionIntegrityReport, MemoryError> {
    validate_subject(subject_id)?;
    if source_segment_id.is_nil() {
        return Err(MemoryError::InvalidRequest);
    }
    let source_segment_id = source_segment_id.to_string();
    let subject = subject_id.as_str();
    Ok(RetractionIntegrityReport {
        payload_rows: count(
            connection,
            "SELECT (
                SELECT COUNT(*) FROM memory_l0_turns
                WHERE subject_id = ?1 AND source_segment_id = ?2
             ) + (
                SELECT COUNT(*)
                FROM memory_l1_atoms a
                JOIN memory_l0_turns l
                  ON l.l0_id = a.l0_id AND l.subject_id = a.subject_id
                WHERE a.subject_id = ?1 AND l.source_segment_id = ?2
             ) + (
                SELECT COUNT(*) FROM memory_source_links
                WHERE subject_id = ?1 AND source_segment_id = ?2
             )",
            subject,
            &source_segment_id,
        )?,
        fts_rows: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_l1_fts f
             JOIN memory_l1_atoms a
               ON a.atom_id = f.atom_id AND a.subject_id = f.subject_id
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE a.subject_id = ?1 AND s.source_segment_id = ?2",
            subject,
            &source_segment_id,
        )?,
        vector_rows: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_embeddings e
             JOIN memory_l1_atoms a
               ON a.atom_id = e.atom_id AND a.subject_id = e.subject_id
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE a.subject_id = ?1 AND s.source_segment_id = ?2",
            subject,
            &source_segment_id,
        )?,
        scene_references: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_scene_members sm
             JOIN memory_source_links s
               ON s.atom_id = sm.atom_id AND s.subject_id = sm.subject_id
             WHERE sm.subject_id = ?1 AND s.source_segment_id = ?2",
            subject,
            &source_segment_id,
        )?,
        persona_references: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_l3_profile_field_sources fs
             JOIN memory_source_links s
               ON s.atom_id = fs.atom_id AND s.subject_id = fs.subject_id
             WHERE fs.subject_id = ?1 AND s.source_segment_id = ?2",
            subject,
            &source_segment_id,
        )?,
        tombstones: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_tombstones
             WHERE subject_id = ?1 AND target_kind = 'source_segment' AND target_id = ?2",
            subject,
            &source_segment_id,
        )?,
        rebuilding_scenes: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_rebuild_targets rt
             JOIN memory_l2_scenes s
               ON s.subject_id = rt.subject_id AND s.scene_id = rt.target_id
             WHERE rt.subject_id = ?1 AND rt.source_segment_id = ?2
               AND rt.target_kind = 'l2_scene' AND s.rebuild_status = 'rebuilding'",
            subject,
            &source_segment_id,
        )?,
        rebuilding_personas: count(
            connection,
            "SELECT COUNT(*)
             FROM memory_rebuild_targets rt
             JOIN memory_l3_profiles p
               ON p.subject_id = rt.subject_id AND p.profile_id = rt.target_id
             WHERE rt.subject_id = ?1 AND rt.source_segment_id = ?2
               AND rt.target_kind = 'l3_profile' AND p.rebuild_status = 'rebuilding'",
            subject,
            &source_segment_id,
        )?,
    })
}

pub(crate) fn deterministic_digest(
    connection: &Connection,
    subject_id: &SubjectId,
) -> Result<String, MemoryError> {
    validate_subject(subject_id)?;
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/deterministic-digest/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update_l0(connection, subject_id, &mut hasher)?;
    update_l1(connection, subject_id, &mut hasher)?;
    update_scenes(connection, subject_id, &mut hasher)?;
    update_personas(connection, subject_id, &mut hasher)?;
    Ok(schema::hex(&hasher.finalize()))
}

fn update_l0(
    connection: &Connection,
    subject_id: &SubjectId,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    update(hasher, b"l0");
    let mut statement = connection
        .prepare(
            "SELECT source_turn_id, source_version_id, source_revision, accepted_event_id,
                    redacted_text, content_origin, untrusted_instruction, source_segment_id,
                    source_generation, source_start_byte, source_end_byte
             FROM memory_l0_turns l
             WHERE l.subject_id = ?1
               AND NOT EXISTS (
                   SELECT 1 FROM memory_tombstones t
                   WHERE t.subject_id = l.subject_id
                     AND ((t.target_kind = 'l0_turn' AND t.target_id = l.l0_id)
                       OR (t.target_kind = 'source_segment' AND t.target_id = l.source_segment_id))
               )
             ORDER BY source_segment_id, source_turn_id, accepted_event_id",
        )
        .map_err(|_| MemoryError::Database)?;
    let rows = statement
        .query_map([subject_id.as_str()], |row| {
            Ok(vec![
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?.to_string(),
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, i64>(6)?.to_string(),
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)?.to_string(),
                row.get::<_, i64>(9)?.to_string(),
                row.get::<_, i64>(10)?.to_string(),
            ])
        })
        .map_err(|_| MemoryError::Database)?;
    for row in rows {
        update_fields(hasher, &row.map_err(|_| MemoryError::Database)?);
    }
    Ok(())
}

fn update_l1(
    connection: &Connection,
    subject_id: &SubjectId,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    update(hasher, b"l1");
    let mut statement = connection
        .prepare(
            "SELECT a.atom_type, a.content, a.confidence, a.importance, a.sensitivity,
                    a.authorization_scope, a.review_status, s.source_segment_id,
                    s.start_byte, s.end_byte
             FROM memory_l1_atoms a
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE a.subject_id = ?1
               AND NOT EXISTS (
                   SELECT 1 FROM memory_tombstones t
                   WHERE t.subject_id = a.subject_id
                     AND ((t.target_kind = 'l1_atom' AND t.target_id = a.atom_id)
                       OR (t.target_kind = 'l0_turn' AND t.target_id = a.l0_id)
                       OR (t.target_kind = 'source_segment' AND t.target_id = s.source_segment_id))
               )
             ORDER BY s.source_segment_id, s.start_byte, s.end_byte, a.atom_type, a.content",
        )
        .map_err(|_| MemoryError::Database)?;
    let rows = statement
        .query_map([subject_id.as_str()], |row| {
            Ok(vec![
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?.to_bits().to_string(),
                row.get::<_, f64>(3)?.to_bits().to_string(),
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                row.get::<_, String>(6)?,
                row.get::<_, String>(7)?,
                row.get::<_, i64>(8)?.to_string(),
                row.get::<_, i64>(9)?.to_string(),
            ])
        })
        .map_err(|_| MemoryError::Database)?;
    for row in rows {
        update_fields(hasher, &row.map_err(|_| MemoryError::Database)?);
    }
    Ok(())
}

fn update_scenes(
    connection: &Connection,
    subject_id: &SubjectId,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    update(hasher, b"scenes");
    let mut statement = connection
        .prepare(
            "SELECT scene_id, title, scene_kind, review_status, revision, revision_reason, frozen
             FROM memory_l2_scenes
             WHERE subject_id = ?1 AND rebuild_status = 'ready'
             ORDER BY title, scene_kind, revision",
        )
        .map_err(|_| MemoryError::Database)?;
    let scenes = statement
        .query_map([subject_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                vec![
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?.to_string(),
                    row.get::<_, String>(5)?,
                    row.get::<_, i64>(6)?.to_string(),
                ],
            ))
        })
        .map_err(|_| MemoryError::Database)?;
    for scene in scenes {
        let (scene_id, fields) = scene.map_err(|_| MemoryError::Database)?;
        update_fields(hasher, &fields);
        update_scene_members(connection, subject_id, &scene_id, hasher)?;
    }
    Ok(())
}

fn update_scene_members(
    connection: &Connection,
    subject_id: &SubjectId,
    scene_id: &str,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    let mut statement = connection
        .prepare(
            "SELECT a.atom_type, a.content, s.source_segment_id, s.start_byte, s.end_byte
             FROM memory_scene_members sm
             JOIN memory_l1_atoms a
               ON a.atom_id = sm.atom_id AND a.subject_id = sm.subject_id
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE sm.subject_id = ?1 AND sm.scene_id = ?2
             ORDER BY s.source_segment_id, s.start_byte, s.end_byte, a.atom_type, a.content",
        )
        .map_err(|_| MemoryError::Database)?;
    let rows = statement
        .query_map(params![subject_id.as_str(), scene_id], |row| {
            Ok(vec![
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?.to_string(),
                row.get::<_, i64>(4)?.to_string(),
            ])
        })
        .map_err(|_| MemoryError::Database)?;
    for row in rows {
        update_fields(hasher, &row.map_err(|_| MemoryError::Database)?);
    }
    Ok(())
}

fn update_personas(
    connection: &Connection,
    subject_id: &SubjectId,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    update(hasher, b"personas");
    let mut statement = connection
        .prepare(
            "SELECT profile_id, version, review_status
             FROM memory_l3_profiles
             WHERE subject_id = ?1 AND rebuild_status = 'ready'
             ORDER BY version, profile_id",
        )
        .map_err(|_| MemoryError::Database)?;
    let profiles = statement
        .query_map([subject_id.as_str()], |row| {
            Ok((
                row.get::<_, String>(0)?,
                vec![row.get::<_, i64>(1)?.to_string(), row.get::<_, String>(2)?],
            ))
        })
        .map_err(|_| MemoryError::Database)?;
    for profile in profiles {
        let (profile_id, fields) = profile.map_err(|_| MemoryError::Database)?;
        update_fields(hasher, &fields);
        update_persona_fields(connection, subject_id, &profile_id, hasher)?;
    }
    Ok(())
}

fn update_persona_fields(
    connection: &Connection,
    subject_id: &SubjectId,
    profile_id: &str,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    let mut statement = connection
        .prepare(
            "SELECT field_id, field_kind, field_value, confidence
             FROM memory_l3_profile_fields
             WHERE subject_id = ?1 AND profile_id = ?2
             ORDER BY field_kind, field_value, confidence",
        )
        .map_err(|_| MemoryError::Database)?;
    let fields = statement
        .query_map(params![subject_id.as_str(), profile_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                vec![
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, f64>(3)?.to_bits().to_string(),
                ],
            ))
        })
        .map_err(|_| MemoryError::Database)?;
    for field in fields {
        let (field_id, field_values) = field.map_err(|_| MemoryError::Database)?;
        update_fields(hasher, &field_values);
        update_persona_sources(connection, subject_id, &field_id, hasher)?;
    }
    Ok(())
}

fn update_persona_sources(
    connection: &Connection,
    subject_id: &SubjectId,
    field_id: &str,
    hasher: &mut Sha256,
) -> Result<(), MemoryError> {
    let mut statement = connection
        .prepare(
            "SELECT a.atom_type, a.content, s.source_segment_id, s.start_byte, s.end_byte
             FROM memory_l3_profile_field_sources fs
             JOIN memory_l1_atoms a
               ON a.atom_id = fs.atom_id AND a.subject_id = fs.subject_id
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE fs.subject_id = ?1 AND fs.field_id = ?2
             ORDER BY s.source_segment_id, s.start_byte, s.end_byte, a.atom_type, a.content",
        )
        .map_err(|_| MemoryError::Database)?;
    let rows = statement
        .query_map(params![subject_id.as_str(), field_id], |row| {
            Ok(vec![
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, i64>(3)?.to_string(),
                row.get::<_, i64>(4)?.to_string(),
            ])
        })
        .map_err(|_| MemoryError::Database)?;
    for row in rows {
        update_fields(hasher, &row.map_err(|_| MemoryError::Database)?);
    }
    Ok(())
}

fn count(
    connection: &Connection,
    sql: &str,
    subject_id: &str,
    source_segment_id: &str,
) -> Result<i64, MemoryError> {
    connection
        .query_row(sql, params![subject_id, source_segment_id], |row| {
            row.get(0)
        })
        .map_err(|_| MemoryError::Database)
}

fn update_fields(hasher: &mut Sha256, fields: &[String]) {
    for field in fields {
        update(hasher, field.as_bytes());
    }
}

fn update(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}
