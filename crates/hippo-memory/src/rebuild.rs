use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use hippo_domain::SubjectId;
use hippo_policy::ConsentVersion;
use hippo_redaction::ApprovedTurn;
use rusqlite::{OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::l0;
use crate::l1::{self, L1AtomInput, L1AtomRecord};
use crate::l2::{self, L2SceneInput, L2SceneKind, SceneTimeRange};
use crate::l3::{self, PersonaCandidate, PersonaInput};
use crate::{
    AuthorizationScope, L1AtomType, MemoryCaptureAuthorization, MemoryError, PersonaFieldKind,
    ReviewStatus, Sensitivity, SourceSpan, map_write_error, schema, validate_subject,
};

const MAX_REBUILD_WATERMARK_BYTES: usize = 512;
const MAX_REBUILD_MODEL_VERSION_BYTES: usize = 256;
const MAX_REBUILD_KEY_BYTES: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryRebuildStatus {
    Running,
    Completed,
    PendingRemediation,
}

impl MemoryRebuildStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::PendingRemediation => "pending_remediation",
        }
    }

    fn parse(value: &str) -> Option<Self> {
        match value {
            "running" => Some(Self::Running),
            "completed" => Some(Self::Completed),
            "pending_remediation" => Some(Self::PendingRemediation),
            _ => None,
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct MemoryRebuildJobRecord {
    rebuild_job_id: Uuid,
    subject_id: SubjectId,
    status: MemoryRebuildStatus,
    source_generation: u64,
    input_watermark: String,
    model_version: String,
    prompt_sha256: String,
    output_sha256: String,
    request_id: Uuid,
    completed_at: Option<String>,
}

impl MemoryRebuildJobRecord {
    pub fn rebuild_job_id(&self) -> Uuid {
        self.rebuild_job_id
    }

    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }

    pub fn status(&self) -> MemoryRebuildStatus {
        self.status
    }

    pub fn source_generation(&self) -> u64 {
        self.source_generation
    }

    pub fn input_watermark(&self) -> &str {
        &self.input_watermark
    }

    pub fn model_version(&self) -> &str {
        &self.model_version
    }

    pub fn prompt_sha256(&self) -> &str {
        &self.prompt_sha256
    }

    pub fn output_sha256(&self) -> &str {
        &self.output_sha256
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn completed_at(&self) -> Option<&str> {
        self.completed_at.as_deref()
    }
}

impl fmt::Debug for MemoryRebuildJobRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryRebuildJobRecord")
            .field("rebuild_job_id", &self.rebuild_job_id)
            .field("subject_id", &"REDACTED")
            .field("status", &self.status)
            .field("source_generation", &self.source_generation)
            .field("input_watermark", &self.input_watermark)
            .field("model_version", &self.model_version)
            .field("prompt_sha256", &self.prompt_sha256)
            .field("output_sha256", &self.output_sha256)
            .field("request_id", &"REDACTED")
            .field("completed_at", &self.completed_at)
            .finish()
    }
}

#[derive(Clone)]
pub struct MemoryRebuildPlan {
    input_watermark: String,
    model_version: String,
    prompt_sha256: [u8; 32],
    source_turns: Vec<RebuildSourceTurn>,
    atoms: Vec<RebuildAtom>,
    scenes: Vec<RebuildScene>,
    personas: Vec<RebuildPersonaProfile>,
}

impl MemoryRebuildPlan {
    pub fn new(
        input_watermark: impl AsRef<str>,
        model_version: impl AsRef<str>,
        prompt_sha256: [u8; 32],
        source_turns: impl IntoIterator<Item = RebuildSourceTurn>,
        atoms: impl IntoIterator<Item = RebuildAtom>,
        scenes: impl IntoIterator<Item = RebuildScene>,
        personas: impl IntoIterator<Item = RebuildPersonaProfile>,
    ) -> Self {
        Self {
            input_watermark: input_watermark.as_ref().to_owned(),
            model_version: model_version.as_ref().to_owned(),
            prompt_sha256,
            source_turns: source_turns.into_iter().collect(),
            atoms: atoms.into_iter().collect(),
            scenes: scenes.into_iter().collect(),
            personas: personas.into_iter().collect(),
        }
    }

