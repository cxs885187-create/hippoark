mod support;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::time::Duration;

use chrono::Utc;
use hippo_memory::{
    AuthorizationScope, EmbeddingProvider, EmbeddingProviderError, L1AtomInput, L1AtomRecord,
    L1AtomType, MemoryDatabase, MemoryEmbeddingRequest, MemoryError, MemorySearchGrant,
    RecallReason, ReviewStatus, SearchPurpose, SearchRequest, SearchTask, SemanticStatus,
    Sensitivity,
};
use hippo_secrets::TestKeySource;
use uuid::Uuid;

struct WriteProbeEmbeddingProvider {
    path: Mutex<Option<PathBuf>>,
    document_barrier: Barrier,
    document_calls: AtomicUsize,
}

impl WriteProbeEmbeddingProvider {
    fn new() -> Self {
        Self {
            path: Mutex::new(None),
            document_barrier: Barrier::new(2),
            document_calls: AtomicUsize::new(0),
        }
    }

    fn bind(&self, path: &Path) {
        *self.path.lock().unwrap() = Some(path.to_owned());
    }
}

impl EmbeddingProvider for WriteProbeEmbeddingProvider {
    fn model_id(&self) -> &str {
        "synthetic-write-probe-v1"
    }

    fn dimension(&self) -> usize {
        2
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        Ok(vec![1.0, 0.0])
    }

    fn embed_document(&self, _content: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        self.document_calls.fetch_add(1, Ordering::SeqCst);
        let path = self
            .path
            .lock()
            .unwrap()
            .clone()
            .expect("synthetic provider path must be bound before indexing");
        let mut connection = support::open_raw_memory_connection(&path);
        connection
            .busy_timeout(Duration::from_millis(100))
            .map_err(|_| EmbeddingProviderError::Failed)?;
        let transaction = connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(|_| EmbeddingProviderError::Failed)?;
        transaction
            .rollback()
            .map_err(|_| EmbeddingProviderError::Failed)?;
        self.document_barrier.wait();
        Ok(vec![1.0, 0.0])
    }
}

struct RevocationProbeEmbeddingProvider {
    document_started: mpsc::Sender<()>,
    resume: Mutex<Option<mpsc::Receiver<()>>>,
    document_calls: AtomicUsize,
}

impl RevocationProbeEmbeddingProvider {
    fn new(document_started: mpsc::Sender<()>, resume: mpsc::Receiver<()>) -> Self {
        Self {
            document_started,
            resume: Mutex::new(Some(resume)),
            document_calls: AtomicUsize::new(0),
        }
    }
}

impl EmbeddingProvider for RevocationProbeEmbeddingProvider {
    fn model_id(&self) -> &str {
        "synthetic-revocation-probe-v1"
    }

    fn dimension(&self) -> usize {
        2
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        Ok(vec![1.0, 0.0])
    }

    fn embed_document(&self, _content: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        self.document_calls.fetch_add(1, Ordering::SeqCst);
        self.document_started
            .send(())
            .expect("indexing test receiver must remain available");
        self.resume
            .lock()
            .unwrap()
            .take()
            .expect("provider is expected to embed one document")
            .recv()
            .expect("indexing test must resume the provider call");
        Ok(vec![1.0, 0.0])
    }
}

struct SyntheticEmbeddingProvider {
    model_id: &'static str,
    dimension: usize,
    query_result: Result<Vec<f32>, EmbeddingProviderError>,
    document_result: Result<Vec<f32>, EmbeddingProviderError>,
    query_calls: AtomicUsize,
    document_calls: AtomicUsize,
}

impl SyntheticEmbeddingProvider {
    fn ready(model_id: &'static str, values: Vec<f32>) -> Self {
        Self {
            model_id,
            dimension: values.len(),
            query_result: Ok(values.clone()),
            document_result: Ok(values),
            query_calls: AtomicUsize::new(0),
            document_calls: AtomicUsize::new(0),
        }
    }

    /// Models a provider implementation that previously self-attested as
    /// local-only; that assertion no longer crosses the provider trait boundary.
    fn local_ready(model_id: &'static str, values: Vec<f32>) -> Self {
        Self::ready(model_id, values)
    }

    fn failing(model_id: &'static str, dimension: usize) -> Self {
        Self {
            model_id,
            dimension,
            query_result: Err(EmbeddingProviderError::Failed),
            document_result: Ok(vec![1.0; dimension]),
            query_calls: AtomicUsize::new(0),
            document_calls: AtomicUsize::new(0),
        }
    }

    fn unavailable_for_documents(model_id: &'static str, dimension: usize) -> Self {
        Self {
            model_id,
            dimension,
            query_result: Ok(vec![1.0; dimension]),
            document_result: Err(EmbeddingProviderError::Unavailable),
            query_calls: AtomicUsize::new(0),
            document_calls: AtomicUsize::new(0),
        }
    }
}

impl EmbeddingProvider for SyntheticEmbeddingProvider {
    fn model_id(&self) -> &str {
        self.model_id
    }

    fn dimension(&self) -> usize {
        self.dimension
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        self.query_calls.fetch_add(1, Ordering::SeqCst);
        self.query_result.clone()
    }

    fn embed_document(&self, _content: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        self.document_calls.fetch_add(1, Ordering::SeqCst);
        self.document_result.clone()
    }
}

struct SelectiveEmbeddingProvider {
    model_id: &'static str,
    target_content: Mutex<Option<String>>,
    query_calls: AtomicUsize,
    document_calls: AtomicUsize,
}

impl SelectiveEmbeddingProvider {
    fn new(model_id: &'static str) -> Self {
        Self {
            model_id,
            target_content: Mutex::new(None),
            query_calls: AtomicUsize::new(0),
            document_calls: AtomicUsize::new(0),
        }
    }

