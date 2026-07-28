use std::collections::BTreeMap;
use std::fmt;

use chrono::{DateTime, Utc};
use hippo_domain::SubjectId;
use rusqlite::{Connection, params};
use uuid::Uuid;

use crate::embedding::{self, EmbeddingProviderBinding, ProviderState};
use crate::fts;
use crate::rank::{self, RankInput, ScoreBreakdown};
use crate::{
    AuthorizationScope, L1AtomType, MemoryError, ReviewStatus, Sensitivity, validate_subject,
};

pub const MAX_SEARCH_TOP_K: usize = 50;
const MAX_RANKED_CANDIDATES: usize = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchPurpose {
    LocalAgent,
    Family,
    Research,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SearchTask {
    LifeReview,
    ConversationSupport,
    FamilyStory,
    ResearchRecall,
}

#[derive(Clone, Eq, PartialEq)]
pub struct SearchRequest {
    request_id: Uuid,
    subject_id: SubjectId,
    query: String,
    match_expression: String,
    purpose: SearchPurpose,
    task: SearchTask,
    top_k: usize,
    as_of: DateTime<Utc>,
}

impl SearchRequest {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        request_id: Uuid,
        subject_id: SubjectId,
        query: impl AsRef<str>,
        purpose: SearchPurpose,
        task: SearchTask,
        top_k: usize,
        as_of: DateTime<Utc>,
    ) -> Result<Self, MemoryError> {
        validate_subject(&subject_id)?;
        if request_id.is_nil() || top_k == 0 || top_k > MAX_SEARCH_TOP_K {
            return Err(MemoryError::InvalidRequest);
        }
        let (query, match_expression) = fts::normalize_query(query.as_ref())?;
        Ok(Self {
            request_id,
            subject_id,
            query,
            match_expression,
            purpose,
            task,
            top_k,
            as_of,
        })
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn purpose(&self) -> SearchPurpose {
        self.purpose
    }
    pub fn task(&self) -> SearchTask {
        self.task
    }
    pub fn top_k(&self) -> usize {
        self.top_k
    }
    pub fn as_of(&self) -> DateTime<Utc> {
        self.as_of
    }
    pub(crate) fn query(&self) -> &str {
        &self.query
    }
}

impl fmt::Debug for SearchRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SearchRequest")
            .field("request_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("query", &"REDACTED")
            .field("purpose", &self.purpose)
            .field("task", &self.task)
            .field("top_k", &self.top_k)
            .field("as_of", &self.as_of)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct MemorySearchGrant {
    request: SearchRequest,
    allow_local_agent: bool,
    allow_family: bool,
    allow_research: bool,
    max_sensitivity: Sensitivity,
}

impl MemorySearchGrant {
    pub fn new(
        request: &SearchRequest,
        scopes: impl IntoIterator<Item = AuthorizationScope>,
        max_sensitivity: Sensitivity,
    ) -> Result<Self, MemoryRetrievalAuthorityError> {
        let mut grant = Self {
            request: request.clone(),
            allow_local_agent: false,
            allow_family: false,
            allow_research: false,
            max_sensitivity,
        };
        for scope in scopes {
            match scope {
                AuthorizationScope::LocalAgentUse => grant.allow_local_agent = true,
                AuthorizationScope::FamilyAuthorized => grant.allow_family = true,
                AuthorizationScope::ResearchAuthorized => grant.allow_research = true,
            }
        }
        let has_scope = grant.allow_local_agent || grant.allow_family || grant.allow_research;
        let purpose_matches = match request.purpose {
            SearchPurpose::LocalAgent => {
                grant.allow_local_agent && !grant.allow_family && !grant.allow_research
            }
            SearchPurpose::Family => {
                grant.allow_family && !grant.allow_local_agent && !grant.allow_research
            }
            SearchPurpose::Research => {
                grant.allow_research && !grant.allow_local_agent && !grant.allow_family
            }
        };
        if has_scope && purpose_matches {
            Ok(grant)
        } else {
            Err(MemoryRetrievalAuthorityError::InvalidState)
        }
    }

    pub(crate) fn validate_for(&self, request: &SearchRequest) -> Result<(), MemoryError> {
        if &self.request == request {
            Ok(())
        } else {
            Err(MemoryError::InvalidRetrievalAuthorization)
        }
    }
}

impl fmt::Debug for MemorySearchGrant {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemorySearchGrant")
            .field("request", &"REDACTED")
            .field("scopes", &"REDACTED")
            .field("max_sensitivity", &self.max_sensitivity)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum MemoryRetrievalAuthorityError {
    #[error("memory retrieval authority is unavailable")]
    Unavailable,
    #[error("memory retrieval is denied")]
    Denied,
    #[error("memory retrieval authorization state is invalid")]
    InvalidState,
}

pub trait MemoryRetrievalLease {
    fn grant(&self) -> &MemorySearchGrant;
}

/// Persistent implementations must lease current role, consent, and purpose
/// authorization until the search response has been fully materialized.
pub trait MemoryRetrievalAuthority: Send + Sync {
    fn acquire_retrieval_lease<'a>(
        &'a self,
        _request: &SearchRequest,
    ) -> Result<Box<dyn MemoryRetrievalLease + 'a>, MemoryRetrievalAuthorityError> {
        Err(MemoryRetrievalAuthorityError::Unavailable)
    }
}

pub(crate) struct DenyRetrievalAuthority;
impl MemoryRetrievalAuthority for DenyRetrievalAuthority {}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SemanticStatus {
    Available,
    Unavailable,
    RebuildRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RecallReason {
    Keyword,
    Semantic,
}

#[derive(Clone, Eq, PartialEq)]
pub struct SearchProvenance {
    accepted_event_id: Uuid,
    source_version_id: Uuid,
    source_segment_id: Uuid,
    start_byte: u32,
    end_byte: u32,
}

impl SearchProvenance {
    pub fn accepted_event_id(&self) -> Uuid {
        self.accepted_event_id
    }
    pub fn source_version_id(&self) -> Uuid {
        self.source_version_id
    }
    pub fn source_segment_id(&self) -> Uuid {
        self.source_segment_id
    }
    pub fn start_byte(&self) -> u32 {
        self.start_byte
    }
    pub fn end_byte(&self) -> u32 {
        self.end_byte
    }
}

impl fmt::Debug for SearchProvenance {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SearchProvenance")
            .field("accepted_event_id", &"REDACTED")
            .field("source_version_id", &"REDACTED")
            .field("source_segment_id", &"REDACTED")
            .field("source_span", &"REDACTED")
            .finish()
    }
}

pub struct SearchHit {
    atom_id: Uuid,
    subject_id: SubjectId,
    l0_id: Uuid,
    atom_type: L1AtomType,
    content: String,
    provenance: SearchProvenance,
    review_status: ReviewStatus,
    recall_reasons: Vec<RecallReason>,
    scores: ScoreBreakdown,
    total_score: f64,
}

impl SearchHit {
    pub fn atom_id(&self) -> Uuid {
        self.atom_id
    }
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }
    pub fn l0_id(&self) -> Uuid {
        self.l0_id
    }
    pub fn atom_type(&self) -> L1AtomType {
        self.atom_type
    }
    pub fn content(&self) -> &str {
        &self.content
    }
    pub fn provenance(&self) -> &SearchProvenance {
        &self.provenance
    }
    pub fn review_status(&self) -> ReviewStatus {
        self.review_status
    }
    pub fn recall_reasons(&self) -> &[RecallReason] {
        &self.recall_reasons
    }
    pub fn scores(&self) -> ScoreBreakdown {
        self.scores
    }
    pub fn total_score(&self) -> f64 {
        self.total_score
    }
}