    pub fn input_watermark(&self) -> &str {
        &self.input_watermark
    }

    pub fn model_version(&self) -> &str {
        &self.model_version
    }

    pub fn prompt_sha256(&self) -> [u8; 32] {
        self.prompt_sha256
    }
}

impl fmt::Debug for MemoryRebuildPlan {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryRebuildPlan")
            .field("input_watermark", &self.input_watermark)
            .field("model_version", &self.model_version)
            .field("prompt_sha256", &schema::hex(&self.prompt_sha256))
            .field("source_turn_count", &self.source_turns.len())
            .field("atom_count", &self.atoms.len())
            .field("scene_count", &self.scenes.len())
            .field("persona_count", &self.personas.len())
            .finish()
    }
}

#[derive(Clone)]
pub struct RebuildSourceTurn {
    approved: ApprovedTurn,
    consent_version: ConsentVersion,
    source_segment_id: Uuid,
    source_generation: u64,
    source_start_byte: u32,
    source_end_byte: u32,
}

impl RebuildSourceTurn {
    pub fn new(
        approved: ApprovedTurn,
        consent_version: ConsentVersion,
        source_segment_id: Uuid,
        source_generation: u64,
        source_start_byte: u32,
        source_end_byte: u32,
    ) -> Self {
        Self {
            approved,
            consent_version,
            source_segment_id,
            source_generation,
            source_start_byte,
            source_end_byte,
        }
    }
}

#[derive(Clone)]
pub struct RebuildAtom {
    key: String,
    accepted_event_id: Uuid,
    atom_type: L1AtomType,
    content: String,
    confidence: f64,
    importance: f64,
    sensitivity: Sensitivity,
    authorization_scope: AuthorizationScope,
    review_status: ReviewStatus,
    source: SourceSpan,
}

impl RebuildAtom {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        key: impl AsRef<str>,
        accepted_event_id: Uuid,
        atom_type: L1AtomType,
        content: impl AsRef<str>,
        confidence: f64,
        importance: f64,
        sensitivity: Sensitivity,
        authorization_scope: AuthorizationScope,
        review_status: ReviewStatus,
        source: SourceSpan,
    ) -> Self {
        Self {
            key: key.as_ref().to_owned(),
            accepted_event_id,
            atom_type,
            content: content.as_ref().to_owned(),
            confidence,
            importance,
            sensitivity,
            authorization_scope,
            review_status,
            source,
        }
    }
}

#[derive(Clone)]
pub struct RebuildScene {
    title: String,
    kind: L2SceneKind,
    time_range: Option<SceneTimeRange>,
    review_status: ReviewStatus,
    atom_keys: Vec<String>,
}

impl RebuildScene {
    pub fn new(
        title: impl AsRef<str>,
        kind: L2SceneKind,
        time_range: Option<SceneTimeRange>,
        review_status: ReviewStatus,
        atom_keys: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            title: title.as_ref().to_owned(),
            kind,
            time_range,
            review_status,
            atom_keys: atom_keys.into_iter().collect(),
        }
    }
}

#[derive(Clone)]
pub struct RebuildPersonaField {
    kind: PersonaFieldKind,
    value: String,
    confidence: f64,
    atom_keys: Vec<String>,
}

impl RebuildPersonaField {
    pub fn new(
        kind: PersonaFieldKind,
        value: impl AsRef<str>,
        confidence: f64,
        atom_keys: impl IntoIterator<Item = String>,
    ) -> Self {
        Self {
            kind,
            value: value.as_ref().to_owned(),
            confidence,
            atom_keys: atom_keys.into_iter().collect(),
        }
    }
}

#[derive(Clone)]
pub struct RebuildPersonaProfile {
    review_status: ReviewStatus,
    fields: Vec<RebuildPersonaField>,
}