    fn set_target(&self, content: impl Into<String>) {
        *self.target_content.lock().unwrap() = Some(content.into());
    }
}

impl EmbeddingProvider for SelectiveEmbeddingProvider {
    fn model_id(&self) -> &str {
        self.model_id
    }

    fn dimension(&self) -> usize {
        2
    }

    fn embed_query(&self, _query: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        self.query_calls.fetch_add(1, Ordering::SeqCst);
        Ok(vec![1.0, 0.0])
    }

    fn embed_document(&self, content: &str) -> Result<Vec<f32>, EmbeddingProviderError> {
        self.document_calls.fetch_add(1, Ordering::SeqCst);
        let is_target = self
            .target_content
            .lock()
            .unwrap()
            .as_ref()
            .is_some_and(|target| target == content);
        if is_target {
            Ok(vec![1.0, 0.0])
        } else {
            Ok(vec![0.0, 1.0])
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn seed_atom(
    memory: &support::TestMemory,
    subject_id: &str,
    content: &str,
    scope: AuthorizationScope,
    sensitivity: Sensitivity,
    review_status: ReviewStatus,
    expires_at: Option<chrono::DateTime<Utc>>,
) -> L1AtomRecord {
    let session_id = Uuid::new_v4();
    let turn_id = Uuid::new_v4();
    let segment_id = Uuid::new_v4();
    let approved = support::approved_turn(subject_id, session_id, turn_id, content);
    memory
        .authority()
        .allow(&approved, segment_id, u32::try_from(content.len()).unwrap());
    let l0 = memory
        .database()
        .capture_l0(&support::subject(subject_id), &approved, Uuid::new_v4())
        .unwrap();
    let input = L1AtomInput::new(
        L1AtomType::EpisodicEvent,
        content.to_owned(),
        0.9,
        0.8,
        sensitivity,
        scope,
        review_status,
        None,
        Uuid::new_v4(),
        support::source_span(segment_id, 0, u32::try_from(content.len()).unwrap()),
    );
    let input = match expires_at {
        Some(expires_at) => input.with_expiration(expires_at),
        None => input,
    };
    memory
        .database()
        .capture_l1(
            &support::subject(subject_id),
            l0.l0_id(),
            Uuid::new_v4(),
            input,
        )
        .unwrap()
}

fn rebuild_all(
    memory: &support::TestMemory,
    provider: &SyntheticEmbeddingProvider,
    atoms: &[(&str, Uuid)],
) {
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    for (subject_id, atom_id) in atoms {
        let request = MemoryEmbeddingRequest::index_atom(
            Uuid::new_v4(),
            support::subject(subject_id),
            *atom_id,
            provider.model_id(),
            provider.dimension(),
        )
        .unwrap();
        memory.embedding_authority().allow(&request);
        memory.database().index_atom_embedding(&request).unwrap();
    }
    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&complete);
    memory
        .database()
        .complete_embedding_rebuild(&complete)
        .unwrap();
}

fn rebuild_all_selective(
    memory: &support::TestMemory,
    provider: &SelectiveEmbeddingProvider,
    atoms: &[(&str, Uuid)],
) {
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    for (subject_id, atom_id) in atoms {
        let request = MemoryEmbeddingRequest::index_atom(
            Uuid::new_v4(),
            support::subject(subject_id),
            *atom_id,
            provider.model_id(),
            provider.dimension(),
        )
        .unwrap();
        memory.embedding_authority().allow(&request);
        memory.database().index_atom_embedding(&request).unwrap();
    }
    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&complete);
    memory
        .database()
        .complete_embedding_rebuild(&complete)
        .unwrap();
}

fn install_ready_embeddings(
    memory: &support::TestMemory,
    model_id: &str,
    vectors: &[(Uuid, [f32; 2])],
) {
    let connection = support::open_raw_memory_connection(memory.path());
    let created_at = Utc::now().to_rfc3339();
    connection
        .execute(
            "INSERT INTO memory_embedding_metadata(
                singleton_id, model_id, dimension, generation, status, updated_at
             ) VALUES (1, ?1, 2, 1, 'ready', ?2)
             ON CONFLICT(singleton_id) DO UPDATE SET model_id = excluded.model_id,
                 dimension = excluded.dimension, generation = excluded.generation,
                 status = excluded.status, updated_at = excluded.updated_at",
            rusqlite::params![model_id, created_at],
        )
        .unwrap();
    for (atom_id, values) in vectors {
        connection
            .execute(
                "INSERT INTO memory_embeddings(
                    embedding_id, subject_id, atom_id, model_id, vector,
                    request_id, payload_sha256, created_at, dimension, generation
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 2, 1)",
                rusqlite::params![
                    Uuid::new_v4().to_string(),
                    support::SUBJECT_A,
                    atom_id.to_string(),
                    model_id,
                    vector_blob(*values),
                    Uuid::new_v4().to_string(),
                    "f".repeat(64),
                    created_at,
                ],
            )
            .unwrap();
    }
}

fn vector_blob(values: [f32; 2]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn local_request(memory: &support::TestMemory, subject_id: &str, query: &str) -> SearchRequest {
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(subject_id),
        query,
        SearchPurpose::LocalAgent,
        SearchTask::LifeReview,
        10,
        Utc::now(),
    )
    .unwrap();
    memory.retrieval_authority().allow(
        &request,
        [AuthorizationScope::LocalAgentUse],
        Sensitivity::Standard,
    );
    request
}