impl fmt::Debug for SearchHit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SearchHit")
            .field("atom_id", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("l0_id", &"REDACTED")
            .field("atom_type", &self.atom_type)
            .field("content", &"REDACTED")
            .field("provenance", &"REDACTED")
            .field("review_status", &self.review_status)
            .field("recall_reasons", &self.recall_reasons)
            .field("scores", &self.scores)
            .field("total_score", &self.total_score)
            .finish()
    }
}

pub struct SearchResponse {
    hits: Vec<SearchHit>,
    semantic_status: SemanticStatus,
}
impl SearchResponse {
    pub fn hits(&self) -> &[SearchHit] {
        &self.hits
    }
    pub fn semantic_status(&self) -> SemanticStatus {
        self.semantic_status
    }
}
impl fmt::Debug for SearchResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SearchResponse")
            .field("hit_count", &self.hits.len())
            .field("semantic_status", &self.semantic_status)
            .finish()
    }
}

pub(crate) fn search(
    connection: &mut Connection,
    request: &SearchRequest,
    grant: &MemorySearchGrant,
    provider_binding: Option<&EmbeddingProviderBinding>,
) -> Result<SearchResponse, MemoryError> {
    grant.validate_for(request)?;
    let keyword = keyword_candidates(connection, request, grant)?;
    let (semantic, semantic_status) =
        semantic_results(connection, request, grant, provider_binding)?;
    let mut ranked = BTreeMap::<Uuid, RankedCandidate>::new();
    let mut prior_keyword = None;
    let mut keyword_rank = 0;
    for (index, (candidate, score)) in keyword.into_iter().enumerate() {
        if prior_keyword.is_none_or(|prior: f64| prior.total_cmp(&score).is_ne()) {
            keyword_rank = index + 1;
            prior_keyword = Some(score);
        }
        ranked.insert(
            candidate.atom_id,
            RankedCandidate {
                candidate,
                keyword_rank: Some(keyword_rank),
                semantic_rank: None,
            },
        );
    }
    let mut prior_semantic = None;
    let mut semantic_rank = 0;
    for (index, (candidate, score)) in semantic.into_iter().enumerate() {
        if prior_semantic.is_none_or(|prior: f64| prior.total_cmp(&score).is_ne()) {
            semantic_rank = index + 1;
            prior_semantic = Some(score);
        }
        match ranked.get_mut(&candidate.atom_id) {
            Some(existing) => existing.semantic_rank = Some(semantic_rank),
            None => {
                ranked.insert(
                    candidate.atom_id,
                    RankedCandidate {
                        candidate,
                        keyword_rank: None,
                        semantic_rank: Some(semantic_rank),
                    },
                );
            }
        }
    }
    let mut hits = ranked
        .into_values()
        .map(|ranked| {
            ranked
                .candidate
                .into_hit(request, ranked.keyword_rank, ranked.semantic_rank)
        })
        .collect::<Vec<_>>();
    hits.sort_by(|left, right| {
        right
            .total_score
            .total_cmp(&left.total_score)
            .then_with(|| left.atom_id.cmp(&right.atom_id))
    });
    hits.truncate(request.top_k);
    Ok(SearchResponse {
        hits,
        semantic_status,
    })
}

