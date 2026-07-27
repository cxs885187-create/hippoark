#![allow(dead_code)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard};

use hippo_domain::SubjectId;
use hippo_memory::{
    AuthorizationScope, EmbeddingProvider, EmbeddingProviderBinding, L1AtomInput, L1AtomRecord,
    L1AtomType, MemoryCaptureAuthority, MemoryCaptureAuthorization, MemoryCaptureLease,
    MemoryCaptureRequest, MemoryDatabase, MemoryEmbeddingAuthority, MemoryEmbeddingAuthorityError,
    MemoryEmbeddingGrant, MemoryEmbeddingLease, MemoryEmbeddingRequest, MemoryError,
    MemoryRetrievalAuthority, MemoryRetrievalAuthorityError, MemoryRetrievalLease,
    MemorySearchGrant, ReviewStatus, SearchRequest, Sensitivity, SourceSpan,
};
use hippo_policy::ConsentVersion;
use hippo_redaction::{
    ApprovalCommand, ApprovedTurn, MachineTranscriptCommand, RedactedArtifact,
    RedactedArtifactMetadata, RedactionArtifactAllocation, RedactionArtifactAuthority,
    RedactionArtifactRequest, RedactionAuthorityError, RedactionPipeline, ReviewApprovalAuthority,
    ReviewApprovalAuthorityError, ReviewApprovalRecord, ReviewApprovalRequest, ReviewService,
    ReviewWorkflow, ReviewerAuthenticationError, ReviewerAuthenticator,
    ReviewerAuthorizationRequest, ReviewerCredential, ReviewerRole, TranscriptMutationAction,
    TranscriptMutationAuthority, TranscriptMutationAuthorityError, TranscriptMutationCommit,
    TranscriptMutationReceipt, TranscriptService, VerifiedReviewerAssertion,
};
use hippo_secrets::{
    KeySource, TestKeySource, derive_memory_database_key, derive_restricted_raw_key,
};
use rusqlite::{Connection, ffi};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const SUBJECT_A: &str = "synthetic-memory-subject-a";
pub const SUBJECT_B: &str = "synthetic-memory-subject-b";
pub const TEST_MASTER_KEY: [u8; 32] = [0x63; 32];

pub struct TestMemory {
    _directory: tempfile::TempDir,
    path: PathBuf,
    authority: Arc<SyntheticMemoryAuthority>,
    retrieval_authority: Arc<SyntheticRetrievalAuthority>,
    embedding_authority: Arc<SyntheticEmbeddingAuthority>,
    database: MemoryDatabase,
}

impl TestMemory {
    pub fn new() -> Self {
        Self::with_embedding_binding(None)
    }

    pub fn new_with_embedding_provider(provider: Arc<dyn EmbeddingProvider>) -> Self {
        Self::with_embedding_binding(Some(EmbeddingProviderBinding::external(provider)))
    }

    pub fn new_with_trusted_local_embedding_provider(provider: Arc<dyn EmbeddingProvider>) -> Self {
        Self::with_embedding_binding(Some(EmbeddingProviderBinding::trusted_local(provider)))
    }

    fn with_embedding_binding(provider: Option<EmbeddingProviderBinding>) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("memory.db");
        let authority = Arc::new(SyntheticMemoryAuthority::default());
        let retrieval_authority = Arc::new(SyntheticRetrievalAuthority::default());
        let embedding_authority = Arc::new(SyntheticEmbeddingAuthority::default());
        let database = MemoryDatabase::open_with_embedding_binding_components(
            &path,
            &TestKeySource::new(TEST_MASTER_KEY),
            authority.clone(),
            retrieval_authority.clone(),
            embedding_authority.clone(),
            provider,
        )
        .unwrap();
        Self {
            _directory: directory,
            path,
            authority,
            retrieval_authority,
            embedding_authority,
            database,
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn database(&self) -> &MemoryDatabase {
        &self.database
    }

    pub fn authority(&self) -> &SyntheticMemoryAuthority {
        &self.authority
    }

    pub fn retrieval_authority(&self) -> &SyntheticRetrievalAuthority {
        &self.retrieval_authority
    }

    pub fn embedding_authority(&self) -> &SyntheticEmbeddingAuthority {
        &self.embedding_authority
    }

    pub fn reopen(&self) -> Result<MemoryDatabase, MemoryError> {
        MemoryDatabase::open_with_components(
            &self.path,
            &TestKeySource::new(TEST_MASTER_KEY),
            self.authority.clone(),
            self.retrieval_authority.clone(),
            self.embedding_authority.clone(),
            None,
        )
    }

    pub fn reopen_with_embedding_provider(
        &self,
        provider: Arc<dyn EmbeddingProvider>,
    ) -> Result<MemoryDatabase, MemoryError> {
        MemoryDatabase::open_with_components(
            &self.path,
            &TestKeySource::new(TEST_MASTER_KEY),
            self.authority.clone(),
            self.retrieval_authority.clone(),
            self.embedding_authority.clone(),
            Some(provider),
        )
    }

    pub fn reopen_with_trusted_local_embedding_provider(
        &self,
        provider: Arc<dyn EmbeddingProvider>,
    ) -> Result<MemoryDatabase, MemoryError> {
        MemoryDatabase::open_with_embedding_binding_components(
            &self.path,
            &TestKeySource::new(TEST_MASTER_KEY),
            self.authority.clone(),
            self.retrieval_authority.clone(),
            self.embedding_authority.clone(),
            Some(EmbeddingProviderBinding::trusted_local(provider)),
        )
    }
}

#[derive(Default)]
pub struct SyntheticEmbeddingAuthority {
    allowed: Mutex<HashMap<Uuid, (MemoryEmbeddingRequest, MemoryEmbeddingGrant)>>,
    lifecycle: RwLock<()>,
}

impl SyntheticEmbeddingAuthority {
    pub fn allow(&self, request: &MemoryEmbeddingRequest) {
        let grant = MemoryEmbeddingGrant::new(request);
        let mut allowed = self.allowed.lock().unwrap();
        assert!(
            allowed
                .get(&request.request_id())
                .is_none_or(|(stored_request, stored_grant)| {
                    stored_request == request && stored_grant == &grant
                }),
            "synthetic embedding request was configured with conflicting bindings"
        );
        allowed.insert(request.request_id(), (request.clone(), grant));
    }

    pub fn try_revoke(&self, request_id: Uuid) -> bool {
        let Ok(_lifecycle) = self.lifecycle.try_write() else {
            return false;
        };
        self.allowed.lock().unwrap().remove(&request_id);
        true
    }
}

struct SyntheticEmbeddingLease<'a> {
    _lifecycle: RwLockReadGuard<'a, ()>,
    grant: MemoryEmbeddingGrant,
}

impl MemoryEmbeddingLease for SyntheticEmbeddingLease<'_> {
    fn grant(&self) -> &MemoryEmbeddingGrant {
        &self.grant
    }
}

impl MemoryEmbeddingAuthority for SyntheticEmbeddingAuthority {
    fn acquire_embedding_lease<'a>(
        &'a self,
        request: &MemoryEmbeddingRequest,
    ) -> Result<Box<dyn MemoryEmbeddingLease + 'a>, MemoryEmbeddingAuthorityError> {
        let lifecycle = self
            .lifecycle
            .read()
            .map_err(|_| MemoryEmbeddingAuthorityError::InvalidState)?;
        let allowed = self.allowed.lock().unwrap();
        let (stored_request, grant) = allowed
            .get(&request.request_id())
            .ok_or(MemoryEmbeddingAuthorityError::Unavailable)?;
        if stored_request != request {
            return Err(MemoryEmbeddingAuthorityError::Denied);
        }
        let grant = grant.clone();
        drop(allowed);
        Ok(Box::new(SyntheticEmbeddingLease {
            _lifecycle: lifecycle,
            grant,
        }))
    }
}