#[test]
fn search_policy_cannot_be_empty() {
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        "synthetic empty grant query",
        SearchPurpose::LocalAgent,
        SearchTask::LifeReview,
        5,
        Utc::now(),
    )
    .unwrap();
    assert!(MemorySearchGrant::new(&request, [], Sensitivity::Standard).is_err());
}

#[test]
fn family_grant_cannot_self_add_local_or_research_scope() {
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        "synthetic family boundary query",
        SearchPurpose::Family,
        SearchTask::FamilyStory,
        5,
        Utc::now(),
    )
    .unwrap();
    assert!(
        MemorySearchGrant::new(
            &request,
            [
                AuthorizationScope::FamilyAuthorized,
                AuthorizationScope::LocalAgentUse,
            ],
            Sensitivity::Standard,
        )
        .is_err()
    );
    assert!(
        MemorySearchGrant::new(
            &request,
            [AuthorizationScope::ResearchAuthorized],
            Sensitivity::Standard,
        )
        .is_err()
    );
}

#[test]
fn retrieval_is_default_deny_when_composition_root_installs_no_authority() {
    let directory = tempfile::tempdir().unwrap();
    let database = MemoryDatabase::open(
        directory.path().join("memory.db"),
        &TestKeySource::new(support::TEST_MASTER_KEY),
        std::sync::Arc::new(support::SyntheticMemoryAuthority::default()),
    )
    .unwrap();
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        "synthetic default deny query",
        SearchPurpose::LocalAgent,
        SearchTask::ConversationSupport,
        5,
        Utc::now(),
    )
    .unwrap();
    assert_eq!(
        database.search(&request).unwrap_err(),
        MemoryError::RetrievalAuthorizationUnavailable
    );
}

#[test]
fn search_without_embedding_provider_reports_fts_only_fallback() {
    let memory = support::TestMemory::new();
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        "synthetic fts fallback query",
        SearchPurpose::LocalAgent,
        SearchTask::ConversationSupport,
        5,
        Utc::now(),
    )
    .unwrap();
    memory.retrieval_authority().allow(
        &request,
        [AuthorizationScope::LocalAgentUse],
        Sensitivity::Standard,
    );
    let response = memory.database().search(&request).unwrap();
    assert!(response.hits().is_empty());
    assert_eq!(response.semantic_status(), SemanticStatus::Unavailable);
}

#[test]
fn semantic_search_is_subject_scoped_and_returns_explainable_scores() {
    let provider = Arc::new(SyntheticEmbeddingProvider::local_ready(
        "synthetic-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let target = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic semantic target without keyword overlap",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let other_subject = support::seed_approved_atom(
        &memory,
        support::SUBJECT_B,
        "synthetic semantic cross subject attack",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let atoms = [
        (support::SUBJECT_A, target.atom_id()),
        (support::SUBJECT_B, other_subject.atom_id()),
    ];
    rebuild_all(&memory, &provider, &atoms);
    let request = local_request(&memory, support::SUBJECT_A, "unrelated query tokens");

    let response = memory.database().search(&request).unwrap();

    assert_eq!(response.semantic_status(), SemanticStatus::Available);
    assert_eq!(response.hits().len(), 1);
    let hit = &response.hits()[0];
    assert_eq!(hit.atom_id(), target.atom_id());
    assert_eq!(hit.subject_id(), &support::subject(support::SUBJECT_A));
    assert_eq!(hit.recall_reasons(), &[RecallReason::Semantic]);
    let request_debug = format!("{request:?}");
    assert!(!request_debug.contains(support::SUBJECT_A));
    assert!(!request_debug.contains(&request.request_id().to_string()));
    assert!(!request_debug.contains("unrelated query tokens"));
    let hit_debug = format!("{hit:?}");
    assert!(!hit_debug.contains(&hit.atom_id().to_string()));
    assert!(!hit_debug.contains(&hit.l0_id().to_string()));
    assert!(!hit_debug.contains(hit.content()));
    let provenance_debug = format!("{:?}", hit.provenance());
    assert!(!provenance_debug.contains(&hit.provenance().accepted_event_id().to_string()));
    assert!(!provenance_debug.contains(&hit.provenance().source_segment_id().to_string()));
    let scores = hit.scores();
    for component in [
        scores.keyword(),
        scores.semantic(),
        scores.task(),
        scores.importance(),
        scores.evidence(),
        scores.recency(),
        scores.conflict(),
        scores.sensitivity(),
        hit.total_score(),
    ] {
        assert!(component.is_finite());
    }
    assert_eq!(provider.query_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn provider_failure_falls_back_to_subject_scoped_fts() {
    let ready = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(ready.clone());
    let content = "synthetic keyword fallback marker";
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    rebuild_all(&memory, &ready, &[(support::SUBJECT_A, atom.atom_id())]);
    let failing = Arc::new(SyntheticEmbeddingProvider::failing("synthetic-local-v1", 2));
    let database = memory
        .reopen_with_embedding_provider(failing.clone())
        .unwrap();
    let response = database
        .search(&local_request(&memory, support::SUBJECT_A, content))
        .unwrap();
    assert_eq!(response.semantic_status(), SemanticStatus::Unavailable);
    assert_eq!(response.hits().len(), 1);
    assert_eq!(response.hits()[0].atom_id(), atom.atom_id());
}

#[test]
fn embedding_indexing_preserves_provider_unavailable_error() {
    let provider = Arc::new(SyntheticEmbeddingProvider::unavailable_for_documents(
        "synthetic-unavailable-v1",
        2,
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic unavailable embedding marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    let index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        atom.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&index);

    assert_eq!(
        memory.database().index_atom_embedding(&index).unwrap_err(),
        MemoryError::EmbeddingProviderUnavailable
    );
}

#[test]
fn ready_semantic_index_reports_unavailable_when_provider_cannot_embed_empty_visible_corpus() {
    let provider = Arc::new(SyntheticEmbeddingProvider::failing(
        "synthetic-empty-unavailable-v1",
        2,
    ));
    let memory = support::TestMemory::new_with_trusted_local_embedding_provider(provider.clone());
    rebuild_all(&memory, &provider, &[]);

    let response = memory
        .database()
        .search(&local_request(
            &memory,
            support::SUBJECT_A,
            "synthetic empty semantic query",
        ))
        .unwrap();

    assert_eq!(response.semantic_status(), SemanticStatus::Unavailable);
    assert_eq!(provider.query_calls.load(Ordering::SeqCst), 1);
}

#[test]
fn embedding_indexing_filters_ineligible_atoms_before_provider_payloads() {
    let provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-index-eligibility-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let allowed = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic embedding eligible marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    let family_only = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic family-only embedding blocker",
        AuthorizationScope::FamilyAuthorized,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    let sensitive = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic sensitive embedding blocker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Sensitive,
        ReviewStatus::Approved,
        None,
    );
    let pending = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic pending embedding blocker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::PendingReview,
        None,
    );
    let rejected = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic rejected embedding blocker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Rejected,
        None,
    );
    let expired = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic expired embedding blocker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        Some(Utc::now() - chrono::Duration::minutes(1)),
    );
    let tombstoned = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic tombstoned embedding blocker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    {
        let connection = support::open_raw_memory_connection(memory.path());
        connection
            .execute(
                "INSERT INTO memory_tombstones(
                    tombstone_id, subject_id, target_kind, target_id, reason_code,
                    request_id, payload_sha256, created_at
                 ) VALUES (?1, ?2, 'source_segment', ?3, 'synthetic_retracted', ?4, ?5, ?6)",
                rusqlite::params![
                    Uuid::new_v4().to_string(),
                    support::SUBJECT_A,
                    tombstoned.source_segment_id().to_string(),
                    Uuid::new_v4().to_string(),
                    "e".repeat(64),
                    Utc::now().to_rfc3339(),
                ],
            )
            .unwrap();
    }

    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    let allowed_request = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        allowed.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&allowed_request);
    memory
        .database()
        .index_atom_embedding(&allowed_request)
        .unwrap();
    assert_eq!(provider.document_calls.load(Ordering::SeqCst), 1);

    for atom in [
        family_only,
        sensitive,
        pending,
        rejected,
        expired,
        tombstoned,
    ] {
        let request = MemoryEmbeddingRequest::index_atom(
            Uuid::new_v4(),
            support::subject(support::SUBJECT_A),
            atom.atom_id(),
            provider.model_id(),
            provider.dimension(),
        )
        .unwrap();
        memory.embedding_authority().allow(&request);
        assert_eq!(
            memory
                .database()
                .index_atom_embedding(&request)
                .unwrap_err(),
            MemoryError::EmbeddingAtomIneligible
        );
    }
    assert_eq!(provider.document_calls.load(Ordering::SeqCst), 1);

    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&complete);
    memory
        .database()
        .complete_embedding_rebuild(&complete)
        .unwrap();
}

