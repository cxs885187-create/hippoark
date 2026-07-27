use std::{fmt, sync::Arc};

use hippo_domain::SubjectId;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{MemoryError, map_write_error, schema, validate_subject};

pub const MAX_EMBEDDING_DIMENSION: usize = 4096;
pub const MAX_EMBEDDING_MODEL_ID_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum EmbeddingProviderError {
    #[error("embedding provider is unavailable")]
    Unavailable,
    #[error("embedding provider failed")]
    Failed,
}

pub trait EmbeddingProvider: Send + Sync {
    fn model_id(&self) -> &str;
    fn dimension(&self) -> usize;
    fn embed_query(&self, query: &str) -> Result<Vec<f32>, EmbeddingProviderError>;
    fn embed_document(&self, content: &str) -> Result<Vec<f32>, EmbeddingProviderError>;
}

#[derive(Clone)]
pub struct EmbeddingProviderBinding {
    provider: Arc<dyn EmbeddingProvider>,
    trusted_local: bool,
}

impl EmbeddingProviderBinding {
    pub fn external(provider: Arc<dyn EmbeddingProvider>) -> Self {
        Self {
            provider,
            trusted_local: false,
        }
    }

    /// Binds a provider that the trusted composition layer has proven to run
    /// entirely on the same protected host boundary as this database.
    ///
    /// Do not expose this constructor to plugin, user configuration, or provider
    /// implementations as a self-attestation path; untrusted providers must be
    /// bound with [`EmbeddingProviderBinding::external`].
    pub fn trusted_local(provider: Arc<dyn EmbeddingProvider>) -> Self {
        Self {
            provider,
            trusted_local: true,
        }
    }

    pub(crate) fn provider(&self) -> &dyn EmbeddingProvider {
        self.provider.as_ref()
    }