struct RankedCandidate {
    candidate: Candidate,
    keyword_rank: Option<usize>,
    semantic_rank: Option<usize>,
}

struct Candidate {
    atom_id: Uuid,
    subject_id: SubjectId,
    l0_id: Uuid,
    atom_type: L1AtomType,
    content: String,
    confidence: f64,
    importance: f64,
    sensitivity: Sensitivity,
    review_status: ReviewStatus,
    conflict: bool,
    created_at: DateTime<Utc>,
    provenance: SearchProvenance,
}

impl Candidate {
    fn into_hit(
        self,
        request: &SearchRequest,
        keyword_rank: Option<usize>,
        semantic_rank: Option<usize>,
    ) -> SearchHit {
        let scores = rank::score(RankInput {
            keyword_rank,
            semantic_rank,
            atom_type: self.atom_type,
            task: request.task,
            importance: self.importance,
            confidence: self.confidence,
            created_at: self.created_at,
            as_of: request.as_of,
            unresolved_conflict: self.conflict,
            sensitivity: self.sensitivity,
        });
        let mut recall_reasons = Vec::with_capacity(2);
        if keyword_rank.is_some() {
            recall_reasons.push(RecallReason::Keyword);
        }
        if semantic_rank.is_some() {
            recall_reasons.push(RecallReason::Semantic);
        }
        SearchHit {
            atom_id: self.atom_id,
            subject_id: self.subject_id,
            l0_id: self.l0_id,
            atom_type: self.atom_type,
            content: self.content,
            provenance: self.provenance,
            review_status: self.review_status,
            recall_reasons,
            total_score: scores.total(),
            scores,
        }
    }
}

