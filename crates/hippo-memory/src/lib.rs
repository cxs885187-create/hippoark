//! Encrypted, subject-scoped, rebuildable Memory L0/L1 storage.
//!
//! L0 capture consumes only Task 7's approved-turn capability. An unreviewed
//! candidate cannot be supplied at this boundary:
//!
//! ```compile_fail
//! use hippo_memory::MemoryDatabase;
//! use hippo_redaction::MemoryCandidate;
//!
//! fn capture_unreviewed(database: &MemoryDatabase, candidate: &MemoryCandidate) {
//!     database.capture_l0(candidate);
//! }
//! ```
//!
//! The raw Ledger-purpose key is not interchangeable with the Memory key:
//!
//! ```compile_fail
//! use std::sync::Arc;
//! use hippo_memory::{MemoryCaptureAuthority, MemoryDatabase};
//! use hippo_secrets::DerivedKey;
//!
//! fn open_with_ledger_key(
//!     key: DerivedKey,
//!     authority: Arc<dyn MemoryCaptureAuthority>,
//! ) {
//!     let _ = MemoryDatabase::open_with_key("memory.db", key, authority);
//! }
//! ```

mod conflict;
mod connection;
mod embedding;
mod fts;
mod integrity;
mod l0;
mod l1;
mod l2;
mod l3;
// Task 11 consumes this private deletion capability through its retraction transaction.
#[allow(dead_code)]
mod purge;
mod rank;
mod rebuild;
mod retraction;
mod retrieval;
mod schema;
mod source_link;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hippo_domain::SubjectId;
use hippo_policy::ConsentVersion;
use hippo_redaction::ApprovedTurn;
use hippo_secrets::{KeySource, MemoryDatabaseKey, derive_memory_database_key};
use rusqlite::TransactionBehavior;
use thiserror::Error;
use uuid::Uuid;

pub use conflict::{ConflictInput, ConflictRecord, ConflictStatus};
pub use embedding::{
    EmbeddingIndexState, EmbeddingProvider, EmbeddingProviderBinding, EmbeddingProviderError,
    EmbeddingRecord, MAX_EMBEDDING_DIMENSION, MAX_EMBEDDING_MODEL_ID_BYTES,
    MemoryEmbeddingAuthority, MemoryEmbeddingAuthorityError, MemoryEmbeddingGrant,
    MemoryEmbeddingLease, MemoryEmbeddingOperation, MemoryEmbeddingRequest,
};
pub use fts::MAX_SEARCH_QUERY_BYTES;
pub use integrity::RetractionIntegrityReport;
pub use l0::L0TurnRecord;
pub use l1::{
    AuthorizationScope, L1AtomInput, L1AtomRecord, L1AtomType, MAX_ATOM_CONTENT_BYTES,
    ReviewStatus, Sensitivity,
};
pub use l2::{L2SceneInput, L2SceneKind, L2SceneRecord, SceneRevisionReason, SceneTimeRange};
pub use l3::{
    PersonaCandidate, PersonaFieldKind, PersonaFieldRecord, PersonaInput, PersonaJsonDraft,
    PersonaProfileRecord, PersonaValidationError,
};
pub use rank::ScoreBreakdown;
pub use rebuild::{
    MemoryRebuildJobRecord, MemoryRebuildPlan, MemoryRebuildStatus, RebuildAtom,
    RebuildPersonaField, RebuildPersonaProfile, RebuildScene, RebuildSourceTurn,
};
pub use retraction::{SourceRetractionReceipt, SourceRetractionRequest};
pub use retrieval::{
    MAX_SEARCH_TOP_K, MemoryRetrievalAuthority, MemoryRetrievalAuthorityError,
    MemoryRetrievalLease, MemorySearchGrant, RecallReason, SearchHit, SearchProvenance,
    SearchPurpose, SearchRequest, SearchResponse, SearchTask, SemanticStatus,
};
pub use source_link::SourceSpan;