#[test]
fn provider_self_report_cannot_grant_restricted_embedding_export() {
    let provider = Arc::new(SyntheticEmbeddingProvider::local_ready(
        "synthetic-self-attested-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let family_only = seed_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic self-attested family export blocker",
        AuthorizationScope::FamilyAuthorized,
        Sensitivity::Standard,
        ReviewStatus::Approved,
        None,
    );
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    let request = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        family_only.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&request);

    assert_eq!(
        memory
            .database()
            .index_atom_embedding(&request)
            .unwrap_err(),
        MemoryError::EmbeddingAtomIneligible
    );
    assert_eq!(provider.document_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn model_change_invalidates_old_generation_without_mixing_vectors() {
    let first_provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(first_provider.clone());
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic generation marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    rebuild_all(
        &memory,
        &first_provider,
        &[(support::SUBJECT_A, atom.atom_id())],
    );
    let changed = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-local-v2",
        vec![1.0, 0.0],
    ));
    let changed_database = memory
        .reopen_with_embedding_provider(changed.clone())
        .unwrap();
    let response = changed_database
        .search(&local_request(
            &memory,
            support::SUBJECT_A,
            "no keyword overlap",
        ))
        .unwrap();
    assert_eq!(response.semantic_status(), SemanticStatus::RebuildRequired);
    assert!(response.hits().is_empty());
    assert_eq!(changed.query_calls.load(Ordering::SeqCst), 0);

    let connection = support::open_raw_memory_connection(memory.path());
    assert_eq!(
        connection
            .query_row("SELECT COUNT(*) FROM memory_embeddings", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT model_id, dimension, generation, status
                 FROM memory_embedding_metadata WHERE singleton_id = 1",
                [],
                |row| Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, String>(3)?
                )),
            )
            .unwrap(),
        ("synthetic-local-v1".to_owned(), 2, 1, "ready".to_owned())
    );

    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), changed.model_id(), changed.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    changed_database.begin_embedding_rebuild(&begin).unwrap();
    let index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        atom.atom_id(),
        changed.model_id(),
        changed.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&index);
    changed_database.index_atom_embedding(&index).unwrap();
    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), changed.model_id(), changed.dimension())
            .unwrap();
    memory.embedding_authority().allow(&complete);
    changed_database
        .complete_embedding_rebuild(&complete)
        .unwrap();

    let connection = support::open_raw_memory_connection(memory.path());
    assert_eq!(
        connection
            .query_row(
                "SELECT model_id, generation, status FROM memory_embedding_metadata",
                [],
                |row| Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?
                )),
            )
            .unwrap(),
        ("synthetic-local-v2".to_owned(), 2, "ready".to_owned())
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM memory_embeddings WHERE model_id = 'synthetic-local-v2' AND generation = 2",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        1
    );
}