fn semantic_results(
    connection: &mut Connection,
    request: &SearchRequest,
    grant: &MemorySearchGrant,
    provider_binding: Option<&EmbeddingProviderBinding>,
) -> Result<(Vec<(Candidate, f64)>, SemanticStatus), MemoryError> {
    let Some(provider_binding) = provider_binding else {
        return Ok((Vec::new(), SemanticStatus::Unavailable));
    };
    let provider = provider_binding.provider();
    let generation = match embedding::provider_state(connection, provider)? {
        ProviderState::Unavailable => return Ok((Vec::new(), SemanticStatus::Unavailable)),
        ProviderState::RebuildRequired => return Ok((Vec::new(), SemanticStatus::RebuildRequired)),
        ProviderState::Ready { generation } => generation,
    };
    if !semantic_index_is_complete(connection, request, grant, provider_binding, generation)? {
        return Ok((Vec::new(), SemanticStatus::RebuildRequired));
    }
    let stored = semantic_candidates(connection, request, grant, provider_binding, generation)?;
    if stored.is_empty() && !provider_binding.can_export_restricted_atoms() {
        return Ok((Vec::new(), SemanticStatus::Available));
    }
    let query = match embedding::query_values(provider, request.query()) {
        Ok(values) => values,
        Err(_) => return Ok((Vec::new(), SemanticStatus::Unavailable)),
    };
    if stored.is_empty() {
        return Ok((Vec::new(), SemanticStatus::Available));
    }
    let mut scored = stored
        .into_iter()
        .filter_map(|(candidate, vector)| {
            embedding::cosine(&query, &vector)
                .filter(|similarity| *similarity > 0.0)
                .map(|similarity| (candidate, similarity))
        })
        .collect::<Vec<_>>();
    scored.sort_by(|(left, left_score), (right, right_score)| {
        right_score
            .total_cmp(left_score)
            .then_with(|| left.atom_id.cmp(&right.atom_id))
    });
    scored.truncate(MAX_RANKED_CANDIDATES);
    Ok((scored, SemanticStatus::Available))
}