    pub(crate) fn can_export_restricted_atoms(&self) -> bool {
        self.trusted_local
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MemoryEmbeddingOperation {
    Begin,
    IndexAtom,
    Complete,
}

#[derive(Clone, Eq, PartialEq)]
pub struct MemoryEmbeddingRequest {
    request_id: Uuid,
    operation: MemoryEmbeddingOperation,
    subject_id: Option<SubjectId>,
    atom_id: Option<Uuid>,
    model_id: String,
    dimension: usize,
}

impl MemoryEmbeddingRequest {
    pub fn begin(
        request_id: Uuid,
        model_id: impl Into<String>,
        dimension: usize,
    ) -> Result<Self, MemoryError> {
        Self::new(
            request_id,
            MemoryEmbeddingOperation::Begin,
            None,
            None,
            model_id,
            dimension,
        )
    }

    pub fn index_atom(
        request_id: Uuid,
        subject_id: SubjectId,
        atom_id: Uuid,
        model_id: impl Into<String>,
        dimension: usize,
    ) -> Result<Self, MemoryError> {
        Self::new(
            request_id,
            MemoryEmbeddingOperation::IndexAtom,
            Some(subject_id),
            Some(atom_id),
            model_id,
            dimension,
        )
    }

    pub fn complete(
        request_id: Uuid,
        model_id: impl Into<String>,
        dimension: usize,
    ) -> Result<Self, MemoryError> {
        Self::new(
            request_id,
            MemoryEmbeddingOperation::Complete,
            None,
            None,
            model_id,
            dimension,
        )
    }

    fn new(
        request_id: Uuid,
        operation: MemoryEmbeddingOperation,
        subject_id: Option<SubjectId>,
        atom_id: Option<Uuid>,
        model_id: impl Into<String>,
        dimension: usize,
    ) -> Result<Self, MemoryError> {
        let model_id = model_id.into();
        if request_id.is_nil()
            || !valid_model_id(&model_id)
            || dimension == 0
            || dimension > MAX_EMBEDDING_DIMENSION
            || atom_id.is_some_and(|value| value.is_nil())
            || subject_id
                .as_ref()
                .is_some_and(|value| validate_subject(value).is_err())
            || matches!(operation, MemoryEmbeddingOperation::IndexAtom) != subject_id.is_some()
            || subject_id.is_some() != atom_id.is_some()
        {
            return Err(MemoryError::InvalidRequest);
        }
        Ok(Self {
            request_id,
            operation,
            subject_id,
            atom_id,
            model_id,
            dimension,
        })
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }
    pub fn operation(&self) -> MemoryEmbeddingOperation {
        self.operation
    }
    pub fn subject_id(&self) -> Option<&SubjectId> {
        self.subject_id.as_ref()
    }
    pub fn atom_id(&self) -> Option<Uuid> {
        self.atom_id
    }
    pub fn model_id(&self) -> &str {
        &self.model_id
    }
    pub fn dimension(&self) -> usize {
        self.dimension
    }
}

impl fmt::Debug for MemoryEmbeddingRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryEmbeddingRequest")
            .field("request_id", &"REDACTED")
            .field("operation", &self.operation)
            .field("subject_id", &"REDACTED")
            .field("atom_id", &"REDACTED")
            .field("model_id", &self.model_id)
            .field("dimension", &self.dimension)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct MemoryEmbeddingGrant {
    request: MemoryEmbeddingRequest,
}
impl MemoryEmbeddingGrant {
    pub fn new(request: &MemoryEmbeddingRequest) -> Self {
        Self {
            request: request.clone(),
        }
    }
    pub(crate) fn validate_for(&self, request: &MemoryEmbeddingRequest) -> Result<(), MemoryError> {
        if &self.request == request {
            Ok(())
        } else {
            Err(MemoryError::InvalidEmbeddingAuthorization)
        }
    }
}
impl fmt::Debug for MemoryEmbeddingGrant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryEmbeddingGrant")
            .field("request", &"REDACTED")
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum MemoryEmbeddingAuthorityError {
    #[error("memory embedding authority is unavailable")]
    Unavailable,
    #[error("memory embedding operation is denied")]
    Denied,
    #[error("memory embedding authorization state is invalid")]
    InvalidState,
}

pub trait MemoryEmbeddingLease {
    fn grant(&self) -> &MemoryEmbeddingGrant;
}

/// Persistent implementations must atomically authorize the embedding request
/// and lease the atom-export lifecycle state covered by that grant. For
/// document indexing, the lease must serialize consent withdrawal, reviewer
/// revocation, tombstoning/retraction, source-generation mutation, and other
/// eligibility-revoking state transitions until it is dropped. Unavailable
/// state must fail closed.
pub trait MemoryEmbeddingAuthority: Send + Sync {
    fn acquire_embedding_lease<'a>(
        &'a self,
        _request: &MemoryEmbeddingRequest,
    ) -> Result<Box<dyn MemoryEmbeddingLease + 'a>, MemoryEmbeddingAuthorityError> {
        Err(MemoryEmbeddingAuthorityError::Unavailable)
    }
}
pub(crate) struct DenyEmbeddingAuthority;
impl MemoryEmbeddingAuthority for DenyEmbeddingAuthority {}