pub const MAX_SUBJECT_ID_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum MemoryError {
    #[error("memory database key is unavailable")]
    KeyUnavailable,
    #[error("SQLCipher is unavailable")]
    CipherUnavailable,
    #[error("memory database cannot be opened safely")]
    InvalidDatabase,
    #[error("memory database integrity validation failed")]
    IntegrityCheckFailed,
    #[error("memory database operation failed")]
    Database,
    #[error("memory database migration failed")]
    Migration,
    #[error("memory request is invalid")]
    InvalidRequest,
    #[error("memory request conflicts with an existing request")]
    IdempotencyConflict,
    #[error("memory authorization authority is unavailable")]
    AuthorizationUnavailable,
    #[error("memory capture is not authorized")]
    AuthorizationDenied,
    #[error("memory authorization binding is invalid")]
    InvalidAuthorization,
    #[error("memory source binding is invalid")]
    InvalidSource,
    #[error("subject-scoped memory record was not found")]
    NotFound,
    #[error("memory retrieval authority is unavailable")]
    RetrievalAuthorizationUnavailable,
    #[error("memory retrieval is not authorized")]
    RetrievalAuthorizationDenied,
    #[error("memory retrieval authorization binding is invalid")]
    InvalidRetrievalAuthorization,
    #[error("memory embedding index requires a full rebuild")]
    EmbeddingRebuildRequired,
    #[error("memory embedding authority is unavailable")]
    EmbeddingAuthorizationUnavailable,
    #[error("memory embedding operation is not authorized")]
    EmbeddingAuthorizationDenied,
    #[error("memory embedding authorization binding is invalid")]
    InvalidEmbeddingAuthorization,
    #[error("memory embedding provider is unavailable")]
    EmbeddingProviderUnavailable,
    #[error("memory embedding provider failed")]
    EmbeddingProviderFailed,
    #[error("memory atom is not eligible for embedding")]
    EmbeddingAtomIneligible,
    #[error("memory embedding rebuild is already in progress")]
    EmbeddingRebuildInProgress,
    #[error("memory embedding rebuild is incomplete")]
    EmbeddingRebuildIncomplete,
    #[error("memory scene is frozen")]
    SceneFrozen,
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum MemoryAuthorityError {
    #[error("memory authorization authority is unavailable")]
    Unavailable,
    #[error("memory capture is denied")]
    Denied,
    #[error("memory authorization state is invalid")]
    InvalidState,
}

impl From<MemoryAuthorityError> for MemoryError {
    fn from(error: MemoryAuthorityError) -> Self {
        match error {
            MemoryAuthorityError::Unavailable => Self::AuthorizationUnavailable,
            MemoryAuthorityError::Denied => Self::AuthorizationDenied,
            MemoryAuthorityError::InvalidState => Self::InvalidAuthorization,
        }
    }
}

impl From<MemoryRetrievalAuthorityError> for MemoryError {
    fn from(error: MemoryRetrievalAuthorityError) -> Self {
        match error {
            MemoryRetrievalAuthorityError::Unavailable => Self::RetrievalAuthorizationUnavailable,
            MemoryRetrievalAuthorityError::Denied => Self::RetrievalAuthorizationDenied,
            MemoryRetrievalAuthorityError::InvalidState => Self::InvalidRetrievalAuthorization,
        }
    }
}

impl From<MemoryEmbeddingAuthorityError> for MemoryError {
    fn from(error: MemoryEmbeddingAuthorityError) -> Self {
        match error {
            MemoryEmbeddingAuthorityError::Unavailable => Self::EmbeddingAuthorizationUnavailable,
            MemoryEmbeddingAuthorityError::Denied => Self::EmbeddingAuthorizationDenied,
            MemoryEmbeddingAuthorityError::InvalidState => Self::InvalidEmbeddingAuthorization,
        }
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct MemoryCaptureRequest {
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    event_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    redaction_epoch: u64,
    reviewer_auth_epoch: u64,
}

impl MemoryCaptureRequest {
    fn from_approved(subject_id: SubjectId, approved: &ApprovedTurn) -> Result<Self, MemoryError> {
        let event = approved.event();
        let candidate = approved.memory_candidate();
        let request = Self {
            subject_id,
            session_id: candidate.session_id(),
            turn_id: candidate.turn_id(),
            event_id: event.event_id(),
            source_version_id: candidate.metadata().source_version_id(),
            source_revision: candidate.metadata().source_revision(),
            redaction_epoch: candidate.metadata().epoch(),
            reviewer_auth_epoch: event.reviewer_auth_epoch(),
        };
        if request.session_id.is_nil()
            || request.turn_id.is_nil()
            || request.event_id.is_nil()
            || request.source_version_id.is_nil()
            || request.source_revision == 0
            || request.redaction_epoch == 0
            || request.reviewer_auth_epoch == 0
        {
            return Err(MemoryError::InvalidRequest);
        }
        Ok(request)
    }

    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn session_id(&self) -> Uuid {
        self.session_id
    }
    pub fn turn_id(&self) -> Uuid {
        self.turn_id
    }
    pub fn event_id(&self) -> Uuid {
        self.event_id
    }
    pub fn source_version_id(&self) -> Uuid {
        self.source_version_id
    }
    pub fn source_revision(&self) -> u64 {
        self.source_revision
    }
    pub fn redaction_epoch(&self) -> u64 {
        self.redaction_epoch
    }
    pub fn reviewer_auth_epoch(&self) -> u64 {
        self.reviewer_auth_epoch
    }
}

impl fmt::Debug for MemoryCaptureRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryCaptureRequest")
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("event_id", &self.event_id)
            .field("source_version_id", &self.source_version_id)
            .field("source_revision", &self.source_revision)
            .field("redaction_epoch", &self.redaction_epoch)
            .field("reviewer_auth_epoch", &self.reviewer_auth_epoch)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct MemoryCaptureAuthorization {
    request: MemoryCaptureRequest,
    consent_version: ConsentVersion,
    source_segment_id: Uuid,
    source_generation: u64,
    source_start_byte: u32,
    source_end_byte: u32,
}

impl MemoryCaptureAuthorization {
    pub fn new(
        request: &MemoryCaptureRequest,
        consent_version: ConsentVersion,
        source_segment_id: Uuid,
        source_generation: u64,
        source_start_byte: u32,
        source_end_byte: u32,
    ) -> Result<Self, MemoryAuthorityError> {
        if source_segment_id.is_nil()
            || source_generation == 0
            || source_start_byte >= source_end_byte
        {
            return Err(MemoryAuthorityError::InvalidState);
        }
        Ok(Self {
            request: request.clone(),
            consent_version,
            source_segment_id,
            source_generation,
            source_start_byte,
            source_end_byte,
        })
    }

    fn validate_for(&self, request: &MemoryCaptureRequest) -> Result<(), MemoryError> {
        if &self.request == request {
            Ok(())
        } else {
            Err(MemoryError::InvalidAuthorization)
        }
    }

    pub fn consent_version(&self) -> ConsentVersion {
        self.consent_version
    }
    pub fn source_segment_id(&self) -> Uuid {
        self.source_segment_id
    }
    pub fn source_generation(&self) -> u64 {
        self.source_generation
    }
    pub fn source_start_byte(&self) -> u32 {
        self.source_start_byte
    }
    pub fn source_end_byte(&self) -> u32 {
        self.source_end_byte
    }
}

impl fmt::Debug for MemoryCaptureAuthorization {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryCaptureAuthorization")
            .field("request", &"REDACTED")
            .field("consent_version", &self.consent_version)
            .field("source_segment_id", &self.source_segment_id)
            .field("source_generation", &self.source_generation)
            .field("source_span", &"REDACTED")
            .finish()
    }
}

pub trait MemoryCaptureLease {
    fn authorization(&self) -> &MemoryCaptureAuthorization;
}

/// Persistent implementations must atomically load and lease the current
/// consent state and source-segment generation. The lease must serialize
/// withdrawal, reviewer revocation, and source-generation mutation until it is
/// dropped. Unavailable state must fail closed.
pub trait MemoryCaptureAuthority: Send + Sync {
    fn acquire_capture_lease<'a>(
        &'a self,
        _request: &MemoryCaptureRequest,
    ) -> Result<Box<dyn MemoryCaptureLease + 'a>, MemoryAuthorityError> {
        Err(MemoryAuthorityError::Unavailable)
    }
}