impl RebuildPersonaProfile {
    pub fn new(
        review_status: ReviewStatus,
        fields: impl IntoIterator<Item = RebuildPersonaField>,
    ) -> Self {
        Self {
            review_status,
            fields: fields.into_iter().collect(),
        }
    }
}

pub(crate) struct RebuildOutcome {
    pub record: MemoryRebuildJobRecord,
    pub projection_error: Option<MemoryError>,
}

pub(crate) fn rebuild_subject(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    request_id: Uuid,
    plan: &MemoryRebuildPlan,
) -> Result<RebuildOutcome, MemoryError> {
    validate_subject(subject_id)?;
    validate_plan(plan)?;
    if request_id.is_nil() {
        return Err(MemoryError::InvalidRequest);
    }
    let prompt_sha256 = schema::hex(&plan.prompt_sha256);
    let output_sha256 = output_digest(plan);
    let payload_sha256 =
        job_payload_digest(subject_id, request_id, plan, &prompt_sha256, &output_sha256);
    if let Some(record) = find_replay(transaction, subject_id, request_id, &payload_sha256)? {
        return Ok(RebuildOutcome {
            record,
            projection_error: None,
        });
    }
    ensure_no_running_job(transaction, subject_id)?;
    let rebuild_job_id = Uuid::new_v4();
    let source_generation = max_source_generation(plan)?;
    let created_at = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT INTO memory_rebuild_jobs(
                rebuild_job_id, subject_id, status, source_generation, input_watermark,
                model_version, prompt_sha256, output_sha256, request_id, payload_sha256,
                created_at, completed_at
             ) VALUES (?1, ?2, 'running', ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, NULL)",
            params![
                rebuild_job_id.to_string(),
                subject_id.as_str(),
                i64::try_from(source_generation).map_err(|_| MemoryError::InvalidRequest)?,
                plan.input_watermark.as_str(),
                plan.model_version.as_str(),
                prompt_sha256.as_str(),
                output_sha256.as_str(),
                request_id.to_string(),
                payload_sha256,
                created_at,
            ],
        )
        .map_err(map_write_error)?;

    transaction
        .execute_batch("SAVEPOINT memory_rebuild_projection")
        .map_err(|_| MemoryError::Database)?;
    let projection = apply_projection(transaction, subject_id, plan);
    match projection {
        Ok(()) => {
            transaction
                .execute_batch("RELEASE SAVEPOINT memory_rebuild_projection")
                .map_err(|_| MemoryError::Database)?;
            let completed_at = chrono::Utc::now().to_rfc3339();
            set_job_status(
                transaction,
                request_id,
                MemoryRebuildStatus::Completed,
                Some(&completed_at),
            )?;
            Ok(RebuildOutcome {
                record: load_job(transaction, request_id)?,
                projection_error: None,
            })
        }
        Err(error) => {
            transaction
                .execute_batch(
                    "ROLLBACK TO SAVEPOINT memory_rebuild_projection;
                     RELEASE SAVEPOINT memory_rebuild_projection;",
                )
                .map_err(|_| MemoryError::Database)?;
            set_job_status(
                transaction,
                request_id,
                MemoryRebuildStatus::PendingRemediation,
                None,
            )?;
            Ok(RebuildOutcome {
                record: load_job(transaction, request_id)?,
                projection_error: Some(error),
            })
        }
    }
}