#[derive(Default)]
pub struct SyntheticRetrievalAuthority {
    allowed: Mutex<HashMap<Uuid, (SearchRequest, MemorySearchGrant)>>,
}

impl SyntheticRetrievalAuthority {
    pub fn allow(
        &self,
        request: &SearchRequest,
        scopes: impl IntoIterator<Item = AuthorizationScope>,
        max_sensitivity: Sensitivity,
    ) {
        let grant = MemorySearchGrant::new(request, scopes, max_sensitivity).unwrap();
        let mut allowed = self.allowed.lock().unwrap();
        assert!(
            allowed
                .get(&request.request_id())
                .is_none_or(|(stored_request, stored_grant)| {
                    stored_request == request && stored_grant == &grant
                }),
            "synthetic retrieval request was configured with conflicting bindings"
        );
        allowed.insert(request.request_id(), (request.clone(), grant));
    }
}

struct SyntheticRetrievalLease<'a> {
    _allowed: MutexGuard<'a, HashMap<Uuid, (SearchRequest, MemorySearchGrant)>>,
    grant: MemorySearchGrant,
}

impl MemoryRetrievalLease for SyntheticRetrievalLease<'_> {
    fn grant(&self) -> &MemorySearchGrant {
        &self.grant
    }
}

impl MemoryRetrievalAuthority for SyntheticRetrievalAuthority {
    fn acquire_retrieval_lease<'a>(
        &'a self,
        request: &SearchRequest,
    ) -> Result<Box<dyn MemoryRetrievalLease + 'a>, MemoryRetrievalAuthorityError> {
        let allowed = self.allowed.lock().unwrap();
        let (stored_request, grant) = allowed
            .get(&request.request_id())
            .ok_or(MemoryRetrievalAuthorityError::Unavailable)?;
        if stored_request != request {
            return Err(MemoryRetrievalAuthorityError::Denied);
        }
        let grant = grant.clone();
        Ok(Box::new(SyntheticRetrievalLease {
            _allowed: allowed,
            grant,
        }))
    }
}

#[derive(Clone)]
struct AllowedCapture {
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    event_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    redaction_epoch: u64,
    reviewer_auth_epoch: u64,
    consent_version: ConsentVersion,
    source_segment_id: Uuid,
    source_generation: u64,
    start_byte: u32,
    end_byte: u32,
}

#[derive(Default)]
pub struct SyntheticMemoryAuthority {
    allowed: Mutex<HashMap<Uuid, AllowedCapture>>,
}

impl SyntheticMemoryAuthority {
    pub fn allow(&self, approved: &ApprovedTurn, source_segment_id: Uuid, end_byte: u32) {
        let event = approved.event();
        let candidate = approved.memory_candidate();
        self.allowed.lock().unwrap().insert(
            event.event_id(),
            AllowedCapture {
                subject_id: event.subject_id().clone(),
                session_id: event.session_id(),
                turn_id: event.turn_id(),
                event_id: event.event_id(),
                source_version_id: candidate.metadata().source_version_id(),
                source_revision: candidate.metadata().source_revision(),
                redaction_epoch: candidate.metadata().epoch(),
                reviewer_auth_epoch: event.reviewer_auth_epoch(),
                consent_version: ConsentVersion::new(1).unwrap(),
                source_segment_id,
                source_generation: 1,
                start_byte: 0,
                end_byte,
            },
        );
    }
}

struct SyntheticCaptureLease<'a> {
    _allowed: MutexGuard<'a, HashMap<Uuid, AllowedCapture>>,
    authorization: MemoryCaptureAuthorization,
}

impl MemoryCaptureLease for SyntheticCaptureLease<'_> {
    fn authorization(&self) -> &MemoryCaptureAuthorization {
        &self.authorization
    }
}

impl MemoryCaptureAuthority for SyntheticMemoryAuthority {
    fn acquire_capture_lease<'a>(
        &'a self,
        request: &MemoryCaptureRequest,
    ) -> Result<Box<dyn MemoryCaptureLease + 'a>, hippo_memory::MemoryAuthorityError> {
        let allowed = self.allowed.lock().unwrap();
        let entry = allowed
            .get(&request.event_id())
            .ok_or(hippo_memory::MemoryAuthorityError::Unavailable)?;
        if entry.subject_id != *request.subject_id()
            || entry.session_id != request.session_id()
            || entry.turn_id != request.turn_id()
            || entry.event_id != request.event_id()
            || entry.source_version_id != request.source_version_id()
            || entry.source_revision != request.source_revision()
            || entry.redaction_epoch != request.redaction_epoch()
            || entry.reviewer_auth_epoch != request.reviewer_auth_epoch()
        {
            return Err(hippo_memory::MemoryAuthorityError::Denied);
        }
        let authorization = MemoryCaptureAuthorization::new(
            request,
            entry.consent_version,
            entry.source_segment_id,
            entry.source_generation,
            entry.start_byte,
            entry.end_byte,
        )?;
        Ok(Box::new(SyntheticCaptureLease {
            _allowed: allowed,
            authorization,
        }))
    }
}

pub fn subject(value: &str) -> SubjectId {
    SubjectId::parse(value).unwrap()
}

pub fn source_span(source_segment_id: Uuid, start_byte: u32, end_byte: u32) -> SourceSpan {
    SourceSpan::new(source_segment_id, start_byte, end_byte).unwrap()
}

#[derive(Clone, Copy, Debug)]
pub struct RawAtom {
    atom_id: Uuid,
    source_segment_id: Uuid,
}

impl RawAtom {
    pub fn atom_id(self) -> Uuid {
        self.atom_id
    }

    pub fn source_segment_id(self) -> Uuid {
        self.source_segment_id
    }
}

pub fn insert_raw_atom(
    memory: &TestMemory,
    subject_id: &str,
    content: &str,
    scope: AuthorizationScope,
    sensitivity: Sensitivity,
    review_status: ReviewStatus,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
) -> RawAtom {
    let connection = open_raw_memory_connection(memory.path());
    insert_raw_atom_with_connection(
        &connection,
        subject_id,
        content,
        scope,
        sensitivity,
        review_status,
        expires_at,
    )
}

pub fn insert_raw_atom_with_connection(
    connection: &Connection,
    subject_id: &str,
    content: &str,
    scope: AuthorizationScope,
    sensitivity: Sensitivity,
    review_status: ReviewStatus,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
) -> RawAtom {
    let created_at = chrono::Utc::now().to_rfc3339();
    let l0_id = Uuid::new_v4();
    let session_id = Uuid::new_v4();
    let source_turn_id = Uuid::new_v4();
    let source_version_id = Uuid::new_v4();
    let redaction_artifact_id = Uuid::new_v4();
    let accepted_event_id = Uuid::new_v4();
    let approval_request_id = Uuid::new_v4();
    let capture_request_id = Uuid::new_v4();
    let source_segment_id = Uuid::new_v4();
    let end_byte = i64::try_from(content.len()).unwrap();
    connection
        .execute(
            "INSERT INTO memory_l0_turns(
                l0_id, subject_id, session_id, source_turn_id, source_version_id,
                source_revision, redaction_artifact_id, redaction_epoch,
                accepted_event_id, approval_request_id, capture_request_id,
                payload_sha256, redacted_text, content_origin, untrusted_instruction,
                consent_version, source_segment_id, source_generation,
                source_start_byte, source_end_byte, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, 1, ?7, ?8, ?9, ?10, ?11,
                       'quoted_participant_speech', 0, 1, ?12, 1, 0, ?13, ?14)",
            rusqlite::params![
                l0_id.to_string(),
                subject_id,
                session_id.to_string(),
                source_turn_id.to_string(),
                source_version_id.to_string(),
                redaction_artifact_id.to_string(),
                accepted_event_id.to_string(),
                approval_request_id.to_string(),
                capture_request_id.to_string(),
                "a".repeat(64),
                content,
                source_segment_id.to_string(),
                end_byte,
                created_at,
            ],
        )
        .unwrap();
    let atom_id = Uuid::new_v4();
    connection
        .execute(
            "INSERT INTO memory_l1_atoms(
                atom_id, subject_id, l0_id, atom_type, content, confidence, importance,
                sensitivity, authorization_scope, review_status, conflict_group_id,
                created_by_run_id, request_id, payload_sha256, created_at, expires_at
             ) VALUES (?1, ?2, ?3, 'episodic_event', ?4, 0.9, 0.8, ?5, ?6, ?7,
                       NULL, ?8, ?9, ?10, ?11, ?12)",
            rusqlite::params![
                atom_id.to_string(),
                subject_id,
                l0_id.to_string(),
                content,
                sensitivity.as_str(),
                scope.as_str(),
                review_status.as_str(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                "b".repeat(64),
                created_at,
                expires_at.map(|value| value.to_rfc3339()),
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO memory_source_links(
                source_link_id, subject_id, atom_id, l0_id, source_segment_id,
                start_byte, end_byte, request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                Uuid::new_v4().to_string(),
                subject_id,
                atom_id.to_string(),
                l0_id.to_string(),
                source_segment_id.to_string(),
                end_byte,
                Uuid::new_v4().to_string(),
                "c".repeat(64),
                created_at,
            ],
        )
        .unwrap();
    RawAtom {
        atom_id,
        source_segment_id,
    }
}