#[test]
fn semantic_scoring_considers_candidates_after_the_first_200_atom_ids() {
    let provider = Arc::new(SelectiveEmbeddingProvider::new(
        "synthetic-semantic-window-v1",
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let mut atoms = Vec::new();
    let seed_connection = support::open_raw_memory_connection(memory.path());
    for index in 0..205 {
        let content = format!("synthetic semantic window doc {index:03}");
        let atom = support::insert_raw_atom_with_connection(
            &seed_connection,
            support::SUBJECT_A,
            &content,
            AuthorizationScope::LocalAgentUse,
            Sensitivity::Standard,
            ReviewStatus::Approved,
            None,
        );
        atoms.push((content, atom.atom_id()));
    }
    drop(seed_connection);
    let connection = support::open_raw_memory_connection(memory.path());
    let target = connection
        .prepare(
            "SELECT atom_id, content FROM memory_l1_atoms
             WHERE subject_id = ?1 ORDER BY atom_id LIMIT 1 OFFSET 202",
        )
        .unwrap()
        .query_row([support::SUBJECT_A], |row| {
            Ok((
                Uuid::parse_str(&row.get::<_, String>(0)?).unwrap(),
                row.get::<_, String>(1)?,
            ))
        })
        .unwrap();
    drop(connection);
    provider.set_target(target.1.clone());
    let vectors = atoms
        .iter()
        .map(|(content, atom_id)| {
            if content == &target.1 {
                (*atom_id, [1.0, 0.0])
            } else {
                (*atom_id, [0.0, 1.0])
            }
        })
        .collect::<Vec<_>>();
    install_ready_embeddings(&memory, provider.model_id(), &vectors);
    let request = local_request(&memory, support::SUBJECT_A, "zzsemanticquerytoken");

    let response = memory.database().search(&request).unwrap();

    assert_eq!(response.semantic_status(), SemanticStatus::Available);
    assert_eq!(
        response.hits().first().map(|hit| hit.atom_id()),
        Some(target.0)
    );
    assert_eq!(
        response.hits()[0].recall_reasons(),
        &[RecallReason::Semantic]
    );
}

#[test]
fn ready_semantic_index_reports_rebuild_required_after_new_eligible_atom() {
    let provider = Arc::new(SelectiveEmbeddingProvider::new("synthetic-stale-index-v1"));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let old = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic stale index old atom",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    rebuild_all_selective(&memory, &provider, &[(support::SUBJECT_A, old.atom_id())]);
    let query_calls_before = provider.query_calls.load(Ordering::SeqCst);
    let new_atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic stale index new target",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    provider.set_target("synthetic stale index new target");

    let response = memory
        .database()
        .search(&local_request(
            &memory,
            support::SUBJECT_A,
            "zzsemanticquerytoken",
        ))
        .unwrap();

    assert_eq!(new_atom.subject_id(), &support::subject(support::SUBJECT_A));
    assert_eq!(response.semantic_status(), SemanticStatus::RebuildRequired);
    assert!(response.hits().is_empty());
    assert_eq!(
        provider.query_calls.load(Ordering::SeqCst),
        query_calls_before
    );
}

#[test]
fn external_provider_does_not_require_embeddings_for_unexportable_visible_atoms() {
    let provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-external-visible-filter-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let indexable = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic external indexable anchor",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let family_visible = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic family visible keyword marker",
        AuthorizationScope::FamilyAuthorized,
        Sensitivity::Standard,
    );
    rebuild_all(
        &memory,
        &provider,
        &[(support::SUBJECT_A, indexable.atom_id())],
    );
    assert_eq!(provider.document_calls.load(Ordering::SeqCst), 1);
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        "family visible keyword marker",
        SearchPurpose::Family,
        SearchTask::FamilyStory,
        5,
        Utc::now(),
    )
    .unwrap();
    memory.retrieval_authority().allow(
        &request,
        [AuthorizationScope::FamilyAuthorized],
        Sensitivity::Standard,
    );

    let response = memory.database().search(&request).unwrap();

    assert_eq!(response.semantic_status(), SemanticStatus::Available);
    assert_eq!(
        response.hits().first().map(|hit| hit.atom_id()),
        Some(family_visible.atom_id())
    );
    assert_eq!(
        response.hits()[0].recall_reasons(),
        &[RecallReason::Keyword]
    );
    assert_eq!(provider.query_calls.load(Ordering::SeqCst), 0);
}