fn apply_projection(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    plan: &MemoryRebuildPlan,
) -> Result<(), MemoryError> {
    clear_subject_projection(transaction, subject_id)?;
    let mut source_turns = plan.source_turns.iter().collect::<Vec<_>>();
    source_turns.sort_by_key(|turn| turn.approved.event().event_id());
    let mut l0_by_event = BTreeMap::new();
    for source in source_turns {
        let event_id = source.approved.event().event_id();
        let capture_request_id = deterministic_uuid(&[
            b"source-turn",
            subject_id.as_str().as_bytes(),
            event_id.as_bytes(),
        ]);
        let request = l0::capture_request(subject_id, &source.approved, capture_request_id)?;
        let authorization = MemoryCaptureAuthorization::new(
            &request,
            source.consent_version,
            source.source_segment_id,
            source.source_generation,
            source.source_start_byte,
            source.source_end_byte,
        )
        .map_err(MemoryError::from)?;
        let record = l0::capture(
            transaction,
            &authorization,
            subject_id,
            &source.approved,
            capture_request_id,
        )?;
        l0_by_event.insert(event_id, record.l0_id());
    }

    let mut atom_keys = BTreeSet::new();
    let mut atom_rows: BTreeMap<String, L1AtomRecord> = BTreeMap::new();
    let mut atoms = plan.atoms.iter().collect::<Vec<_>>();
    atoms.sort_by(|left, right| left.key.cmp(&right.key));
    for atom in atoms {
        if !valid_key(&atom.key) || !atom_keys.insert(atom.key.clone()) {
            return Err(MemoryError::InvalidRequest);
        }
        let l0_id = l0_by_event
            .get(&atom.accepted_event_id)
            .ok_or(MemoryError::InvalidSource)?;
        let request_id = deterministic_uuid(&[
            b"atom",
            subject_id.as_str().as_bytes(),
            atom.accepted_event_id.as_bytes(),
            atom.key.as_bytes(),
        ]);
        let created_by_run_id = deterministic_uuid(&[
            b"atom-run",
            plan.model_version.as_bytes(),
            &plan.prompt_sha256,
            atom.key.as_bytes(),
        ]);
        let record = l1::capture(
            transaction,
            subject_id,
            *l0_id,
            request_id,
            L1AtomInput::new(
                atom.atom_type,
                atom.content.clone(),
                atom.confidence,
                atom.importance,
                atom.sensitivity,
                atom.authorization_scope,
                atom.review_status,
                None,
                created_by_run_id,
                atom.source.clone(),
            ),
        )?;
        atom_rows.insert(atom.key.clone(), record);
    }

    for scene in &plan.scenes {
        let atom_ids = scene
            .atom_keys
            .iter()
            .map(|key| {
                atom_rows
                    .get(key)
                    .map(L1AtomRecord::atom_id)
                    .ok_or(MemoryError::InvalidRequest)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let request_id = deterministic_uuid(&[
            b"scene",
            subject_id.as_str().as_bytes(),
            scene.title.as_bytes(),
            scene.kind.as_str().as_bytes(),
        ]);
        l2::create(
            transaction,
            subject_id,
            request_id,
            L2SceneInput::new(
                scene.title.clone(),
                scene.kind,
                scene.time_range.clone(),
                scene.review_status,
                atom_ids,
            ),
        )?;
    }

    for persona in &plan.personas {
        let candidates = persona
            .fields
            .iter()
            .map(|field| {
                let source_atom_ids = field
                    .atom_keys
                    .iter()
                    .map(|key| {
                        atom_rows
                            .get(key)
                            .map(L1AtomRecord::atom_id)
                            .ok_or(MemoryError::InvalidRequest)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(PersonaCandidate::new(
                    field.kind,
                    field.value.clone(),
                    source_atom_ids,
                    field.confidence,
                ))
            })
            .collect::<Result<Vec<_>, MemoryError>>()?;
        let request_id = deterministic_uuid(&[
            b"persona",
            subject_id.as_str().as_bytes(),
            plan.model_version.as_bytes(),
            &plan.prompt_sha256,
        ]);
        l3::create_profile(
            transaction,
            subject_id,
            request_id,
            PersonaInput::new(persona.review_status, candidates),
        )?;
    }
    Ok(())
}

fn clear_subject_projection(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
) -> Result<(), MemoryError> {
    for sql in [
        "DELETE FROM memory_embeddings WHERE subject_id = ?1",
        "DELETE FROM memory_embedding_requests WHERE subject_id = ?1",
        "DELETE FROM memory_conflict_members WHERE subject_id = ?1",
        "DELETE FROM memory_l3_profile_field_sources WHERE subject_id = ?1",
        "DELETE FROM memory_l3_profile_fields WHERE subject_id = ?1",
        "DELETE FROM memory_l3_profiles WHERE subject_id = ?1",
        "DELETE FROM memory_scene_members WHERE subject_id = ?1",
        "DELETE FROM memory_l2_scenes WHERE subject_id = ?1",
        "DELETE FROM memory_conflicts WHERE subject_id = ?1",
        "DELETE FROM memory_source_links WHERE subject_id = ?1",
        "DELETE FROM memory_l1_atoms WHERE subject_id = ?1",
        "DELETE FROM memory_l0_turns WHERE subject_id = ?1",
        "DELETE FROM memory_rebuild_targets WHERE subject_id = ?1",
    ] {
        transaction
            .execute(sql, [subject_id.as_str()])
            .map_err(map_write_error)?;
    }
    Ok(())
}

fn validate_plan(plan: &MemoryRebuildPlan) -> Result<(), MemoryError> {
    if plan.input_watermark.trim().is_empty()
        || plan.input_watermark.len() > MAX_REBUILD_WATERMARK_BYTES
        || plan.model_version.trim().is_empty()
        || plan.model_version.len() > MAX_REBUILD_MODEL_VERSION_BYTES
    {
        return Err(MemoryError::InvalidRequest);
    }
    for source in &plan.source_turns {
        if source.source_segment_id.is_nil()
            || source.source_generation == 0
            || source.source_start_byte >= source.source_end_byte
        {
            return Err(MemoryError::InvalidRequest);
        }
    }
    Ok(())
}

fn find_replay(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    request_id: Uuid,
    payload_sha256: &str,
) -> Result<Option<MemoryRebuildJobRecord>, MemoryError> {
    let row = transaction
        .query_row(
            "SELECT subject_id, payload_sha256
             FROM memory_rebuild_jobs WHERE request_id = ?1",
            [request_id.to_string()],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    let Some((stored_subject, stored_payload)) = row else {
        return Ok(None);
    };
    if stored_subject != subject_id.as_str() || stored_payload != payload_sha256 {
        return Err(MemoryError::IdempotencyConflict);
    }
    load_job(transaction, request_id).map(Some)
}

fn ensure_no_running_job(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
) -> Result<(), MemoryError> {
    let running = transaction
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM memory_rebuild_jobs
                WHERE subject_id = ?1 AND status = 'running'
             )",
            [subject_id.as_str()],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    if running {
        Err(MemoryError::IdempotencyConflict)
    } else {
        Ok(())
    }
}

fn set_job_status(
    transaction: &Transaction<'_>,
    request_id: Uuid,
    status: MemoryRebuildStatus,
    completed_at: Option<&str>,
) -> Result<(), MemoryError> {
    transaction
        .execute(
            "UPDATE memory_rebuild_jobs
             SET status = ?1, completed_at = ?2
             WHERE request_id = ?3",
            params![status.as_str(), completed_at, request_id.to_string()],
        )
        .map_err(map_write_error)?;
    Ok(())
}

fn load_job(
    transaction: &Transaction<'_>,
    request_id: Uuid,
) -> Result<MemoryRebuildJobRecord, MemoryError> {
    transaction
        .query_row(
            "SELECT rebuild_job_id, subject_id, status, source_generation, input_watermark,
                    model_version, prompt_sha256, output_sha256, request_id, completed_at
             FROM memory_rebuild_jobs WHERE request_id = ?1",
            [request_id.to_string()],
            |row| {
                Ok(MemoryRebuildJobRecord {
                    rebuild_job_id: parse_uuid(row.get(0)?)?,
                    subject_id: SubjectId::parse(row.get::<_, String>(1)?)
                        .map_err(|_| rusqlite::Error::InvalidQuery)?,
                    status: MemoryRebuildStatus::parse(&row.get::<_, String>(2)?)
                        .ok_or(rusqlite::Error::InvalidQuery)?,
                    source_generation: parse_u64(row.get::<_, i64>(3)?)?,
                    input_watermark: row.get(4)?,
                    model_version: row.get(5)?,
                    prompt_sha256: row.get(6)?,
                    output_sha256: row.get(7)?,
                    request_id: parse_uuid(row.get(8)?)?,
                    completed_at: row.get(9)?,
                })
            },
        )
        .map_err(|_| MemoryError::Database)
}

fn max_source_generation(plan: &MemoryRebuildPlan) -> Result<u64, MemoryError> {
    Ok(plan
        .source_turns
        .iter()
        .map(|source| source.source_generation)
        .max()
        .unwrap_or(1))
}

fn valid_key(key: &str) -> bool {
    !key.trim().is_empty() && key.len() <= MAX_REBUILD_KEY_BYTES
}

fn output_digest(plan: &MemoryRebuildPlan) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/rebuild-output/v1");
    for atom in &plan.atoms {
        update(&mut hasher, atom.key.as_bytes());
        update(&mut hasher, atom.accepted_event_id.as_bytes());
        update(&mut hasher, atom.atom_type.as_str().as_bytes());
        update(&mut hasher, atom.content.as_bytes());
        update(&mut hasher, &atom.confidence.to_bits().to_be_bytes());
        update(&mut hasher, &atom.importance.to_bits().to_be_bytes());
        update(&mut hasher, atom.sensitivity.as_str().as_bytes());
        update(&mut hasher, atom.authorization_scope.as_str().as_bytes());
        update(&mut hasher, atom.review_status.as_str().as_bytes());
        update(&mut hasher, atom.source.source_segment_id().as_bytes());
        update(&mut hasher, &atom.source.start_byte().to_be_bytes());
        update(&mut hasher, &atom.source.end_byte().to_be_bytes());
    }
    for scene in &plan.scenes {
        update(&mut hasher, scene.title.as_bytes());
        update(&mut hasher, scene.kind.as_str().as_bytes());
        update(&mut hasher, scene.review_status.as_str().as_bytes());
        for key in &scene.atom_keys {
            update(&mut hasher, key.as_bytes());
        }
    }
    for persona in &plan.personas {
        update(&mut hasher, persona.review_status.as_str().as_bytes());
        for field in &persona.fields {
            update(&mut hasher, field.kind.as_str().as_bytes());
            update(&mut hasher, field.value.as_bytes());
            update(&mut hasher, &field.confidence.to_bits().to_be_bytes());
            for key in &field.atom_keys {
                update(&mut hasher, key.as_bytes());
            }
        }
    }
    schema::hex(&hasher.finalize())
}

fn job_payload_digest(
    subject_id: &SubjectId,
    request_id: Uuid,
    plan: &MemoryRebuildPlan,
    prompt_sha256: &str,
    output_sha256: &str,
) -> String {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/rebuild-job/v1");
    update(&mut hasher, subject_id.as_str().as_bytes());
    update(&mut hasher, request_id.as_bytes());
    update(&mut hasher, plan.input_watermark.as_bytes());
    update(&mut hasher, plan.model_version.as_bytes());
    update(&mut hasher, prompt_sha256.as_bytes());
    update(&mut hasher, output_sha256.as_bytes());
    for source in &plan.source_turns {
        update(&mut hasher, source.approved.event().event_id().as_bytes());
        update(&mut hasher, source.source_segment_id.as_bytes());
        update(&mut hasher, &source.source_generation.to_be_bytes());
        update(&mut hasher, &source.source_start_byte.to_be_bytes());
        update(&mut hasher, &source.source_end_byte.to_be_bytes());
    }
    schema::hex(&hasher.finalize())
}

fn deterministic_uuid(parts: &[&[u8]]) -> Uuid {
    let mut hasher = Sha256::new();
    update(&mut hasher, b"hippo-memory/deterministic-uuid/v1");
    for part in parts {
        update(&mut hasher, part);
    }
    let digest = hasher.finalize();
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Uuid::from_bytes(bytes)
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