fn semantic_index_is_complete(
    connection: &Connection,
    request: &SearchRequest,
    grant: &MemorySearchGrant,
    provider_binding: &EmbeddingProviderBinding,
    generation: u64,
) -> Result<bool, MemoryError> {
    let provider = provider_binding.provider();
    let dimension = i64::try_from(provider.dimension()).map_err(|_| MemoryError::Database)?;
    let generation = i64::try_from(generation).map_err(|_| MemoryError::Database)?;
    let missing = connection
        .query_row(
            "SELECT EXISTS (
                SELECT 1
                FROM memory_l1_atoms a
                JOIN memory_source_links s
                  ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
                WHERE a.subject_id = ?1
                  AND ((a.authorization_scope = 'local_agent_use' AND ?2 = 1)
                    OR (a.authorization_scope = 'family_authorized' AND ?3 = 1)
                    OR (a.authorization_scope = 'research_authorized' AND ?4 = 1))
                  AND a.review_status = 'approved'
                  AND (a.expires_at IS NULL OR a.expires_at > ?5)
                  AND (a.sensitivity = 'standard'
                    OR (a.sensitivity = 'sensitive' AND ?6 >= 1)
                    OR (a.sensitivity = 'highly_sensitive' AND ?6 >= 2))
                  AND NOT EXISTS (
                      SELECT 1 FROM memory_tombstones t
                      WHERE t.subject_id = a.subject_id
                        AND ((t.target_kind = 'l1_atom' AND t.target_id = a.atom_id)
                          OR (t.target_kind = 'l0_turn' AND t.target_id = a.l0_id)
                          OR (t.target_kind = 'source_segment' AND t.target_id = s.source_segment_id))
                  )
                  AND (?10 = 1 OR (
                       a.authorization_scope = 'local_agent_use'
                   AND a.sensitivity = 'standard'
                  ))
                  AND NOT EXISTS (
                      SELECT 1 FROM memory_embeddings v
                      WHERE v.atom_id = a.atom_id
                        AND v.subject_id = a.subject_id
                        AND v.model_id = ?7
                        AND v.dimension = ?8
                        AND v.generation = ?9
                  )
            )",
            params![
                request.subject_id.as_str(),
                i64::from(grant.allow_local_agent),
                i64::from(grant.allow_family),
                i64::from(grant.allow_research),
                request.as_of.to_rfc3339(),
                sensitivity_rank(grant.max_sensitivity),
                provider.model_id(),
                dimension,
                generation,
                i64::from(provider_binding.can_export_restricted_atoms()),
            ],
            |row| row.get::<_, bool>(0),
        )
        .map_err(|_| MemoryError::Database)?;
    Ok(!missing)
}

fn semantic_candidates(
    connection: &Connection,
    request: &SearchRequest,
    grant: &MemorySearchGrant,
    provider_binding: &EmbeddingProviderBinding,
    generation: u64,
) -> Result<Vec<(Candidate, Vec<f32>)>, MemoryError> {
    let provider = provider_binding.provider();
    let mut statement = connection
        .prepare(
            "WITH eligible AS MATERIALIZED (
            SELECT a.atom_id, a.subject_id, a.l0_id, a.atom_type, a.content,
                   a.confidence, a.importance, a.sensitivity, a.review_status,
                   (
                       (
                           a.conflict_group_id IS NOT NULL
                           AND NOT EXISTS (
                               SELECT 1 FROM memory_conflicts c
                               WHERE c.subject_id = a.subject_id
                                 AND c.conflict_group_id = a.conflict_group_id
                                 AND c.status = 'resolved'
                           )
                       )
                       OR EXISTS (
                           SELECT 1
                           FROM memory_conflict_members cm
                           JOIN memory_conflicts c
                             ON c.subject_id = cm.subject_id
                            AND c.conflict_group_id = cm.conflict_group_id
                           WHERE cm.subject_id = a.subject_id
                             AND cm.atom_id = a.atom_id
                             AND c.status = 'unresolved'
                       )
                   ) AS unresolved_conflict,
                   a.created_at, l.accepted_event_id, l.source_version_id,
                   s.source_segment_id, s.start_byte, s.end_byte
            FROM memory_l1_atoms a
            JOIN memory_l0_turns l ON l.l0_id = a.l0_id AND l.subject_id = a.subject_id
            JOIN memory_source_links s ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
            WHERE a.subject_id = ?1
              AND ((a.authorization_scope = 'local_agent_use' AND ?2 = 1)
                OR (a.authorization_scope = 'family_authorized' AND ?3 = 1)
                OR (a.authorization_scope = 'research_authorized' AND ?4 = 1))
              AND a.review_status = 'approved'
              AND (a.expires_at IS NULL OR a.expires_at > ?5)
              AND (a.sensitivity = 'standard'
                OR (a.sensitivity = 'sensitive' AND ?6 >= 1)
                OR (a.sensitivity = 'highly_sensitive' AND ?6 >= 2))
              AND NOT EXISTS (
                  SELECT 1 FROM memory_tombstones t
                  WHERE t.subject_id = a.subject_id
                    AND ((t.target_kind = 'l1_atom' AND t.target_id = a.atom_id)
                      OR (t.target_kind = 'l0_turn' AND t.target_id = a.l0_id)
                      OR (t.target_kind = 'source_segment' AND t.target_id = s.source_segment_id))
              )
              AND (?10 = 1 OR (
                   a.authorization_scope = 'local_agent_use'
               AND a.sensitivity = 'standard'
              ))
        )
        SELECT e.atom_id, e.subject_id, e.l0_id, e.atom_type, e.content,
               e.confidence, e.importance, e.sensitivity, e.review_status,
               e.unresolved_conflict, e.created_at, e.accepted_event_id,
               e.source_version_id, e.source_segment_id, e.start_byte, e.end_byte,
               v.vector
        FROM eligible e
        JOIN memory_embeddings v ON v.atom_id = e.atom_id AND v.subject_id = e.subject_id
        WHERE v.model_id = ?7 AND v.dimension = ?8 AND v.generation = ?9
        ORDER BY e.atom_id",
        )
        .map_err(|_| MemoryError::Database)?;
    let dimension = i64::try_from(provider.dimension()).map_err(|_| MemoryError::Database)?;
    let generation = i64::try_from(generation).map_err(|_| MemoryError::Database)?;
    statement
        .query_map(
            params![
                request.subject_id.as_str(),
                i64::from(grant.allow_local_agent),
                i64::from(grant.allow_family),
                i64::from(grant.allow_research),
                request.as_of.to_rfc3339(),
                sensitivity_rank(grant.max_sensitivity),
                provider.model_id(),
                dimension,
                generation,
                i64::from(provider_binding.can_export_restricted_atoms()),
            ],
            |row| {
                let candidate = row_to_candidate(row)?;
                let blob = row.get::<_, Vec<u8>>(16)?;
                Ok((candidate, blob))
            },
        )
        .map_err(|_| MemoryError::Database)?
        .map(|result| {
            let (candidate, blob) = result.map_err(|_| MemoryError::Database)?;
            let vector = embedding::decode(blob, provider.dimension())?;
            Ok((candidate, vector))
        })
        .collect()
}