pub struct MemoryDatabase {
    path: PathBuf,
    key: MemoryDatabaseKey,
    authority: Arc<dyn MemoryCaptureAuthority>,
    retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
    embedding_authority: Arc<dyn MemoryEmbeddingAuthority>,
    embedding_provider: Option<EmbeddingProviderBinding>,
}

impl MemoryDatabase {
    pub fn open(
        path: impl AsRef<Path>,
        source: &impl KeySource,
        authority: Arc<dyn MemoryCaptureAuthority>,
    ) -> Result<Self, MemoryError> {
        Self::open_with_components(
            path,
            source,
            authority,
            Arc::new(retrieval::DenyRetrievalAuthority),
            Arc::new(embedding::DenyEmbeddingAuthority),
            None,
        )
    }

    pub fn open_with_authorities(
        path: impl AsRef<Path>,
        source: &impl KeySource,
        authority: Arc<dyn MemoryCaptureAuthority>,
        retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
    ) -> Result<Self, MemoryError> {
        Self::open_with_components(
            path,
            source,
            authority,
            retrieval_authority,
            Arc::new(embedding::DenyEmbeddingAuthority),
            None,
        )
    }

    pub fn open_with_components(
        path: impl AsRef<Path>,
        source: &impl KeySource,
        authority: Arc<dyn MemoryCaptureAuthority>,
        retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
        embedding_authority: Arc<dyn MemoryEmbeddingAuthority>,
        embedding_provider: Option<Arc<dyn EmbeddingProvider>>,
    ) -> Result<Self, MemoryError> {
        Self::open_with_embedding_binding_components(
            path,
            source,
            authority,
            retrieval_authority,
            embedding_authority,
            embedding_provider.map(EmbeddingProviderBinding::external),
        )
    }