#[derive(Clone, Eq, PartialEq)]
pub struct EmbeddingRecord {
    embedding_id: Uuid,
    subject_id: SubjectId,
    atom_id: Uuid,
    request_id: Uuid,
    model_id: String,
    dimension: usize,
    generation: u64,
}
impl EmbeddingRecord {
    pub fn embedding_id(&self) -> Uuid {
        self.embedding_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn atom_id(&self) -> Uuid {
        self.atom_id
    }
    pub fn request_id(&self) -> Uuid {
        self.request_id
    }
    pub fn model_id(&self) -> &str {
        &self.model_id
    }
    pub fn dimension(&self) -> usize {
        self.dimension
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
}
impl fmt::Debug for EmbeddingRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("EmbeddingRecord")
            .field("embedding_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("atom_id", &"REDACTED")
            .field("request_id", &"REDACTED")
            .field("model_id", &self.model_id)
            .field("dimension", &self.dimension)
            .field("generation", &self.generation)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EmbeddingIndexState {
    model_id: String,
    dimension: usize,
    generation: u64,
    ready: bool,
}
impl EmbeddingIndexState {
    pub fn model_id(&self) -> &str {
        &self.model_id
    }
    pub fn dimension(&self) -> usize {
        self.dimension
    }
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn is_ready(&self) -> bool {
        self.ready
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ProviderState {
    Unavailable,
    Ready { generation: u64 },
    RebuildRequired,
}

pub(crate) enum PreparedIndexAtom {
    Replay(EmbeddingRecord),
    Pending {
        generation: u64,
        content_sha256: String,
        values: Vec<f32>,
    },
}

pub(crate) fn provider_state(
    connection: &Connection,
    provider: &dyn EmbeddingProvider,
) -> Result<ProviderState, MemoryError> {
    if !valid_provider(provider) {
        return Ok(ProviderState::Unavailable);
    }
    Ok(match read_metadata(connection)? {
        None => ProviderState::Unavailable,
        Some(metadata)
            if metadata.model_id == provider.model_id()
                && metadata.dimension == provider.dimension()
                && metadata.status == MetadataStatus::Ready =>
        {
            ProviderState::Ready {
                generation: metadata.generation,
            }
        }
        Some(_) => ProviderState::RebuildRequired,
    })
}

pub(crate) fn begin_rebuild(
    transaction: &Transaction<'_>,
    request: &MemoryEmbeddingRequest,
    grant: &MemoryEmbeddingGrant,
    provider: &dyn EmbeddingProvider,
) -> Result<EmbeddingIndexState, MemoryError> {
    validate_operation(request, grant, provider, MemoryEmbeddingOperation::Begin)?;
    if let Some(state) = transition_replay(transaction, request)? {
        return Ok(state);
    }
    let metadata = read_metadata(transaction)?;
    let abandoned_generation = match metadata.as_ref() {
        Some(value)
            if value.status == MetadataStatus::RebuildRequired
                && value.model_id == request.model_id()
                && value.dimension == request.dimension() =>
        {
            return Err(MemoryError::EmbeddingRebuildInProgress);
        }
        Some(value) if value.status == MetadataStatus::RebuildRequired => Some(value.generation),
        _ => None,
    };
    let generation = match metadata.as_ref() {
        None => 1,
        Some(value) => value
            .generation
            .checked_add(1)
            .ok_or(MemoryError::Database)?,
    };
    transaction.execute(
        "INSERT INTO memory_embedding_metadata(singleton_id, model_id, dimension, generation, status, updated_at)
         VALUES (1, ?1, ?2, ?3, 'rebuild_required', ?4)
         ON CONFLICT(singleton_id) DO UPDATE SET model_id = excluded.model_id,
             dimension = excluded.dimension, generation = excluded.generation,
             status = excluded.status, updated_at = excluded.updated_at",
        params![request.model_id(), dimension_i64(request.dimension())?, generation_i64(generation)?, chrono::Utc::now().to_rfc3339()],
    ).map_err(map_write_error)?;
    if let Some(abandoned_generation) = abandoned_generation {
        transaction
            .execute(
                "DELETE FROM memory_embeddings WHERE generation = ?1",
                [generation_i64(abandoned_generation)?],
            )
            .map_err(map_write_error)?;
    }
    transaction
        .execute(
            "DELETE FROM memory_embeddings WHERE generation = ?1",
            [generation_i64(generation)?],
        )
        .map_err(map_write_error)?;
    let state = state(request, generation, false);
    insert_transition(transaction, request, &state)?;
    Ok(state)
}

pub(crate) fn prepare_index_atom(
    connection: &Connection,
    request: &MemoryEmbeddingRequest,
    grant: &MemoryEmbeddingGrant,
    provider_binding: &EmbeddingProviderBinding,
) -> Result<PreparedIndexAtom, MemoryError> {
    let provider = provider_binding.provider();
    validate_operation(
        request,
        grant,
        provider,
        MemoryEmbeddingOperation::IndexAtom,
    )?;
    let metadata = read_metadata(connection)?.ok_or(MemoryError::EmbeddingRebuildRequired)?;
    if metadata.model_id != request.model_id() || metadata.dimension != request.dimension() {
        return Err(MemoryError::EmbeddingRebuildRequired);
    }
    let subject_id = request.subject_id().ok_or(MemoryError::InvalidRequest)?;
    let atom_id = request.atom_id().ok_or(MemoryError::InvalidRequest)?;
    let exists = connection
        .query_row(
            "SELECT 1 FROM memory_l1_atoms WHERE subject_id = ?1 AND atom_id = ?2",
            params![subject_id.as_str(), atom_id.to_string()],
            |row| row.get::<_, i64>(0),
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    if exists.is_none() {
        return Err(MemoryError::NotFound);
    }
    let payload = eligible_atom_content(
        connection,
        subject_id,
        atom_id,
        provider_binding.can_export_restricted_atoms(),
    )?
    .ok_or(MemoryError::EmbeddingAtomIneligible)?;
    if let Some(record) = embedding_replay(connection, request, metadata.generation)? {
        return Ok(PreparedIndexAtom::Replay(record));
    }
    let values = provider
        .embed_document(&payload)
        .map_err(|error| match error {
            EmbeddingProviderError::Unavailable => MemoryError::EmbeddingProviderUnavailable,
            EmbeddingProviderError::Failed => MemoryError::EmbeddingProviderFailed,
        })?;
    if values.len() != request.dimension() || !valid_values(&values) {
        return Err(MemoryError::EmbeddingProviderFailed);
    }
    Ok(PreparedIndexAtom::Pending {
        generation: metadata.generation,
        content_sha256: content_digest(subject_id, atom_id, &payload),
        values,
    })
}

pub(crate) fn commit_index_atom(
    transaction: &Transaction<'_>,
    request: &MemoryEmbeddingRequest,
    grant: &MemoryEmbeddingGrant,
    provider_binding: &EmbeddingProviderBinding,
    generation: u64,
    content_sha256: &str,
    values: &[f32],
) -> Result<EmbeddingRecord, MemoryError> {
    let provider = provider_binding.provider();
    validate_operation(
        request,
        grant,
        provider,
        MemoryEmbeddingOperation::IndexAtom,
    )?;
    let metadata = read_metadata(transaction)?.ok_or(MemoryError::EmbeddingRebuildRequired)?;
    if metadata.model_id != request.model_id()
        || metadata.dimension != request.dimension()
        || metadata.generation != generation
    {
        return Err(MemoryError::EmbeddingRebuildRequired);
    }
    let subject_id = request.subject_id().ok_or(MemoryError::InvalidRequest)?;
    let atom_id = request.atom_id().ok_or(MemoryError::InvalidRequest)?;
    let current_content = eligible_atom_content(
        transaction,
        subject_id,
        atom_id,
        provider_binding.can_export_restricted_atoms(),
    )?
    .ok_or(MemoryError::EmbeddingAtomIneligible)?;
    if content_digest(subject_id, atom_id, &current_content) != content_sha256 {
        return Err(MemoryError::IdempotencyConflict);
    }
    if let Some(record) = embedding_replay(transaction, request, generation)? {
        return Ok(record);
    }
    store(
        transaction,
        subject_id,
        atom_id,
        request.request_id(),
        request.model_id(),
        generation,
        values,
    )
}

pub(crate) fn complete_rebuild(
    transaction: &Transaction<'_>,
    request: &MemoryEmbeddingRequest,
    grant: &MemoryEmbeddingGrant,
    provider_binding: &EmbeddingProviderBinding,
) -> Result<EmbeddingIndexState, MemoryError> {
    let provider = provider_binding.provider();
    validate_operation(request, grant, provider, MemoryEmbeddingOperation::Complete)?;
    if let Some(state) = transition_replay(transaction, request)? {
        return Ok(state);
    }
    let metadata = read_metadata(transaction)?.ok_or(MemoryError::EmbeddingRebuildRequired)?;
    if metadata.model_id != request.model_id()
        || metadata.dimension != request.dimension()
        || metadata.status != MetadataStatus::RebuildRequired
    {
        return Err(MemoryError::EmbeddingRebuildRequired);
    }
    let missing = transaction
        .query_row(
            "SELECT COUNT(*)
             FROM memory_l1_atoms a
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE a.review_status = 'approved'
               AND (a.expires_at IS NULL OR a.expires_at > ?1)
               AND NOT EXISTS (
                   SELECT 1 FROM memory_tombstones t
                   WHERE t.subject_id = a.subject_id
                     AND ((t.target_kind = 'l1_atom' AND t.target_id = a.atom_id)
                       OR (t.target_kind = 'l0_turn' AND t.target_id = a.l0_id)
                       OR (t.target_kind = 'source_segment' AND t.target_id = s.source_segment_id))
               )
               AND (?2 = 1 OR (
                    a.authorization_scope = 'local_agent_use'
                AND a.sensitivity = 'standard'
               ))
               AND NOT EXISTS (
             SELECT 1 FROM memory_embeddings e
             WHERE e.subject_id = a.subject_id AND e.atom_id = a.atom_id
               AND e.model_id = ?3 AND e.dimension = ?4 AND e.generation = ?5
         )",
            params![
                chrono::Utc::now().to_rfc3339(),
                i64::from(provider_binding.can_export_restricted_atoms()),
                request.model_id(),
                dimension_i64(request.dimension())?,
                generation_i64(metadata.generation)?
            ],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    if missing != 0 {
        return Err(MemoryError::EmbeddingRebuildIncomplete);
    }
    transaction
        .execute(
            "DELETE FROM memory_embeddings
         WHERE generation IS NULL OR dimension IS NULL
            OR generation <> ?1 OR model_id <> ?2 OR dimension <> ?3",
            params![
                generation_i64(metadata.generation)?,
                request.model_id(),
                dimension_i64(request.dimension())?
            ],
        )
        .map_err(map_write_error)?;
    transaction.execute(
        "UPDATE memory_embedding_metadata SET status = 'ready', updated_at = ?1 WHERE singleton_id = 1",
        [chrono::Utc::now().to_rfc3339()],
    ).map_err(map_write_error)?;
    let state = state(request, metadata.generation, true);
    insert_transition(transaction, request, &state)?;
    Ok(state)
}

pub(crate) fn query_values(
    provider: &dyn EmbeddingProvider,
    query: &str,
) -> Result<Vec<f32>, EmbeddingProviderError> {
    let values = provider.embed_query(query)?;
    if values.len() != provider.dimension() || !valid_values(&values) {
        Err(EmbeddingProviderError::Failed)
    } else {
        Ok(values)
    }
}

pub(crate) fn decode(blob: Vec<u8>, dimension: usize) -> Result<Vec<f32>, MemoryError> {
    if dimension == 0
        || dimension > MAX_EMBEDDING_DIMENSION
        || blob.len() != dimension.saturating_mul(4)
    {
        return Err(MemoryError::Database);
    }
    let values = blob
        .chunks_exact(4)
        .map(|bytes| f32::from_le_bytes(bytes.try_into().expect("four-byte chunk")))
        .collect::<Vec<_>>();
    if valid_values(&values) {
        Ok(values)
    } else {
        Err(MemoryError::Database)
    }
}

pub(crate) fn cosine(left: &[f32], right: &[f32]) -> Option<f64> {
    if left.len() != right.len() || !valid_values(left) || !valid_values(right) {
        return None;
    }
    let (dot, left_norm, right_norm) = left.iter().zip(right).fold(
        (0.0_f64, 0.0_f64, 0.0_f64),
        |(dot, left_norm, right_norm), (&left, &right)| {
            let left = f64::from(left);
            let right = f64::from(right);
            (
                dot + left * right,
                left_norm + left * left,
                right_norm + right * right,
            )
        },
    );
    let similarity = dot / (left_norm.sqrt() * right_norm.sqrt());
    similarity.is_finite().then_some(similarity)
}

fn store(
    transaction: &Transaction<'_>,
    subject_id: &SubjectId,
    atom_id: Uuid,
    request_id: Uuid,
    model_id: &str,
    generation: u64,
    values: &[f32],
) -> Result<EmbeddingRecord, MemoryError> {
    let digest = embedding_digest(subject_id, atom_id, model_id, values);
    let record = EmbeddingRecord {
        embedding_id: Uuid::new_v4(),
        subject_id: subject_id.clone(),
        atom_id,
        request_id,
        model_id: model_id.to_owned(),
        dimension: values.len(),
        generation,
    };
    let created_at = chrono::Utc::now().to_rfc3339();
    transaction
        .execute(
            "INSERT INTO memory_embeddings(embedding_id, subject_id, atom_id, model_id, vector,
             request_id, payload_sha256, created_at, dimension, generation)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                record.embedding_id.to_string(),
                subject_id.as_str(),
                atom_id.to_string(),
                model_id,
                encode(values),
                request_id.to_string(),
                digest,
                created_at,
                dimension_i64(values.len())?,
                generation_i64(generation)?
            ],
        )
        .map_err(map_write_error)?;
    transaction
        .execute(
            "INSERT INTO memory_embedding_requests(request_id, embedding_id, subject_id, atom_id,
             model_id, dimension, generation, payload_sha256, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                request_id.to_string(),
                record.embedding_id.to_string(),
                subject_id.as_str(),
                atom_id.to_string(),
                model_id,
                dimension_i64(values.len())?,
                generation_i64(generation)?,
                digest,
                created_at
            ],
        )
        .map_err(map_write_error)?;
    Ok(record)
}

fn embedding_replay(
    connection: &Connection,
    request: &MemoryEmbeddingRequest,
    expected_generation: u64,
) -> Result<Option<EmbeddingRecord>, MemoryError> {
    let stored = connection
        .query_row(
            "SELECT embedding_id, subject_id, atom_id, model_id, dimension, generation
         FROM memory_embedding_requests WHERE request_id = ?1",
            [request.request_id().to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, i64>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    let Some((embedding, stored_subject, stored_atom, model, dimension, generation)) = stored
    else {
        return Ok(None);
    };
    let subject_id = request.subject_id().ok_or(MemoryError::InvalidRequest)?;
    let atom_id = request.atom_id().ok_or(MemoryError::InvalidRequest)?;
    if stored_subject != subject_id.as_str()
        || stored_atom != atom_id.to_string()
        || model != request.model_id()
        || dimension != dimension_i64(request.dimension())?
        || generation != generation_i64(expected_generation)?
    {
        return Err(MemoryError::IdempotencyConflict);
    }
    Ok(Some(EmbeddingRecord {
        embedding_id: parse_uuid(embedding)?,
        subject_id: subject_id.clone(),
        atom_id,
        request_id: request.request_id(),
        model_id: model,
        dimension: usize::try_from(dimension).map_err(|_| MemoryError::Database)?,
        generation: u64::try_from(generation).map_err(|_| MemoryError::Database)?,
    }))
}

fn transition_replay(
    transaction: &Transaction<'_>,
    request: &MemoryEmbeddingRequest,
) -> Result<Option<EmbeddingIndexState>, MemoryError> {
    let stored = transaction
        .query_row(
            "SELECT action, model_id, dimension, generation, payload_sha256
         FROM memory_embedding_transitions WHERE request_id = ?1",
            [request.request_id().to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .optional()
        .map_err(|_| MemoryError::Database)?;
    let Some((action, model, dimension, generation, digest)) = stored else {
        return Ok(None);
    };
    if action != transition_action(request.operation())?
        || model != request.model_id()
        || dimension != dimension_i64(request.dimension())?
        || digest != transition_digest(request)?
    {
        return Err(MemoryError::IdempotencyConflict);
    }
    Ok(Some(state(
        request,
        u64::try_from(generation).map_err(|_| MemoryError::Database)?,
        action == "complete",
    )))
}

fn insert_transition(
    transaction: &Transaction<'_>,
    request: &MemoryEmbeddingRequest,
    state: &EmbeddingIndexState,
) -> Result<(), MemoryError> {
    transaction
        .execute(
            "INSERT INTO memory_embedding_transitions(request_id, action, model_id, dimension,
             generation, payload_sha256, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                request.request_id().to_string(),
                transition_action(request.operation())?,
                request.model_id(),
                dimension_i64(request.dimension())?,
                generation_i64(state.generation)?,
                transition_digest(request)?,
                chrono::Utc::now().to_rfc3339()
            ],
        )
        .map_err(map_write_error)?;
    Ok(())
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MetadataStatus {
    Ready,
    RebuildRequired,
}
struct Metadata {
    model_id: String,
    dimension: usize,
    generation: u64,
    status: MetadataStatus,
}
fn read_metadata(connection: &Connection) -> Result<Option<Metadata>, MemoryError> {
    connection.query_row(
        "SELECT model_id, dimension, generation, status FROM memory_embedding_metadata WHERE singleton_id = 1",
        [],
        |row| {
            let status = match row.get::<_, String>(3)?.as_str() {
                "ready" => MetadataStatus::Ready, "rebuild_required" => MetadataStatus::RebuildRequired,
                _ => return Err(rusqlite::Error::InvalidQuery),
            };
            Ok(Metadata { model_id: row.get(0)?,
                dimension: usize::try_from(row.get::<_, i64>(1)?).map_err(|_| rusqlite::Error::InvalidQuery)?,
                generation: u64::try_from(row.get::<_, i64>(2)?).map_err(|_| rusqlite::Error::InvalidQuery)?, status })
        },
    ).optional().map_err(|_| MemoryError::Database)
}

fn validate_operation(
    request: &MemoryEmbeddingRequest,
    grant: &MemoryEmbeddingGrant,
    provider: &dyn EmbeddingProvider,
    expected: MemoryEmbeddingOperation,
) -> Result<(), MemoryError> {
    grant.validate_for(request)?;
    if request.operation() != expected
        || !valid_provider(provider)
        || request.model_id() != provider.model_id()
        || request.dimension() != provider.dimension()
    {
        Err(MemoryError::InvalidEmbeddingAuthorization)
    } else {
        Ok(())
    }
}

fn valid_provider(provider: &dyn EmbeddingProvider) -> bool {
    valid_model_id(provider.model_id())
        && provider.dimension() > 0
        && provider.dimension() <= MAX_EMBEDDING_DIMENSION
}

fn eligible_atom_content(
    connection: &Connection,
    subject_id: &SubjectId,
    atom_id: Uuid,
    can_export_restricted_atoms: bool,
) -> Result<Option<String>, MemoryError> {
    connection
        .query_row(
            "SELECT a.content
             FROM memory_l1_atoms a
             JOIN memory_source_links s
               ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
             WHERE a.subject_id = ?1
               AND a.atom_id = ?2
               AND a.review_status = 'approved'
               AND (a.expires_at IS NULL OR a.expires_at > ?3)
               AND NOT EXISTS (
                   SELECT 1 FROM memory_tombstones t
                   WHERE t.subject_id = a.subject_id
                     AND ((t.target_kind = 'l1_atom' AND t.target_id = a.atom_id)
                       OR (t.target_kind = 'l0_turn' AND t.target_id = a.l0_id)
                       OR (t.target_kind = 'source_segment' AND t.target_id = s.source_segment_id))
               )
               AND (?4 = 1 OR (
                    a.authorization_scope = 'local_agent_use'
                AND a.sensitivity = 'standard'
               ))",
            params![
                subject_id.as_str(),
                atom_id.to_string(),
                chrono::Utc::now().to_rfc3339(),
                i64::from(can_export_restricted_atoms),
            ],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|_| MemoryError::Database)
}
fn valid_model_id(value: &str) -> bool {
    !value.trim().is_empty() && value.len() <= MAX_EMBEDDING_MODEL_ID_BYTES && !value.contains('\0')
}
fn valid_values(values: &[f32]) -> bool {
    !values.is_empty()
        && values.len() <= MAX_EMBEDDING_DIMENSION
        && values.iter().all(|value| value.is_finite())
        && values.iter().any(|value| *value != 0.0)
}
fn encode(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}
fn state(request: &MemoryEmbeddingRequest, generation: u64, ready: bool) -> EmbeddingIndexState {
    EmbeddingIndexState {
        model_id: request.model_id().to_owned(),
        dimension: request.dimension(),
        generation,
        ready,
    }
}
fn transition_action(operation: MemoryEmbeddingOperation) -> Result<&'static str, MemoryError> {
    match operation {
        MemoryEmbeddingOperation::Begin => Ok("begin"),
        MemoryEmbeddingOperation::Complete => Ok("complete"),
        MemoryEmbeddingOperation::IndexAtom => Err(MemoryError::InvalidRequest),
    }
}
fn transition_digest(request: &MemoryEmbeddingRequest) -> Result<String, MemoryError> {
    let mut hasher = Sha256::new();
    update_digest(&mut hasher, b"hippo/memory-embedding-transition/v1");
    update_digest(
        &mut hasher,
        transition_action(request.operation())?.as_bytes(),
    );
    update_digest(&mut hasher, request.model_id().as_bytes());
    update_digest(&mut hasher, &request.dimension().to_be_bytes());
    Ok(schema::hex(hasher.finalize().as_slice()))
}
fn embedding_digest(
    subject_id: &SubjectId,
    atom_id: Uuid,
    model_id: &str,
    values: &[f32],
) -> String {
    let mut hasher = Sha256::new();
    update_digest(&mut hasher, b"hippo/memory-embedding/v1");
    update_digest(&mut hasher, subject_id.as_str().as_bytes());
    update_digest(&mut hasher, atom_id.as_bytes());
    update_digest(&mut hasher, model_id.as_bytes());
    update_digest(&mut hasher, &encode(values));
    schema::hex(hasher.finalize().as_slice())
}
fn content_digest(subject_id: &SubjectId, atom_id: Uuid, content: &str) -> String {
    let mut hasher = Sha256::new();
    update_digest(&mut hasher, b"hippo/memory-embedding-content/v1");
    update_digest(&mut hasher, subject_id.as_str().as_bytes());
    update_digest(&mut hasher, atom_id.as_bytes());
    update_digest(&mut hasher, content.as_bytes());
    schema::hex(hasher.finalize().as_slice())
}
fn update_digest(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}
fn dimension_i64(value: usize) -> Result<i64, MemoryError> {
    i64::try_from(value).map_err(|_| MemoryError::InvalidRequest)
}
fn generation_i64(value: u64) -> Result<i64, MemoryError> {
    i64::try_from(value).map_err(|_| MemoryError::Database)
}
fn parse_uuid(value: String) -> Result<Uuid, MemoryError> {
    Uuid::parse_str(&value).map_err(|_| MemoryError::Database)
}