fn keyword_candidates(
    connection: &Connection,
    request: &SearchRequest,
    grant: &MemorySearchGrant,
) -> Result<Vec<(Candidate, f64)>, MemoryError> {
    let mut statement = connection
        .prepare(
            "WITH eligible AS MATERIALIZED (
            SELECT a.atom_id, a.subject_id, a.l0_id, a.atom_type, a.content,
                   a.confidence, a.importance, a.sensitivity, a.review_status,
                   (
                       (
                           a.conflict_group_id IS NOT NULL
                           AND NOT EXISTS (
                               SELECT 1 FROM memory_conflicts c
                               WHERE c.subject_id = a.subject_id
                                 AND c.conflict_group_id = a.conflict_group_id
                                 AND c.status = 'resolved'
                           )
                       )
                       OR EXISTS (
                           SELECT 1
                           FROM memory_conflict_members cm
                           JOIN memory_conflicts c
                             ON c.subject_id = cm.subject_id
                            AND c.conflict_group_id = cm.conflict_group_id
                           WHERE cm.subject_id = a.subject_id
                             AND cm.atom_id = a.atom_id
                             AND c.status = 'unresolved'
                       )
                   ) AS unresolved_conflict,
                   a.created_at, l.accepted_event_id, l.source_version_id,
                   s.source_segment_id, s.start_byte, s.end_byte
            FROM memory_l1_atoms a
            JOIN memory_l0_turns l ON l.l0_id = a.l0_id AND l.subject_id = a.subject_id
            JOIN memory_source_links s ON s.atom_id = a.atom_id AND s.subject_id = a.subject_id
            WHERE a.subject_id = ?1
              AND ((a.authorization_scope = 'local_agent_use' AND ?2 = 1)
                OR (a.authorization_scope = 'family_authorized' AND ?3 = 1)
                OR (a.authorization_scope = 'research_authorized' AND ?4 = 1))
              AND a.review_status = 'approved'
              AND (a.expires_at IS NULL OR a.expires_at > ?5)
              AND (a.sensitivity = 'standard'
                OR (a.sensitivity = 'sensitive' AND ?6 >= 1)
                OR (a.sensitivity = 'highly_sensitive' AND ?6 >= 2))
              AND NOT EXISTS (
                  SELECT 1 FROM memory_tombstones t
                  WHERE t.subject_id = a.subject_id
                    AND ((t.target_kind = 'l1_atom' AND t.target_id = a.atom_id)
                      OR (t.target_kind = 'l0_turn' AND t.target_id = a.l0_id)
                      OR (t.target_kind = 'source_segment' AND t.target_id = s.source_segment_id))
              )
        )
        SELECT e.atom_id, e.subject_id, e.l0_id, e.atom_type, e.content,
               e.confidence, e.importance, e.sensitivity, e.review_status,
               e.unresolved_conflict, e.created_at, e.accepted_event_id,
               e.source_version_id, e.source_segment_id, e.start_byte, e.end_byte
        FROM eligible e
        JOIN memory_l1_fts f ON f.atom_id = e.atom_id AND f.subject_id = e.subject_id
        WHERE memory_l1_fts MATCH ?7 AND f.subject_id = ?1
        ORDER BY e.atom_id",
        )
        .map_err(|_| MemoryError::Database)?;
    statement
        .query_map(
            params![
                request.subject_id.as_str(),
                i64::from(grant.allow_local_agent),
                i64::from(grant.allow_family),
                i64::from(grant.allow_research),
                request.as_of.to_rfc3339(),
                sensitivity_rank(grant.max_sensitivity),
                request.match_expression,
            ],
            row_to_candidate,
        )
        .map_err(|_| MemoryError::Database)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| MemoryError::Database)?
        .into_iter()
        .map(|candidate| {
            Ok((
                fts::keyword_score(&candidate.content, request.query())?,
                candidate,
            ))
        })
        .collect::<Result<Vec<_>, MemoryError>>()
        .map(|mut scored| {
            scored.sort_by(|(left_score, left), (right_score, right)| {
                right_score
                    .total_cmp(left_score)
                    .then_with(|| left.atom_id.cmp(&right.atom_id))
            });
            scored.truncate(MAX_RANKED_CANDIDATES);
            scored
                .into_iter()
                .map(|(score, candidate)| (candidate, score))
                .collect()
        })
}