    pub fn open_with_embedding_binding_components(
        path: impl AsRef<Path>,
        source: &impl KeySource,
        authority: Arc<dyn MemoryCaptureAuthority>,
        retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
        embedding_authority: Arc<dyn MemoryEmbeddingAuthority>,
        embedding_provider: Option<EmbeddingProviderBinding>,
    ) -> Result<Self, MemoryError> {
        let master = source
            .load_or_create()
            .map_err(|_| MemoryError::KeyUnavailable)?;
        let key = derive_memory_database_key(&master).map_err(|_| MemoryError::KeyUnavailable)?;
        Self::open_with_key_and_embedding_binding_components(
            path,
            key,
            authority,
            retrieval_authority,
            embedding_authority,
            embedding_provider,
        )
    }

    pub fn open_with_key(
        path: impl AsRef<Path>,
        key: MemoryDatabaseKey,
        authority: Arc<dyn MemoryCaptureAuthority>,
    ) -> Result<Self, MemoryError> {
        Self::open_with_key_and_components(
            path,
            key,
            authority,
            Arc::new(retrieval::DenyRetrievalAuthority),
            Arc::new(embedding::DenyEmbeddingAuthority),
            None,
        )
    }

    pub fn open_with_key_and_authorities(
        path: impl AsRef<Path>,
        key: MemoryDatabaseKey,
        authority: Arc<dyn MemoryCaptureAuthority>,
        retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
    ) -> Result<Self, MemoryError> {
        Self::open_with_key_and_components(
            path,
            key,
            authority,
            retrieval_authority,
            Arc::new(embedding::DenyEmbeddingAuthority),
            None,
        )
    }

    pub fn open_with_key_and_components(
        path: impl AsRef<Path>,
        key: MemoryDatabaseKey,
        authority: Arc<dyn MemoryCaptureAuthority>,
        retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
        embedding_authority: Arc<dyn MemoryEmbeddingAuthority>,
        embedding_provider: Option<Arc<dyn EmbeddingProvider>>,
    ) -> Result<Self, MemoryError> {
        Self::open_with_key_and_embedding_binding_components(
            path,
            key,
            authority,
            retrieval_authority,
            embedding_authority,
            embedding_provider.map(EmbeddingProviderBinding::external),
        )
    }

    pub fn open_with_key_and_embedding_binding_components(
        path: impl AsRef<Path>,
        key: MemoryDatabaseKey,
        authority: Arc<dyn MemoryCaptureAuthority>,
        retrieval_authority: Arc<dyn MemoryRetrievalAuthority>,
        embedding_authority: Arc<dyn MemoryEmbeddingAuthority>,
        embedding_provider: Option<EmbeddingProviderBinding>,
    ) -> Result<Self, MemoryError> {
        let database = Self {
            path: path.as_ref().to_path_buf(),
            key,
            authority,
            retrieval_authority,
            embedding_authority,
            embedding_provider,
        };
        drop(connection::open_and_validate(
            &database.path,
            &database.key,
        )?);
        Ok(database)
    }