#[test]
fn different_provider_supersedes_an_interrupted_rebuild_with_a_new_generation() {
    let first_provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-interrupted-a-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(first_provider.clone());
    let first_atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic interrupted rebuild first atom",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let second_atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic interrupted rebuild second atom",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let first_begin = MemoryEmbeddingRequest::begin(
        Uuid::new_v4(),
        first_provider.model_id(),
        first_provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&first_begin);
    let first_state = memory
        .database()
        .begin_embedding_rebuild(&first_begin)
        .unwrap();
    assert_eq!(first_state.generation(), 1);
    let first_index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        first_atom.atom_id(),
        first_provider.model_id(),
        first_provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&first_index);
    memory
        .database()
        .index_atom_embedding(&first_index)
        .unwrap();

    let second_provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-interrupted-b-v2",
        vec![0.0, 1.0],
    ));
    let second_database = memory
        .reopen_with_embedding_provider(second_provider.clone())
        .unwrap();
    let read_only_response = second_database
        .search(&local_request(
            &memory,
            support::SUBJECT_A,
            "zz-semantic-read-only-probe",
        ))
        .unwrap();
    assert_eq!(
        read_only_response.semantic_status(),
        SemanticStatus::RebuildRequired
    );
    assert_eq!(second_provider.query_calls.load(Ordering::SeqCst), 0);
    {
        let connection = support::open_raw_memory_connection(memory.path());
        assert_eq!(
            connection
                .query_row(
                    "SELECT model_id, generation, status,
                            (SELECT COUNT(*) FROM memory_embeddings)
                     FROM memory_embedding_metadata WHERE singleton_id = 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap(),
            (
                "synthetic-interrupted-a-v1".to_owned(),
                1,
                "rebuild_required".to_owned(),
                1,
            )
        );
    }

    let second_begin = MemoryEmbeddingRequest::begin(
        Uuid::new_v4(),
        second_provider.model_id(),
        second_provider.dimension(),
    )
    .unwrap();
    assert_eq!(
        second_database
            .begin_embedding_rebuild(&second_begin)
            .unwrap_err(),
        MemoryError::EmbeddingAuthorizationUnavailable
    );
    memory.embedding_authority().allow(&second_begin);
    let second_state = second_database
        .begin_embedding_rebuild(&second_begin)
        .unwrap();
    assert_eq!(second_state.generation(), 2);
    assert!(!second_state.is_ready());
    {
        let connection = support::open_raw_memory_connection(memory.path());
        assert_eq!(
            connection
                .query_row(
                    "SELECT model_id, generation, status,
                            (SELECT COUNT(*) FROM memory_embeddings)
                     FROM memory_embedding_metadata WHERE singleton_id = 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                        ))
                    },
                )
                .unwrap(),
            (
                "synthetic-interrupted-b-v2".to_owned(),
                2,
                "rebuild_required".to_owned(),
                0,
            )
        );
    }

    for atom_id in [first_atom.atom_id(), second_atom.atom_id()] {
        let index = MemoryEmbeddingRequest::index_atom(
            Uuid::new_v4(),
            support::subject(support::SUBJECT_A),
            atom_id,
            second_provider.model_id(),
            second_provider.dimension(),
        )
        .unwrap();
        memory.embedding_authority().allow(&index);
        let record = second_database.index_atom_embedding(&index).unwrap();
        assert_eq!(record.model_id(), second_provider.model_id());
        assert_eq!(record.generation(), 2);
    }
    let second_complete = MemoryEmbeddingRequest::complete(
        Uuid::new_v4(),
        second_provider.model_id(),
        second_provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&second_complete);
    let ready = second_database
        .complete_embedding_rebuild(&second_complete)
        .unwrap();
    assert_eq!(ready.generation(), 2);
    assert!(ready.is_ready());

    let response = second_database
        .search(&local_request(
            &memory,
            support::SUBJECT_A,
            "zz-semantic-new-generation-probe",
        ))
        .unwrap();
    assert_eq!(response.semantic_status(), SemanticStatus::Available);
    assert_eq!(response.hits().len(), 2);
    assert!(
        response
            .hits()
            .iter()
            .any(|hit| hit.atom_id() == first_atom.atom_id())
    );
    assert!(
        response
            .hits()
            .iter()
            .any(|hit| hit.atom_id() == second_atom.atom_id())
    );
    let connection = support::open_raw_memory_connection(memory.path());
    assert_eq!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM memory_embeddings
                 WHERE model_id <> 'synthetic-interrupted-b-v2' OR generation <> 2",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        0
    );
}

#[test]
fn same_provider_begin_does_not_supersede_a_recoverable_rebuild() {
    let provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-recoverable-v1",
        vec![0.5, 0.5],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let first_atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic recoverable first atom",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let second_atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic recoverable second atom",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let first_begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&first_begin);
    let initial_state = memory
        .database()
        .begin_embedding_rebuild(&first_begin)
        .unwrap();
    let first_index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        first_atom.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&first_index);
    memory
        .database()
        .index_atom_embedding(&first_index)
        .unwrap();

    let competing_begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&competing_begin);
    assert_eq!(
        memory
            .database()
            .begin_embedding_rebuild(&competing_begin)
            .unwrap_err(),
        MemoryError::EmbeddingRebuildInProgress
    );
    assert_eq!(
        memory
            .database()
            .begin_embedding_rebuild(&first_begin)
            .unwrap(),
        initial_state
    );
    {
        let connection = support::open_raw_memory_connection(memory.path());
        assert_eq!(
            connection
                .query_row(
                    "SELECT model_id, generation, status,
                            (SELECT COUNT(*) FROM memory_embeddings),
                            (SELECT COUNT(*) FROM memory_embedding_transitions WHERE action = 'begin')
                     FROM memory_embedding_metadata WHERE singleton_id = 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, String>(2)?,
                            row.get::<_, i64>(3)?,
                            row.get::<_, i64>(4)?,
                        ))
                    },
                )
                .unwrap(),
            (
                "synthetic-recoverable-v1".to_owned(),
                1,
                "rebuild_required".to_owned(),
                1,
                1,
            )
        );
    }

    let second_index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        second_atom.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&second_index);
    memory
        .database()
        .index_atom_embedding(&second_index)
        .unwrap();
    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&complete);
    let ready = memory
        .database()
        .complete_embedding_rebuild(&complete)
        .unwrap();
    assert_eq!(ready.generation(), 1);
    assert!(ready.is_ready());
}