fn row_to_candidate(row: &rusqlite::Row<'_>) -> rusqlite::Result<Candidate> {
    Ok(Candidate {
        atom_id: parse_uuid(row.get(0)?)?,
        subject_id: SubjectId::parse(row.get::<_, String>(1)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        l0_id: parse_uuid(row.get(2)?)?,
        atom_type: L1AtomType::parse(&row.get::<_, String>(3)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        content: row.get(4)?,
        confidence: row.get(5)?,
        importance: row.get(6)?,
        sensitivity: Sensitivity::parse(&row.get::<_, String>(7)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        review_status: ReviewStatus::parse(&row.get::<_, String>(8)?)
            .ok_or(rusqlite::Error::InvalidQuery)?,
        conflict: row.get(9)?,
        created_at: DateTime::parse_from_rfc3339(&row.get::<_, String>(10)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?
            .with_timezone(&Utc),
        provenance: SearchProvenance {
            accepted_event_id: parse_uuid(row.get(11)?)?,
            source_version_id: parse_uuid(row.get(12)?)?,
            source_segment_id: parse_uuid(row.get(13)?)?,
            start_byte: u32::try_from(row.get::<_, i64>(14)?)
                .map_err(|_| rusqlite::Error::InvalidQuery)?,
            end_byte: u32::try_from(row.get::<_, i64>(15)?)
                .map_err(|_| rusqlite::Error::InvalidQuery)?,
        },
    })
}

fn sensitivity_rank(value: Sensitivity) -> i64 {
    match value {
        Sensitivity::Standard => 0,
        Sensitivity::Sensitive => 1,
        Sensitivity::HighlySensitive => 2,
    }
}

fn parse_uuid(value: String) -> rusqlite::Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| rusqlite::Error::InvalidQuery)
}