    pub fn capture_l0(
        &self,
        subject_id: &SubjectId,
        approved: &ApprovedTurn,
        request_id: Uuid,
    ) -> Result<L0TurnRecord, MemoryError> {
        let request = l0::capture_request(subject_id, approved, request_id)?;
        let lease = self
            .authority
            .acquire_capture_lease(&request)
            .map_err(MemoryError::from)?;
        let authorization = lease.authorization();
        authorization.validate_for(&request)?;
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let record = l0::capture(
            &transaction,
            authorization,
            subject_id,
            approved,
            request_id,
        )?;
        let commit = transaction.commit().map_err(|_| MemoryError::Database);
        drop(lease);
        commit?;
        Ok(record)
    }

    pub fn capture_l1(
        &self,
        subject_id: &SubjectId,
        l0_id: Uuid,
        request_id: Uuid,
        input: L1AtomInput,
    ) -> Result<L1AtomRecord, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let record = l1::capture(&transaction, subject_id, l0_id, request_id, input)?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        Ok(record)
    }

    pub fn list_l0(&self, subject_id: &SubjectId) -> Result<Vec<L0TurnRecord>, MemoryError> {
        l0::list(
            &connection::connect_ready(&self.path, &self.key)?,
            subject_id,
        )
    }

    pub fn list_l1(&self, subject_id: &SubjectId) -> Result<Vec<L1AtomRecord>, MemoryError> {
        l1::list(
            &connection::connect_ready(&self.path, &self.key)?,
            subject_id,
        )
    }

    pub fn search(&self, request: &SearchRequest) -> Result<SearchResponse, MemoryError> {
        let lease = self
            .retrieval_authority
            .acquire_retrieval_lease(request)
            .map_err(MemoryError::from)?;
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let result = retrieval::search(
            &mut connection,
            request,
            lease.grant(),
            self.embedding_provider.as_ref(),
        );
        drop(lease);
        result
    }

    pub fn begin_embedding_rebuild(
        &self,
        request: &MemoryEmbeddingRequest,
    ) -> Result<EmbeddingIndexState, MemoryError> {
        let provider_binding = self
            .embedding_provider
            .as_ref()
            .ok_or(MemoryError::EmbeddingProviderUnavailable)?;
        let lease = self
            .embedding_authority
            .acquire_embedding_lease(request)
            .map_err(MemoryError::from)?;
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let state = embedding::begin_rebuild(
            &transaction,
            request,
            lease.grant(),
            provider_binding.provider(),
        )?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        drop(lease);
        Ok(state)
    }

    pub fn index_atom_embedding(
        &self,
        request: &MemoryEmbeddingRequest,
    ) -> Result<EmbeddingRecord, MemoryError> {
        let provider_binding = self
            .embedding_provider
            .as_ref()
            .ok_or(MemoryError::EmbeddingProviderUnavailable)?;
        let lease = self
            .embedding_authority
            .acquire_embedding_lease(request)
            .map_err(MemoryError::from)?;
        let connection = connection::connect_ready(&self.path, &self.key)?;
        let prepared =
            embedding::prepare_index_atom(&connection, request, lease.grant(), provider_binding)?;
        drop(connection);
        let record = match prepared {
            embedding::PreparedIndexAtom::Replay(record) => record,
            embedding::PreparedIndexAtom::Pending {
                generation,
                content_sha256,
                values,
            } => {
                let mut connection = connection::connect_ready(&self.path, &self.key)?;
                let transaction = connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|_| MemoryError::Database)?;
                let record = embedding::commit_index_atom(
                    &transaction,
                    request,
                    lease.grant(),
                    provider_binding,
                    generation,
                    &content_sha256,
                    &values,
                )?;
                transaction.commit().map_err(|_| MemoryError::Database)?;
                record
            }
        };
        drop(lease);
        Ok(record)
    }

    pub fn complete_embedding_rebuild(
        &self,
        request: &MemoryEmbeddingRequest,
    ) -> Result<EmbeddingIndexState, MemoryError> {
        let provider_binding = self
            .embedding_provider
            .as_ref()
            .ok_or(MemoryError::EmbeddingProviderUnavailable)?;
        let lease = self
            .embedding_authority
            .acquire_embedding_lease(request)
            .map_err(MemoryError::from)?;
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let state =
            embedding::complete_rebuild(&transaction, request, lease.grant(), provider_binding)?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        drop(lease);
        Ok(state)
    }

    pub fn record_conflict(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
        input: ConflictInput,
    ) -> Result<ConflictRecord, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let record = conflict::record(&transaction, subject_id, request_id, input)?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        Ok(record)
    }

    pub fn create_l2_scene(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
        input: L2SceneInput,
    ) -> Result<L2SceneRecord, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let record = l2::create(&transaction, subject_id, request_id, input)?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        Ok(record)
    }

    pub fn revise_l2_scene(
        &self,
        subject_id: &SubjectId,
        scene_id: Uuid,
        request_id: Uuid,
        reason: SceneRevisionReason,
        input: L2SceneInput,
    ) -> Result<L2SceneRecord, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let record = l2::revise(
            &transaction,
            subject_id,
            scene_id,
            request_id,
            reason,
            input,
        )?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        Ok(record)
    }

    pub fn create_l3_persona_profile(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
        input: PersonaInput,
    ) -> Result<PersonaProfileRecord, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let record = l3::create_profile(&transaction, subject_id, request_id, input)?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        Ok(record)
    }

    pub fn retract_source(
        &self,
        request: &SourceRetractionRequest,
    ) -> Result<SourceRetractionReceipt, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let receipt = retraction::retract_source(&transaction, request)?;
        transaction.commit().map_err(|_| MemoryError::Database)?;
        Ok(receipt)
    }

    pub fn scan_for_source(
        &self,
        subject_id: &SubjectId,
        source_segment_id: Uuid,
    ) -> Result<RetractionIntegrityReport, MemoryError> {
        integrity::scan_for_source(
            &connection::connect_ready(&self.path, &self.key)?,
            subject_id,
            source_segment_id,
        )
    }

    pub fn rebuild_subject(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
        plan: &MemoryRebuildPlan,
    ) -> Result<MemoryRebuildJobRecord, MemoryError> {
        let mut connection = connection::connect_ready(&self.path, &self.key)?;
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| MemoryError::Database)?;
        let outcome = rebuild::rebuild_subject(&transaction, subject_id, request_id, plan);
        match outcome {
            Ok(outcome) => {
                transaction.commit().map_err(|_| MemoryError::Database)?;
                match outcome.projection_error {
                    Some(error) => Err(error),
                    None => Ok(outcome.record),
                }
            }
            Err(error) => {
                transaction.rollback().map_err(|_| MemoryError::Database)?;
                Err(error)
            }
        }
    }

    pub fn deterministic_digest(&self, subject_id: &SubjectId) -> Result<String, MemoryError> {
        integrity::deterministic_digest(
            &connection::connect_ready(&self.path, &self.key)?,
            subject_id,
        )
    }
}