#[test]
fn rebuild_removes_encrypted_v1_vectors_without_dimension_metadata() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("memory.db");
    let model_id = "synthetic-legacy-compatible-v1";
    let atom_id =
        support::create_v1_memory_database_with_synthetic_legacy_embedding(&path, model_id);
    let capture_authority = Arc::new(support::SyntheticMemoryAuthority::default());
    let retrieval_authority = Arc::new(support::SyntheticRetrievalAuthority::default());
    let embedding_authority = Arc::new(support::SyntheticEmbeddingAuthority::default());
    let provider = Arc::new(SyntheticEmbeddingProvider::ready(model_id, vec![1.0, 0.0]));
    let database = MemoryDatabase::open_with_components(
        &path,
        &TestKeySource::new(support::TEST_MASTER_KEY),
        capture_authority,
        retrieval_authority,
        embedding_authority.clone(),
        Some(provider.clone()),
    )
    .unwrap();
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), model_id, provider.dimension()).unwrap();
    embedding_authority.allow(&begin);
    database.begin_embedding_rebuild(&begin).unwrap();
    let index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        atom_id,
        model_id,
        provider.dimension(),
    )
    .unwrap();
    embedding_authority.allow(&index);
    database.index_atom_embedding(&index).unwrap();
    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), model_id, provider.dimension()).unwrap();
    embedding_authority.allow(&complete);
    database.complete_embedding_rebuild(&complete).unwrap();

    let connection = support::open_raw_memory_connection(&path);
    assert_eq!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM memory_embeddings
                 WHERE dimension IS NULL OR generation IS NULL",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap(),
        0
    );
    assert_eq!(
        connection
            .query_row("SELECT COUNT(*) FROM memory_embeddings", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
}

#[test]
fn incomplete_rebuild_cannot_be_marked_ready_and_index_replays_idempotently() {
    let provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-local-v1",
        vec![0.5, 0.5],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic embedding idempotency marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let missing = support::seed_approved_atom(
        &memory,
        support::SUBJECT_B,
        "synthetic missing rebuild atom",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    let index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        atom.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&index);
    let first = memory.database().index_atom_embedding(&index).unwrap();
    let replay = memory.database().index_atom_embedding(&index).unwrap();
    assert_eq!(replay, first);
    let debug = format!("{first:?}");
    assert!(!debug.contains(support::SUBJECT_A));
    assert!(!debug.contains(&atom.atom_id().to_string()));
    assert!(!debug.contains(&index.request_id().to_string()));
    let incomplete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&incomplete);
    assert_eq!(
        memory
            .database()
            .complete_embedding_rebuild(&incomplete)
            .unwrap_err(),
        MemoryError::EmbeddingRebuildIncomplete
    );
    let second = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_B),
        missing.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&second);
    memory.database().index_atom_embedding(&second).unwrap();
    let complete =
        MemoryEmbeddingRequest::complete(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&complete);
    memory
        .database()
        .complete_embedding_rebuild(&complete)
        .unwrap();
}

#[test]
fn concurrent_exact_index_replays_do_not_hold_a_write_lock_during_provider_calls() {
    let provider = Arc::new(WriteProbeEmbeddingProvider::new());
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    provider.bind(memory.path());
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic concurrent exact embedding replay marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    let index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        atom.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&index);
    let barrier = Barrier::new(3);

    let results = std::thread::scope(|scope| {
        let first = scope.spawn(|| {
            barrier.wait();
            memory.database().index_atom_embedding(&index)
        });
        let second = scope.spawn(|| {
            barrier.wait();
            memory.database().index_atom_embedding(&index)
        });
        barrier.wait();
        [first.join().unwrap(), second.join().unwrap()]
    });

    let [first, second] = results.map(Result::unwrap);
    assert_eq!(first, second);
    assert_eq!(provider.document_calls.load(Ordering::SeqCst), 2);
    let connection = support::open_raw_memory_connection(memory.path());
    assert_eq!(
        connection
            .query_row("SELECT COUNT(*) FROM memory_embeddings", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM memory_embedding_requests",
                [],
                |row| { row.get::<_, i64>(0) }
            )
            .unwrap(),
        1
    );
}