pub fn seed_approved_atom(
    memory: &TestMemory,
    subject_id: &str,
    content: &str,
    scope: AuthorizationScope,
    sensitivity: Sensitivity,
) -> L1AtomRecord {
    seed_approved_atom_with_conflict(memory, subject_id, content, scope, sensitivity, None)
}

pub fn seed_approved_atom_with_conflict(
    memory: &TestMemory,
    subject_id: &str,
    content: &str,
    scope: AuthorizationScope,
    sensitivity: Sensitivity,
    conflict_group_id: Option<Uuid>,
) -> L1AtomRecord {
    let session_id = Uuid::new_v4();
    let turn_id = Uuid::new_v4();
    let source_segment_id = Uuid::new_v4();
    let approved = approved_turn(subject_id, session_id, turn_id, content);
    memory.authority().allow(
        &approved,
        source_segment_id,
        u32::try_from(content.len()).unwrap(),
    );
    let l0 = memory
        .database()
        .capture_l0(&subject(subject_id), &approved, Uuid::new_v4())
        .unwrap();
    memory
        .database()
        .capture_l1(
            &subject(subject_id),
            l0.l0_id(),
            Uuid::new_v4(),
            L1AtomInput::new(
                L1AtomType::EpisodicEvent,
                content.to_owned(),
                0.9,
                0.8,
                sensitivity,
                scope,
                ReviewStatus::Approved,
                conflict_group_id,
                Uuid::new_v4(),
                source_span(source_segment_id, 0, u32::try_from(content.len()).unwrap()),
            ),
        )
        .unwrap()
}

pub fn approved_turn(
    subject_id: &str,
    session_id: Uuid,
    turn_id: Uuid,
    text: &str,
) -> ApprovedTurn {
    let reviewer = Arc::new(SyntheticReviewer);
    let mutations = Arc::new(SyntheticMutationAuthority::default());
    let transcript_service = TranscriptService::new(reviewer.clone(), mutations.clone());
    let pending_request_id = Uuid::new_v4();
    let pending_command = MachineTranscriptCommand {
        request_id: pending_request_id,
        subject_id: subject(subject_id),
        session_id,
        turn_id,
        text: text.to_owned(),
    };
    mutations.allow_pending(&pending_command);
    let pending = transcript_service
        .begin_transcript(pending_command)
        .unwrap();
    let draft_request_id = Uuid::new_v4();
    mutations.allow_machine_draft(
        pending_request_id,
        draft_request_id,
        &subject(subject_id),
        session_id,
        turn_id,
        text,
    );
    let transcript = transcript_service
        .create_machine_draft(pending, draft_request_id)
        .unwrap();
    let source = transcript_service
        .latest_for_redaction(&transcript)
        .unwrap();
    let master = TestKeySource::new([0x51; 32]).load_or_create().unwrap();
    let artifact_authority = Arc::new(SyntheticArtifactAuthority::default());
    let redaction_request_id = Uuid::new_v4();
    artifact_authority.allow_redaction(
        redaction_request_id,
        &subject(subject_id),
        session_id,
        turn_id,
        transcript.current().version_id(),
        transcript.current().version_number(),
        transcript.current().content_digest(),
    );
    let redaction = RedactionPipeline::new(
        derive_restricted_raw_key(&master).unwrap(),
        artifact_authority,
    );
    let artifact = redaction.redact(source, redaction_request_id).unwrap();
    let review_request_id = Uuid::new_v4();
    mutations.allow_review_request(
        &artifact,
        review_request_id,
        &subject(subject_id),
        session_id,
        turn_id,
    );
    let approval_request_id = Uuid::new_v4();
    let approval_authority = Arc::new(SyntheticApprovalAuthority::default());
    approval_authority.allow_approval(
        &artifact,
        approval_request_id,
        &subject(subject_id),
        session_id,
        turn_id,
    );
    let mut review = ReviewWorkflow::new(artifact, mutations);
    review.request_review(review_request_id).unwrap();
    ReviewService::new(reviewer, approval_authority)
        .approve(
            &mut review,
            &transcript,
            ApprovalCommand {
                request_id: approval_request_id,
                reviewer_credential: ReviewerCredential::new("synthetic-reviewer-credential")
                    .unwrap(),
            },
        )
        .unwrap()
}

pub fn open_raw_memory_connection(path: &Path) -> Connection {
    let master = TestKeySource::new(TEST_MASTER_KEY)
        .load_or_create()
        .unwrap();
    let key = derive_memory_database_key(&master).unwrap();
    open_raw_connection_with_bytes(path, key.as_bytes())
}

pub fn open_raw_connection_with_bytes(path: &Path, key: &[u8; 32]) -> Connection {
    let connection = Connection::open(path).unwrap();
    let result = unsafe {
        ffi::sqlite3_key_v2(
            connection.handle(),
            c"main".as_ptr(),
            key.as_ptr().cast(),
            i32::try_from(key.len()).unwrap(),
        )
    };
    assert_eq!(result, ffi::SQLITE_OK);
    connection
}

pub fn create_v1_memory_database(path: &Path) {
    let connection = open_raw_memory_connection(path);
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .unwrap();
    connection
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
    version INTEGER NOT NULL PRIMARY KEY,
    checksum TEXT NOT NULL,
    applied_at TEXT NOT NULL
);",
        )
        .unwrap();
    let migration = include_str!("../../migrations/0001_memory.sql");
    connection.execute_batch(migration).unwrap();
    let checksum = Sha256::digest(migration.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>();
    connection
        .execute(
            "INSERT INTO schema_migrations(version, checksum, applied_at) VALUES (1, ?1, ?2)",
            rusqlite::params![checksum, chrono::Utc::now().to_rfc3339()],
        )
        .unwrap();
}