fn validate_subject(subject_id: &SubjectId) -> Result<(), MemoryError> {
    let length = subject_id.as_str().len();
    if length == 0 || length > MAX_SUBJECT_ID_BYTES {
        Err(MemoryError::InvalidRequest)
    } else {
        Ok(())
    }
}

pub(crate) fn map_write_error(error: rusqlite::Error) -> MemoryError {
    match error {
        rusqlite::Error::SqliteFailure(code, _)
            if matches!(
                code.extended_code,
                rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE
                    | rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY
            ) =>
        {
            MemoryError::IdempotencyConflict
        }
        _ => MemoryError::Database,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sqlite_failure(extended_code: i32) -> rusqlite::Error {
        rusqlite::Error::SqliteFailure(
            rusqlite::ffi::Error {
                code: rusqlite::ErrorCode::ConstraintViolation,
                extended_code,
            },
            None,
        )
    }

    #[test]
    fn write_error_mapping_only_treats_unique_identity_collisions_as_conflicts() {
        assert_eq!(
            map_write_error(sqlite_failure(rusqlite::ffi::SQLITE_CONSTRAINT_UNIQUE)),
            MemoryError::IdempotencyConflict
        );
        assert_eq!(
            map_write_error(sqlite_failure(rusqlite::ffi::SQLITE_CONSTRAINT_PRIMARYKEY)),
            MemoryError::IdempotencyConflict
        );
        for extended_code in [
            rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY,
            rusqlite::ffi::SQLITE_CONSTRAINT_CHECK,
            rusqlite::ffi::SQLITE_CONSTRAINT_TRIGGER,
            rusqlite::ffi::SQLITE_BUSY,
            rusqlite::ffi::SQLITE_FULL,
            rusqlite::ffi::SQLITE_CORRUPT,
        ] {
            assert_eq!(
                map_write_error(sqlite_failure(extended_code)),
                MemoryError::Database
            );
        }
    }
}