#[test]
fn embedding_export_lease_blocks_authorization_revocation_until_provider_returns() {
    let (document_started_tx, document_started_rx) = mpsc::channel();
    let (resume_tx, resume_rx) = mpsc::channel();
    let provider = Arc::new(RevocationProbeEmbeddingProvider::new(
        document_started_tx,
        resume_rx,
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic embedding export lease marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let begin =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    memory.embedding_authority().allow(&begin);
    memory.database().begin_embedding_rebuild(&begin).unwrap();
    let index = MemoryEmbeddingRequest::index_atom(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        atom.atom_id(),
        provider.model_id(),
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&index);

    let (record, revocation_succeeded_while_provider_active) = std::thread::scope(|scope| {
        let indexer = scope.spawn(|| memory.database().index_atom_embedding(&index));
        document_started_rx.recv().unwrap();
        let revocation_succeeded = memory.embedding_authority().try_revoke(index.request_id());

        resume_tx.send(()).unwrap();
        let record = indexer.join().unwrap().unwrap();
        (record, revocation_succeeded)
    });

    assert!(!revocation_succeeded_while_provider_active);
    assert_eq!(record.atom_id(), atom.atom_id());
    assert_eq!(provider.document_calls.load(Ordering::SeqCst), 1);
    assert!(memory.embedding_authority().try_revoke(index.request_id()));
    assert_eq!(
        memory.database().index_atom_embedding(&index).unwrap_err(),
        MemoryError::EmbeddingAuthorizationUnavailable
    );
}

#[test]
fn embedding_indexer_is_default_deny_and_caller_cannot_supply_runtime_components() {
    let provider = Arc::new(SyntheticEmbeddingProvider::local_ready(
        "synthetic-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let request =
        MemoryEmbeddingRequest::begin(Uuid::new_v4(), provider.model_id(), provider.dimension())
            .unwrap();
    assert_eq!(
        memory
            .database()
            .begin_embedding_rebuild(&request)
            .unwrap_err(),
        MemoryError::EmbeddingAuthorizationUnavailable
    );
    let mismatch = MemoryEmbeddingRequest::begin(
        Uuid::new_v4(),
        "synthetic-attacker-model",
        provider.dimension(),
    )
    .unwrap();
    memory.embedding_authority().allow(&mismatch);
    assert_eq!(
        memory
            .database()
            .begin_embedding_rebuild(&mismatch)
            .unwrap_err(),
        MemoryError::InvalidEmbeddingAuthorization
    );
    let connection = support::open_raw_memory_connection(memory.path());
    assert_eq!(
        connection
            .query_row(
                "SELECT COUNT(*) FROM memory_embedding_metadata",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
    let database_source = include_str!("../src/lib.rs");
    assert!(!database_source.contains("pub fn search_with_provider"));
    assert!(!database_source.contains("pub fn store_embedding"));
}

#[test]
fn embedding_receipts_retain_no_content_query_or_vector_payload() {
    let provider = Arc::new(SyntheticEmbeddingProvider::ready(
        "synthetic-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_embedding_provider(provider.clone());
    let atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic receipt payload marker",
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    rebuild_all(&memory, &provider, &[(support::SUBJECT_A, atom.atom_id())]);
    let connection = support::open_raw_memory_connection(memory.path());
    for table in ["memory_embedding_requests", "memory_embedding_transitions"] {
        let sql = match table {
            "memory_embedding_requests" => {
                "SELECT group_concat(name, ',') FROM pragma_table_info('memory_embedding_requests')"
            }
            "memory_embedding_transitions" => {
                "SELECT group_concat(name, ',') FROM pragma_table_info('memory_embedding_transitions')"
            }
            _ => unreachable!(),
        };
        let columns = connection
            .query_row(sql, [], |row| row.get::<_, String>(0))
            .unwrap();
        assert!(!columns.contains("content"));
        assert!(!columns.contains("query"));
        assert!(!columns.contains("vector"));
        assert!(!columns.contains("redacted_text"));
    }
}

#[test]
fn unauthorized_scope_is_filtered_before_semantic_candidates_are_returned() {
    let provider = Arc::new(SyntheticEmbeddingProvider::local_ready(
        "synthetic-local-v1",
        vec![1.0, 0.0],
    ));
    let memory = support::TestMemory::new_with_trusted_local_embedding_provider(provider.clone());
    let family_atom = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        "synthetic family-only semantic marker",
        AuthorizationScope::FamilyAuthorized,
        Sensitivity::Standard,
    );
    rebuild_all(
        &memory,
        &provider,
        &[(support::SUBJECT_A, family_atom.atom_id())],
    );
    let query_calls_before = provider.query_calls.load(Ordering::SeqCst);
    let response = memory
        .database()
        .search(&local_request(
            &memory,
            support::SUBJECT_A,
            "unrelated local query",
        ))
        .unwrap();
    assert!(response.hits().is_empty());
    assert_eq!(
        provider.query_calls.load(Ordering::SeqCst),
        query_calls_before + 1
    );
}

#[test]
fn equal_scores_use_a_stable_atom_id_tie_break_and_penalties_only_reduce_rank() {
    let memory = support::TestMemory::new();
    let content = "synthetic stable ranking marker";
    let first = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let second = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
    );
    let sensitive = support::seed_approved_atom(
        &memory,
        support::SUBJECT_A,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Sensitive,
    );
    let conflicted = support::seed_approved_atom_with_conflict(
        &memory,
        support::SUBJECT_A,
        content,
        AuthorizationScope::LocalAgentUse,
        Sensitivity::Standard,
        Some(Uuid::new_v4()),
    );
    let request = SearchRequest::new(
        Uuid::new_v4(),
        support::subject(support::SUBJECT_A),
        content,
        SearchPurpose::LocalAgent,
        SearchTask::LifeReview,
        10,
        Utc::now(),
    )
    .unwrap();
    memory.retrieval_authority().allow(
        &request,
        [AuthorizationScope::LocalAgentUse],
        Sensitivity::Sensitive,
    );
    let response = memory.database().search(&request).unwrap();
    let hits = response.hits();
    let first_hit = hits
        .iter()
        .find(|hit| hit.atom_id() == first.atom_id())
        .unwrap();
    let second_hit = hits
        .iter()
        .find(|hit| hit.atom_id() == second.atom_id())
        .unwrap();
    let sensitive_hit = hits
        .iter()
        .find(|hit| hit.atom_id() == sensitive.atom_id())
        .unwrap();
    let conflicted_hit = hits
        .iter()
        .find(|hit| hit.atom_id() == conflicted.atom_id())
        .unwrap();
    assert_eq!(first_hit.total_score(), second_hit.total_score());
    let equal_ids = hits
        .iter()
        .filter(|hit| hit.atom_id() == first.atom_id() || hit.atom_id() == second.atom_id())
        .map(|hit| hit.atom_id())
        .collect::<Vec<_>>();
    let mut sorted_ids = equal_ids.clone();
    sorted_ids.sort();
    assert_eq!(equal_ids, sorted_ids);
    assert!(sensitive_hit.total_score() < first_hit.total_score());
    assert!(conflicted_hit.total_score() < first_hit.total_score());
    assert!(sensitive_hit.scores().sensitivity() <= 0.0);
    assert!(conflicted_hit.scores().conflict() <= 0.0);
}