pub fn create_v1_memory_database_with_synthetic_legacy_embedding(
    path: &Path,
    model_id: &str,
) -> Uuid {
    create_v1_memory_database(path);
    let connection = open_raw_memory_connection(path);
    connection
        .pragma_update(None, "foreign_keys", "ON")
        .unwrap();
    let subject_id = subject(SUBJECT_A);
    let l0_id = Uuid::new_v4();
    let atom_id = Uuid::new_v4();
    let source_segment_id = Uuid::new_v4();
    let content = "synthetic encrypted v1 legacy embedding marker";
    let created_at = chrono::Utc::now().to_rfc3339();
    connection
        .execute(
            "INSERT INTO memory_l0_turns(
                l0_id, subject_id, session_id, source_turn_id, source_version_id,
                source_revision, redaction_artifact_id, redaction_epoch, accepted_event_id,
                approval_request_id, capture_request_id, payload_sha256, redacted_text,
                content_origin, untrusted_instruction, consent_version, source_segment_id,
                source_generation, source_start_byte, source_end_byte, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, 1, ?7, ?8, ?9, ?10, ?11,
                'quoted_participant_speech', 0, 1, ?12, 1, 0, ?13, ?14)",
            rusqlite::params![
                l0_id.to_string(),
                subject_id.as_str(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                "a".repeat(64),
                content,
                source_segment_id.to_string(),
                i64::try_from(content.len()).unwrap(),
                created_at,
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO memory_l1_atoms(
                atom_id, subject_id, l0_id, atom_type, content, confidence, importance,
                sensitivity, authorization_scope, review_status, conflict_group_id,
                created_by_run_id, request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, 'episodic_event', ?4, 0.9, 0.8, 'standard',
                'local_agent_use', 'approved', NULL, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                atom_id.to_string(),
                subject_id.as_str(),
                l0_id.to_string(),
                content,
                Uuid::new_v4().to_string(),
                Uuid::new_v4().to_string(),
                "b".repeat(64),
                created_at,
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO memory_source_links(
                source_link_id, subject_id, atom_id, l0_id, source_segment_id,
                start_byte, end_byte, request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6, ?7, ?8, ?9)",
            rusqlite::params![
                Uuid::new_v4().to_string(),
                subject_id.as_str(),
                atom_id.to_string(),
                l0_id.to_string(),
                source_segment_id.to_string(),
                i64::try_from(content.len()).unwrap(),
                Uuid::new_v4().to_string(),
                "c".repeat(64),
                created_at,
            ],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO memory_embeddings(
                embedding_id, subject_id, atom_id, model_id, vector,
                request_id, payload_sha256, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            rusqlite::params![
                Uuid::new_v4().to_string(),
                subject_id.as_str(),
                atom_id.to_string(),
                model_id,
                [0_u8; 8].as_slice(),
                Uuid::new_v4().to_string(),
                "d".repeat(64),
                created_at,
            ],
        )
        .unwrap();
    atom_id
}

struct SyntheticReviewer;

impl ReviewerAuthenticator for SyntheticReviewer {
    fn authenticate(
        &self,
        credential: &ReviewerCredential,
        request: &ReviewerAuthorizationRequest,
    ) -> Result<VerifiedReviewerAssertion, ReviewerAuthenticationError> {
        if !credential.matches_opaque("synthetic-reviewer-credential") {
            return Err(ReviewerAuthenticationError);
        }
        VerifiedReviewerAssertion::new(
            "synthetic-reviewer",
            ReviewerRole::Researcher,
            1,
            request.subject_id().clone(),
            request.session_id(),
            request.turn_id(),
            request.action_digest(),
            request.action_at() - chrono::Duration::seconds(1),
            request.action_at() + chrono::Duration::seconds(30),
        )
        .map_err(|_| ReviewerAuthenticationError)
    }
}

#[derive(Clone, Eq, PartialEq)]
struct ExpectedMutation {
    action: TranscriptMutationAction,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    canonical_digest: [u8; 32],
}

impl ExpectedMutation {
    fn matches(&self, request: &hippo_redaction::TranscriptMutationRequest) -> bool {
        self.action == request.action()
            && self.subject_id == *request.subject_id()
            && self.session_id == request.session_id()
            && self.turn_id == request.turn_id()
            && self.canonical_digest == request.canonical_digest()
    }
}

#[derive(Default)]
struct SyntheticMutationState {
    allowed: HashMap<Uuid, ExpectedMutation>,
    receipts: HashMap<Uuid, TranscriptMutationReceipt>,
}

#[derive(Default)]
struct SyntheticMutationAuthority {
    state: Mutex<SyntheticMutationState>,
}

impl SyntheticMutationAuthority {
    fn allow_pending(&self, command: &MachineTranscriptCommand) {
        self.allow(
            command.request_id,
            ExpectedMutation {
                action: TranscriptMutationAction::Pending,
                subject_id: command.subject_id.clone(),
                session_id: command.session_id,
                turn_id: command.turn_id,
                canonical_digest: pending_mutation_digest(command),
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn allow_machine_draft(
        &self,
        pending_request_id: Uuid,
        request_id: Uuid,
        subject_id: &SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        text: &str,
    ) {
        let pending_mutation_id = self
            .state
            .lock()
            .unwrap()
            .receipts
            .get(&pending_request_id)
            .expect("the synthetic pending mutation must be committed first")
            .mutation_id();
        self.allow(
            request_id,
            ExpectedMutation {
                action: TranscriptMutationAction::MachineDraft,
                subject_id: subject_id.clone(),
                session_id,
                turn_id,
                canonical_digest: machine_draft_mutation_digest(
                    pending_request_id,
                    pending_mutation_id,
                    request_id,
                    subject_id,
                    session_id,
                    turn_id,
                    text,
                ),
            },
        );
    }

    fn allow_review_request(
        &self,
        artifact: &RedactedArtifact,
        request_id: Uuid,
        subject_id: &SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
    ) {
        self.allow(
            request_id,
            ExpectedMutation {
                action: TranscriptMutationAction::ReviewRequested,
                subject_id: subject_id.clone(),
                session_id,
                turn_id,
                canonical_digest: review_request_mutation_digest(
                    artifact, request_id, subject_id, session_id, turn_id,
                ),
            },
        );
    }

    fn allow(&self, request_id: Uuid, expected: ExpectedMutation) {
        let mut state = self.state.lock().unwrap();
        assert!(
            state.receipts.get(&request_id).is_none_or(|receipt| {
                receipt.action() == expected.action
                    && receipt.subject_id() == &expected.subject_id
                    && receipt.session_id() == expected.session_id
                    && receipt.turn_id() == expected.turn_id
                    && receipt.canonical_digest() == expected.canonical_digest
            }),
            "synthetic mutation request was reconfigured after commit"
        );
        assert!(
            state
                .allowed
                .get(&request_id)
                .is_none_or(|configured| configured == &expected),
            "synthetic mutation request was configured with conflicting bindings"
        );
        state.allowed.insert(request_id, expected);
    }

    fn receipt_count(&self) -> usize {
        self.state.lock().unwrap().receipts.len()
    }
}

impl TranscriptMutationAuthority for SyntheticMutationAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<TranscriptMutationReceipt>, TranscriptMutationAuthorityError> {
        let state = self.state.lock().unwrap();
        if let Some(receipt) = state.receipts.get(&request_id) {
            if receipt.subject_id() != subject_id {
                return Err(TranscriptMutationAuthorityError::IdempotencyConflict);
            }
            return Ok(Some(receipt.clone()));
        }
        if state
            .allowed
            .get(&request_id)
            .is_some_and(|expected| &expected.subject_id != subject_id)
        {
            return Err(TranscriptMutationAuthorityError::IdempotencyConflict);
        }
        Ok(None)
    }

    fn commit(
        &self,
        request: &hippo_redaction::TranscriptMutationRequest,
    ) -> Result<TranscriptMutationCommit, TranscriptMutationAuthorityError> {
        let mut state = self.state.lock().unwrap();
        if let Some(receipt) = state.receipts.get(&request.request_id()) {
            if receipt.action() != request.action()
                || receipt.subject_id() != request.subject_id()
                || receipt.session_id() != request.session_id()
                || receipt.turn_id() != request.turn_id()
                || receipt.canonical_digest() != request.canonical_digest()
            {
                return Err(TranscriptMutationAuthorityError::IdempotencyConflict);
            }
            return Ok(TranscriptMutationCommit::replayed(receipt.clone()));
        }
        let expected = state
            .allowed
            .get(&request.request_id())
            .ok_or(TranscriptMutationAuthorityError::Unavailable)?;
        if !expected.matches(request) {
            return Err(TranscriptMutationAuthorityError::IdempotencyConflict);
        }
        let receipt = TranscriptMutationReceipt::new(
            Uuid::new_v4(),
            request.request_id(),
            request.action(),
            request.subject_id().clone(),
            request.session_id(),
            request.turn_id(),
            request.canonical_digest(),
            chrono::Utc::now(),
        )?;
        state.receipts.insert(request.request_id(), receipt.clone());
        Ok(TranscriptMutationCommit::committed(receipt))
    }
}

#[derive(Clone, Eq, PartialEq)]
struct ExpectedArtifactRequest {
    canonical_digest: [u8; 32],
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
}

impl ExpectedArtifactRequest {
    fn matches(&self, request: &RedactionArtifactRequest) -> bool {
        self.canonical_digest == request.canonical_digest()
            && self.subject_id == *request.subject_id()
            && self.session_id == request.session_id()
            && self.turn_id == request.turn_id()
            && self.source_version_id == request.source_version_id()
            && self.source_revision == request.source_revision()
            && self.source_content_digest == request.source_content_digest()
    }
}

struct SyntheticArtifactAllocation {
    allocation: RedactionArtifactAllocation,
    artifact_id: Uuid,
    epoch: u64,
}

#[derive(Default)]
struct SyntheticArtifactState {
    allowed: HashMap<Uuid, ExpectedArtifactRequest>,
    allocations: HashMap<Uuid, SyntheticArtifactAllocation>,
    stored: HashMap<Uuid, RedactedArtifact>,
}

#[derive(Default)]
struct SyntheticArtifactAuthority {
    state: Mutex<SyntheticArtifactState>,
}

impl SyntheticArtifactAuthority {
    #[allow(clippy::too_many_arguments)]
    fn allow_redaction(
        &self,
        request_id: Uuid,
        subject_id: &SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        source_version_id: Uuid,
        source_revision: u64,
        source_content_digest: [u8; 32],
    ) {
        let expected = ExpectedArtifactRequest {
            canonical_digest: redaction_request_digest(
                request_id,
                subject_id,
                session_id,
                turn_id,
                source_version_id,
                source_revision,
                source_content_digest,
            ),
            subject_id: subject_id.clone(),
            session_id,
            turn_id,
            source_version_id,
            source_revision,
            source_content_digest,
        };
        let mut state = self.state.lock().unwrap();
        assert!(
            state
                .allowed
                .get(&request_id)
                .is_none_or(|configured| configured == &expected),
            "synthetic redaction request was configured with conflicting bindings"
        );
        state.allowed.insert(request_id, expected);
    }

    fn allocation_count(&self) -> usize {
        self.state.lock().unwrap().allocations.len()
    }

    fn stored_count(&self) -> usize {
        self.state.lock().unwrap().stored.len()
    }
}

impl RedactionArtifactAuthority for SyntheticArtifactAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError> {
        let state = self.state.lock().unwrap();
        if let Some(stored) = state.stored.get(&request_id) {
            let expected = state
                .allowed
                .get(&request_id)
                .ok_or(RedactionAuthorityError::InvalidRecord)?;
            if &expected.subject_id != subject_id {
                return Err(RedactionAuthorityError::IdempotencyConflict);
            }
            return Ok(Some(stored.clone()));
        }
        if state
            .allowed
            .get(&request_id)
            .is_some_and(|expected| &expected.subject_id != subject_id)
        {
            return Err(RedactionAuthorityError::IdempotencyConflict);
        }
        Ok(None)
    }

    fn allocate(
        &self,
        request: &RedactionArtifactRequest,
    ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
        let mut state = self.state.lock().unwrap();
        let expected = state
            .allowed
            .get(&request.request_id())
            .ok_or(RedactionAuthorityError::Unavailable)?;
        if !expected.matches(request) {
            return Err(RedactionAuthorityError::IdempotencyConflict);
        }
        if let Some(existing) = state.allocations.get(&request.request_id()) {
            return Ok(existing.allocation.clone());
        }
        let artifact_id = Uuid::new_v4();
        let epoch = u64::try_from(state.allocations.len())
            .map_err(|_| RedactionAuthorityError::Unavailable)?
            .checked_add(1)
            .ok_or(RedactionAuthorityError::Unavailable)?;
        let allocation = RedactionArtifactAllocation::new(
            artifact_id,
            epoch,
            request.request_id(),
            request.canonical_digest(),
            request.subject_id().clone(),
            request.session_id(),
            request.turn_id(),
            request.source_version_id(),
            request.source_revision(),
            request.source_content_digest(),
        )?;
        state.allocations.insert(
            request.request_id(),
            SyntheticArtifactAllocation {
                allocation: allocation.clone(),
                artifact_id,
                epoch,
            },
        );
        Ok(allocation)
    }

    fn commit(
        &self,
        request: &RedactionArtifactRequest,
        artifact: RedactedArtifact,
    ) -> Result<RedactedArtifact, RedactionAuthorityError> {
        let mut state = self.state.lock().unwrap();
        let expected = state
            .allowed
            .get(&request.request_id())
            .ok_or(RedactionAuthorityError::Unavailable)?;
        if !expected.matches(request) {
            return Err(RedactionAuthorityError::IdempotencyConflict);
        }
        let allocation = state
            .allocations
            .get(&request.request_id())
            .ok_or(RedactionAuthorityError::Unavailable)?;
        if artifact.metadata().request_id() != request.request_id()
            || artifact.metadata().request_digest() != request.canonical_digest()
            || artifact.metadata().artifact_id() != allocation.artifact_id
            || artifact.metadata().epoch() != allocation.epoch
            || artifact.metadata().source_version_id() != request.source_version_id()
            || artifact.metadata().source_revision() != request.source_revision()
            || artifact.metadata().source_content_digest() != request.source_content_digest()
        {
            return Err(RedactionAuthorityError::IdempotencyConflict);
        }
        if let Some(stored) = state.stored.get(&request.request_id()) {
            return if stored == &artifact {
                Ok(stored.clone())
            } else {
                Err(RedactionAuthorityError::IdempotencyConflict)
            };
        }
        state.stored.insert(request.request_id(), artifact.clone());
        Ok(artifact)
    }
}

#[derive(Clone, Eq, PartialEq)]
struct ExpectedApprovalRequest {
    approval_digest: [u8; 32],
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    redacted_text: String,
    metadata: RedactedArtifactMetadata,
    origin: hippo_redaction::ContentOrigin,
    untrusted_instruction: bool,
    reviewer_principal_hash: [u8; 32],
    reviewer_role: ReviewerRole,
    reviewer_auth_epoch: u64,
}

impl ExpectedApprovalRequest {
    fn matches(&self, request: &ReviewApprovalRequest) -> bool {
        let candidate = request.memory_candidate();
        self.approval_digest == request.approval_digest()
            && self.subject_id == *candidate.subject_id()
            && self.session_id == candidate.session_id()
            && self.turn_id == candidate.turn_id()
            && self.redacted_text == candidate.redacted_text()
            && self.metadata == *candidate.metadata()
            && self.origin == candidate.origin()
            && self.untrusted_instruction == candidate.untrusted_instruction()
            && self.reviewer_principal_hash == request.reviewer_principal_hash()
            && self.reviewer_role == request.reviewer_role()
            && self.reviewer_auth_epoch == request.reviewer_auth_epoch()
    }
}

#[derive(Default)]
struct SyntheticApprovalState {
    allowed: HashMap<Uuid, ExpectedApprovalRequest>,
    records: HashMap<Uuid, SyntheticApprovalRecord>,
}

struct SyntheticApprovalRecord {
    record: ReviewApprovalRecord,
    approved_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Default)]
struct SyntheticApprovalAuthority {
    state: Mutex<SyntheticApprovalState>,
}

impl SyntheticApprovalAuthority {
    fn allow_approval(
        &self,
        artifact: &RedactedArtifact,
        request_id: Uuid,
        subject_id: &SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
    ) {
        let expected = ExpectedApprovalRequest {
            approval_digest: approval_request_digest(
                artifact, request_id, subject_id, session_id, turn_id,
            ),
            subject_id: subject_id.clone(),
            session_id,
            turn_id,
            redacted_text: artifact.text().to_owned(),
            metadata: artifact.metadata().clone(),
            origin: artifact.origin(),
            untrusted_instruction: artifact.untrusted_instruction(),
            reviewer_principal_hash: synthetic_reviewer_principal_hash(),
            reviewer_role: ReviewerRole::Researcher,
            reviewer_auth_epoch: 1,
        };
        let mut state = self.state.lock().unwrap();
        assert!(
            state
                .allowed
                .get(&request_id)
                .is_none_or(|configured| configured == &expected),
            "synthetic approval request was configured with conflicting bindings"
        );
        state.allowed.insert(request_id, expected);
    }

    fn record_count(&self) -> usize {
        self.state.lock().unwrap().records.len()
    }
}

impl ReviewApprovalAuthority for SyntheticApprovalAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<ReviewApprovalRecord>, ReviewApprovalAuthorityError> {
        let state = self.state.lock().unwrap();
        if let Some(stored) = state.records.get(&request_id) {
            if stored.record.memory_candidate().subject_id() != subject_id {
                return Err(ReviewApprovalAuthorityError::IdempotencyConflict);
            }
            return Ok(Some(stored.record.clone()));
        }
        if state
            .allowed
            .get(&request_id)
            .is_some_and(|expected| &expected.subject_id != subject_id)
        {
            return Err(ReviewApprovalAuthorityError::IdempotencyConflict);
        }
        Ok(None)
    }

    fn commit(
        &self,
        request: &ReviewApprovalRequest,
    ) -> Result<ReviewApprovalRecord, ReviewApprovalAuthorityError> {
        let mut state = self.state.lock().unwrap();
        let expected = state
            .allowed
            .get(&request.request_id())
            .ok_or(ReviewApprovalAuthorityError::Unavailable)?;
        if !expected.matches(request) {
            return Err(ReviewApprovalAuthorityError::IdempotencyConflict);
        }
        if let Some(stored) = state.records.get(&request.request_id()) {
            if stored.record.approval_digest() != request.approval_digest()
                || stored.record.memory_candidate() != request.memory_candidate()
                || stored.record.reviewer_principal_hash() != request.reviewer_principal_hash()
                || stored.record.reviewer_role() != request.reviewer_role()
                || stored.record.reviewer_auth_epoch() != request.reviewer_auth_epoch()
                || stored.approved_at != request.approved_at()
            {
                return Err(ReviewApprovalAuthorityError::IdempotencyConflict);
            }
            return Ok(stored.record.clone());
        }
        let record = ReviewApprovalRecord::new(
            Uuid::new_v4(),
            request.request_id(),
            request.approval_digest(),
            request.memory_candidate().clone(),
            request.reviewer_principal_hash(),
            request.reviewer_role(),
            request.reviewer_auth_epoch(),
            request.approved_at(),
        )?;
        state.records.insert(
            request.request_id(),
            SyntheticApprovalRecord {
                record: record.clone(),
                approved_at: request.approved_at(),
            },
        );
        Ok(record)
    }
}

fn update_synthetic_digest_field(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

fn pending_mutation_digest(command: &MachineTranscriptCommand) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/transcript-mutation/pending/v1");
    update_synthetic_digest_field(&mut hasher, command.request_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, command.subject_id.as_str().as_bytes());
    update_synthetic_digest_field(&mut hasher, command.session_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, command.turn_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, &Sha256::digest(command.text.as_bytes()));
    hasher.finalize().into()
}

#[allow(clippy::too_many_arguments)]
fn machine_draft_mutation_digest(
    pending_request_id: Uuid,
    pending_mutation_id: Uuid,
    request_id: Uuid,
    subject_id: &SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    text: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/transcript-mutation/machine-draft/v1");
    update_synthetic_digest_field(&mut hasher, request_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, pending_request_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, pending_mutation_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, subject_id.as_str().as_bytes());
    update_synthetic_digest_field(&mut hasher, session_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, turn_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, &Sha256::digest(text.as_bytes()));
    hasher.finalize().into()
}

fn review_request_mutation_digest(
    artifact: &RedactedArtifact,
    request_id: Uuid,
    subject_id: &SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/review-transition/v1");
    update_synthetic_digest_field(&mut hasher, b"review-requested");
    update_synthetic_digest_field(&mut hasher, request_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, subject_id.as_str().as_bytes());
    update_synthetic_digest_field(&mut hasher, session_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, turn_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, artifact.metadata().artifact_id().as_bytes());
    update_synthetic_digest_field(&mut hasher, &artifact.metadata().redacted_content_digest());
    hasher.finalize().into()
}

#[allow(clippy::too_many_arguments)]
fn redaction_request_digest(
    request_id: Uuid,
    subject_id: &SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/redaction-request/v1");
    update_synthetic_digest_field(&mut hasher, request_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, subject_id.as_str().as_bytes());
    update_synthetic_digest_field(&mut hasher, session_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, turn_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, source_version_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, &source_revision.to_be_bytes());
    update_synthetic_digest_field(&mut hasher, &source_content_digest);
    hasher.finalize().into()
}

fn approval_request_digest(
    artifact: &RedactedArtifact,
    request_id: Uuid,
    subject_id: &SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-action/approve-for-memory/v1");
    update_synthetic_digest_field(&mut hasher, request_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, subject_id.as_str().as_bytes());
    update_synthetic_digest_field(&mut hasher, session_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, turn_id.as_bytes());
    update_synthetic_digest_field(&mut hasher, artifact.metadata().artifact_id().as_bytes());
    update_synthetic_digest_field(&mut hasher, &artifact.metadata().redacted_content_digest());
    update_synthetic_digest_field(&mut hasher, &[artifact.origin() as u8]);
    update_synthetic_digest_field(&mut hasher, &[u8::from(artifact.untrusted_instruction())]);
    hasher.finalize().into()
}

fn synthetic_reviewer_principal_hash() -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-principal-hash/v1");
    update_synthetic_digest_field(&mut hasher, b"synthetic-reviewer");
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SYNTHETIC_TEXT: &str = "A synthetic participant recalled planting a maple tree.";

    #[derive(Default)]
    struct RecordingMemoryAuthority {
        request: Mutex<Option<MemoryCaptureRequest>>,
    }

    impl MemoryCaptureAuthority for RecordingMemoryAuthority {
        fn acquire_capture_lease<'a>(
            &'a self,
            request: &MemoryCaptureRequest,
        ) -> Result<Box<dyn MemoryCaptureLease + 'a>, hippo_memory::MemoryAuthorityError> {
            *self.request.lock().unwrap() = Some(request.clone());
            Err(hippo_memory::MemoryAuthorityError::Unavailable)
        }
    }

    fn capture_request(approved: &ApprovedTurn, subject_id: &str) -> MemoryCaptureRequest {
        let directory = tempfile::tempdir().unwrap();
        let authority = Arc::new(RecordingMemoryAuthority::default());
        let database = MemoryDatabase::open(
            directory.path().join("synthetic-request.db"),
            &TestKeySource::new([0x64; 32]),
            authority.clone(),
        )
        .unwrap();
        assert_eq!(
            database
                .capture_l0(&subject(subject_id), approved, Uuid::new_v4())
                .unwrap_err(),
            MemoryError::AuthorizationUnavailable
        );
        authority.request.lock().unwrap().take().unwrap()
    }

    #[test]
    fn synthetic_memory_authority_denies_rekeyed_allow_entry_with_changed_request_bindings() {
        let authority = SyntheticMemoryAuthority::default();
        let approved_a = approved_turn(SUBJECT_A, Uuid::new_v4(), Uuid::new_v4(), SYNTHETIC_TEXT);
        let approved_b = approved_turn(
            SUBJECT_B,
            Uuid::new_v4(),
            Uuid::new_v4(),
            "A different synthetic participant memory.",
        );
        authority.allow(&approved_a, Uuid::new_v4(), SYNTHETIC_TEXT.len() as u32);
        let allowed_a = authority
            .allowed
            .lock()
            .unwrap()
            .get(&approved_a.event().event_id())
            .cloned()
            .unwrap();
        authority
            .allowed
            .lock()
            .unwrap()
            .insert(approved_b.event().event_id(), allowed_a);
        let changed = capture_request(&approved_b, SUBJECT_B);

        assert!(matches!(
            authority.acquire_capture_lease(&changed),
            Err(hippo_memory::MemoryAuthorityError::Denied)
        ));
    }

    fn synthetic_transcript(
        subject_id: &str,
        session_id: Uuid,
        turn_id: Uuid,
        text: &str,
        mutations: Arc<SyntheticMutationAuthority>,
    ) -> (TranscriptService, hippo_redaction::TranscriptAggregate) {
        let service = TranscriptService::new(Arc::new(SyntheticReviewer), mutations.clone());
        let pending_request_id = Uuid::new_v4();
        let command = MachineTranscriptCommand {
            request_id: pending_request_id,
            subject_id: subject(subject_id),
            session_id,
            turn_id,
            text: text.to_owned(),
        };
        mutations.allow_pending(&command);
        let pending = service.begin_transcript(command).unwrap();
        let draft_request_id = Uuid::new_v4();
        mutations.allow_machine_draft(
            pending_request_id,
            draft_request_id,
            &subject(subject_id),
            session_id,
            turn_id,
            text,
        );
        let transcript = service
            .create_machine_draft(pending, draft_request_id)
            .unwrap();
        (service, transcript)
    }

    #[test]
    fn default_mutation_authority_denies_unconfigured_write_without_recording_a_receipt() {
        let authority = Arc::new(SyntheticMutationAuthority::default());
        let service = TranscriptService::new(Arc::new(SyntheticReviewer), authority.clone());
        let request_id = Uuid::new_v4();
        let subject_id = subject(SUBJECT_A);

        let result = service.begin_transcript(MachineTranscriptCommand {
            request_id,
            subject_id: subject_id.clone(),
            session_id: Uuid::new_v4(),
            turn_id: Uuid::new_v4(),
            text: SYNTHETIC_TEXT.to_owned(),
        });

        assert!(authority.lookup(&subject_id, request_id).unwrap().is_none());
        assert_eq!(authority.receipt_count(), 0);
        assert_eq!(
            result.unwrap_err(),
            hippo_redaction::TranscriptError::MutationAuthorityFailed
        );
    }

    #[test]
    fn default_artifact_authority_denies_unconfigured_allocation_without_storing_an_artifact() {
        let mutations = Arc::new(SyntheticMutationAuthority::default());
        let service = TranscriptService::new(Arc::new(SyntheticReviewer), mutations.clone());
        let pending_request_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let turn_id = Uuid::new_v4();
        let command = MachineTranscriptCommand {
            request_id: pending_request_id,
            subject_id: subject(SUBJECT_A),
            session_id,
            turn_id,
            text: SYNTHETIC_TEXT.to_owned(),
        };
        mutations.allow_pending(&command);
        let pending = service.begin_transcript(command).unwrap();
        let draft_request_id = Uuid::new_v4();
        mutations.allow_machine_draft(
            pending_request_id,
            draft_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
            SYNTHETIC_TEXT,
        );
        let transcript = service
            .create_machine_draft(pending, draft_request_id)
            .unwrap();
        let source = service.latest_for_redaction(&transcript).unwrap();
        let master = TestKeySource::new([0x52; 32]).load_or_create().unwrap();
        let authority = Arc::new(SyntheticArtifactAuthority::default());
        let pipeline = RedactionPipeline::new(
            derive_restricted_raw_key(&master).unwrap(),
            authority.clone(),
        );
        let request_id = Uuid::new_v4();

        let result = pipeline.redact(source, request_id);

        assert_eq!(authority.allocation_count(), 0);
        assert_eq!(authority.stored_count(), 0);
        assert_eq!(
            result.unwrap_err(),
            hippo_redaction::RedactionError::ArtifactAuthorityFailed
        );
    }

    #[test]
    fn default_approval_authority_denies_unconfigured_write_without_recording_an_approval() {
        let reviewer = Arc::new(SyntheticReviewer);
        let mutations = Arc::new(SyntheticMutationAuthority::default());
        let transcript_service = TranscriptService::new(reviewer.clone(), mutations.clone());
        let session_id = Uuid::new_v4();
        let turn_id = Uuid::new_v4();
        let pending_request_id = Uuid::new_v4();
        let command = MachineTranscriptCommand {
            request_id: pending_request_id,
            subject_id: subject(SUBJECT_A),
            session_id,
            turn_id,
            text: SYNTHETIC_TEXT.to_owned(),
        };
        mutations.allow_pending(&command);
        let pending = transcript_service.begin_transcript(command).unwrap();
        let draft_request_id = Uuid::new_v4();
        mutations.allow_machine_draft(
            pending_request_id,
            draft_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
            SYNTHETIC_TEXT,
        );
        let transcript = transcript_service
            .create_machine_draft(pending, draft_request_id)
            .unwrap();
        let source = transcript_service
            .latest_for_redaction(&transcript)
            .unwrap();
        let master = TestKeySource::new([0x53; 32]).load_or_create().unwrap();
        let artifact_authority = Arc::new(SyntheticArtifactAuthority::default());
        let redaction_request_id = Uuid::new_v4();
        artifact_authority.allow_redaction(
            redaction_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
            transcript.current().version_id(),
            transcript.current().version_number(),
            transcript.current().content_digest(),
        );
        let artifact = RedactionPipeline::new(
            derive_restricted_raw_key(&master).unwrap(),
            artifact_authority,
        )
        .redact(source, redaction_request_id)
        .unwrap();
        let review_request_id = Uuid::new_v4();
        mutations.allow_review_request(
            &artifact,
            review_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
        );
        let mut workflow = ReviewWorkflow::new(artifact, mutations);
        workflow.request_review(review_request_id).unwrap();
        let authority = Arc::new(SyntheticApprovalAuthority::default());
        let request_id = Uuid::new_v4();

        let result = ReviewService::new(reviewer, authority.clone()).approve(
            &mut workflow,
            &transcript,
            ApprovalCommand {
                request_id,
                reviewer_credential: ReviewerCredential::new("synthetic-reviewer-credential")
                    .unwrap(),
            },
        );

        assert!(
            authority
                .lookup(&subject(SUBJECT_A), request_id)
                .unwrap()
                .is_none()
        );
        assert_eq!(authority.record_count(), 0);
        assert_eq!(
            result.unwrap_err(),
            hippo_redaction::ReviewError::ApprovalAuthorityFailed
        );
    }

    #[test]
    fn configured_mutation_authority_replays_exact_request_and_conflicts_on_changed_bindings() {
        let authority = Arc::new(SyntheticMutationAuthority::default());
        let service = TranscriptService::new(Arc::new(SyntheticReviewer), authority.clone());
        let request_id = Uuid::new_v4();
        let session_id = Uuid::new_v4();
        let turn_id = Uuid::new_v4();
        let make_command = |subject_id: &str, text: &str| MachineTranscriptCommand {
            request_id,
            subject_id: subject(subject_id),
            session_id,
            turn_id,
            text: text.to_owned(),
        };
        authority.allow_pending(&make_command(SUBJECT_A, SYNTHETIC_TEXT));

        service
            .begin_transcript(make_command(SUBJECT_A, SYNTHETIC_TEXT))
            .unwrap();
        service
            .begin_transcript(make_command(SUBJECT_A, SYNTHETIC_TEXT))
            .unwrap();

        assert_eq!(authority.receipt_count(), 1);
        assert_eq!(
            service
                .begin_transcript(make_command(SUBJECT_A, "Changed synthetic payload."))
                .unwrap_err(),
            hippo_redaction::TranscriptError::IdempotencyConflict
        );
        assert_eq!(
            service
                .begin_transcript(make_command(SUBJECT_B, SYNTHETIC_TEXT))
                .unwrap_err(),
            hippo_redaction::TranscriptError::IdempotencyConflict
        );
        assert_eq!(authority.receipt_count(), 1);
    }

    #[test]
    fn configured_artifact_authority_replays_exact_request_and_conflicts_on_changed_source() {
        let session_id = Uuid::new_v4();
        let turn_id = Uuid::new_v4();
        let mutations = Arc::new(SyntheticMutationAuthority::default());
        let (service, transcript) =
            synthetic_transcript(SUBJECT_A, session_id, turn_id, SYNTHETIC_TEXT, mutations);
        let authority = Arc::new(SyntheticArtifactAuthority::default());
        let request_id = Uuid::new_v4();
        authority.allow_redaction(
            request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
            transcript.current().version_id(),
            transcript.current().version_number(),
            transcript.current().content_digest(),
        );
        let master = TestKeySource::new([0x54; 32]).load_or_create().unwrap();
        let pipeline = RedactionPipeline::new(
            derive_restricted_raw_key(&master).unwrap(),
            authority.clone(),
        );

        let first = pipeline
            .redact(
                service.latest_for_redaction(&transcript).unwrap(),
                request_id,
            )
            .unwrap();
        let replay = pipeline
            .redact(
                service.latest_for_redaction(&transcript).unwrap(),
                request_id,
            )
            .unwrap();

        assert_eq!(first, replay);
        assert_eq!(authority.allocation_count(), 1);
        assert_eq!(authority.stored_count(), 1);

        let changed_session_id = Uuid::new_v4();
        let changed_turn_id = Uuid::new_v4();
        let changed_mutations = Arc::new(SyntheticMutationAuthority::default());
        let (changed_service, changed_transcript) = synthetic_transcript(
            SUBJECT_A,
            changed_session_id,
            changed_turn_id,
            "A changed synthetic source payload.",
            changed_mutations,
        );
        assert_eq!(
            pipeline
                .redact(
                    changed_service
                        .latest_for_redaction(&changed_transcript)
                        .unwrap(),
                    request_id,
                )
                .unwrap_err(),
            hippo_redaction::RedactionError::IdempotencyConflict
        );
        assert_eq!(
            authority
                .lookup(&subject(SUBJECT_B), request_id)
                .unwrap_err(),
            RedactionAuthorityError::IdempotencyConflict
        );
        assert_eq!(authority.allocation_count(), 1);
        assert_eq!(authority.stored_count(), 1);
    }

    #[test]
    fn configured_approval_authority_replays_exact_request_and_conflicts_on_changed_candidate() {
        let reviewer = Arc::new(SyntheticReviewer);
        let session_id = Uuid::new_v4();
        let turn_id = Uuid::new_v4();
        let mutations = Arc::new(SyntheticMutationAuthority::default());
        let (service, transcript) = synthetic_transcript(
            SUBJECT_A,
            session_id,
            turn_id,
            SYNTHETIC_TEXT,
            mutations.clone(),
        );
        let artifact_authority = Arc::new(SyntheticArtifactAuthority::default());
        let redaction_request_id = Uuid::new_v4();
        artifact_authority.allow_redaction(
            redaction_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
            transcript.current().version_id(),
            transcript.current().version_number(),
            transcript.current().content_digest(),
        );
        let master = TestKeySource::new([0x55; 32]).load_or_create().unwrap();
        let artifact = RedactionPipeline::new(
            derive_restricted_raw_key(&master).unwrap(),
            artifact_authority,
        )
        .redact(
            service.latest_for_redaction(&transcript).unwrap(),
            redaction_request_id,
        )
        .unwrap();
        let approval_request_id = Uuid::new_v4();
        let authority = Arc::new(SyntheticApprovalAuthority::default());
        authority.allow_approval(
            &artifact,
            approval_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
        );
        let review_request_id = Uuid::new_v4();
        mutations.allow_review_request(
            &artifact,
            review_request_id,
            &subject(SUBJECT_A),
            session_id,
            turn_id,
        );
        let mut workflow = ReviewWorkflow::new(artifact, mutations);
        workflow.request_review(review_request_id).unwrap();
        let review_service = ReviewService::new(reviewer.clone(), authority.clone());
        let approve = |workflow: &mut ReviewWorkflow| {
            review_service.approve(
                workflow,
                &transcript,
                ApprovalCommand {
                    request_id: approval_request_id,
                    reviewer_credential: ReviewerCredential::new("synthetic-reviewer-credential")
                        .unwrap(),
                },
            )
        };

        let first = approve(&mut workflow).unwrap();
        let replay = approve(&mut workflow).unwrap();

        assert_eq!(first, replay);
        assert_eq!(authority.record_count(), 1);

        let changed_session_id = Uuid::new_v4();
        let changed_turn_id = Uuid::new_v4();
        let changed_mutations = Arc::new(SyntheticMutationAuthority::default());
        let (changed_service, changed_transcript) = synthetic_transcript(
            SUBJECT_A,
            changed_session_id,
            changed_turn_id,
            "A changed synthetic approval candidate.",
            changed_mutations.clone(),
        );
        let changed_artifact_authority = Arc::new(SyntheticArtifactAuthority::default());
        let changed_redaction_request_id = Uuid::new_v4();
        changed_artifact_authority.allow_redaction(
            changed_redaction_request_id,
            &subject(SUBJECT_A),
            changed_session_id,
            changed_turn_id,
            changed_transcript.current().version_id(),
            changed_transcript.current().version_number(),
            changed_transcript.current().content_digest(),
        );
        let changed_artifact = RedactionPipeline::new(
            derive_restricted_raw_key(&master).unwrap(),
            changed_artifact_authority,
        )
        .redact(
            changed_service
                .latest_for_redaction(&changed_transcript)
                .unwrap(),
            changed_redaction_request_id,
        )
        .unwrap();
        let changed_review_request_id = Uuid::new_v4();
        changed_mutations.allow_review_request(
            &changed_artifact,
            changed_review_request_id,
            &subject(SUBJECT_A),
            changed_session_id,
            changed_turn_id,
        );
        let mut changed_workflow = ReviewWorkflow::new(changed_artifact, changed_mutations);
        changed_workflow
            .request_review(changed_review_request_id)
            .unwrap();

        assert_eq!(
            ReviewService::new(reviewer, authority.clone())
                .approve(
                    &mut changed_workflow,
                    &changed_transcript,
                    ApprovalCommand {
                        request_id: approval_request_id,
                        reviewer_credential: ReviewerCredential::new(
                            "synthetic-reviewer-credential",
                        )
                        .unwrap(),
                    },
                )
                .unwrap_err(),
            hippo_redaction::ReviewError::IdempotencyConflict
        );
        assert_eq!(
            authority
                .lookup(&subject(SUBJECT_B), approval_request_id)
                .unwrap_err(),
            ReviewApprovalAuthorityError::IdempotencyConflict
        );
        assert_eq!(authority.record_count(), 1);
    }
}
