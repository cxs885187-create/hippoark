#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use hippo_domain::SubjectId;
use hippo_redaction::{
    MachineTranscriptCommand, RedactedArtifact, RedactionArtifactAllocation,
    RedactionArtifactAuthority, RedactionArtifactRequest, RedactionAuthorityError, RedactionError,
    RedactionPipeline, ReviewApprovalAuthority, ReviewApprovalAuthorityError, ReviewApprovalRecord,
    ReviewApprovalRequest, ReviewerAuthenticationError, ReviewerAuthenticator,
    ReviewerAuthorizationRequest, ReviewerCredential, ReviewerRole, TranscriptAggregate,
    TranscriptMutationAuthority, TranscriptMutationAuthorityError, TranscriptMutationCommit,
    TranscriptMutationReceipt, TranscriptRevisionForRedaction, TranscriptService,
    VerifiedReviewerAssertion,
};
use hippo_secrets::{KeySource, TestKeySource, derive_restricted_raw_key};
use uuid::Uuid;

pub mod persistence;

pub const SUBJECT: &str = "synthetic-subject-redaction";
pub const SESSION: Uuid = Uuid::from_u128(0x100);
pub const TURN: Uuid = Uuid::from_u128(0x200);
pub const VERSION: Uuid = Uuid::from_u128(0x300);
pub const ARTIFACT: Uuid = Uuid::from_u128(0x400);
pub const PENDING_REQUEST: Uuid = Uuid::from_u128(0x501);
pub const DRAFT_REQUEST: Uuid = Uuid::from_u128(0x502);
pub const REDACTION_REQUEST: Uuid = Uuid::from_u128(0x503);
pub const REVIEW_REQUEST: Uuid = Uuid::from_u128(0x504);
pub const APPROVAL_REQUEST: Uuid = Uuid::from_u128(0x505);
pub const REVISION_REQUEST: Uuid = Uuid::from_u128(0x506);
pub const REJECT_REQUEST: Uuid = Uuid::from_u128(0x507);
pub const WITHDRAW_REQUEST: Uuid = Uuid::from_u128(0x508);

pub struct SyntheticArtifactAuthority {
    epoch: Mutex<u64>,
    records: Mutex<HashMap<Uuid, StoredArtifactAllocation>>,
    fail_after_commit_once: AtomicBool,
}

struct StoredArtifactAllocation {
    artifact_id: Uuid,
    epoch: u64,
    request_digest: [u8; 32],
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
    artifact: Option<RedactedArtifact>,
}

impl SyntheticArtifactAuthority {
    pub fn new() -> Self {
        Self {
            epoch: Mutex::new(0),
            records: Mutex::new(HashMap::new()),
            fail_after_commit_once: AtomicBool::new(false),
        }
    }

    pub fn with_lost_response() -> Self {
        Self {
            epoch: Mutex::new(0),
            records: Mutex::new(HashMap::new()),
            fail_after_commit_once: AtomicBool::new(true),
        }
    }

    pub fn committed_artifact_count(&self) -> usize {
        self.records
            .lock()
            .unwrap()
            .values()
            .filter(|record| record.artifact.is_some())
            .count()
    }
}

impl RedactionArtifactAuthority for SyntheticArtifactAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError> {
        Ok(self
            .records
            .lock()
            .unwrap()
            .get(&request_id)
            .filter(|record| record.subject_id == *subject_id)
            .and_then(|record| record.artifact.clone()))
    }

    fn allocate(
        &self,
        request: &RedactionArtifactRequest,
    ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
        let mut records = self.records.lock().unwrap();
        if let Some(record) = records.get(&request.request_id()) {
            if record.subject_id != *request.subject_id()
                || record.request_digest != request.canonical_digest()
                || record.session_id != request.session_id()
                || record.turn_id != request.turn_id()
                || record.source_version_id != request.source_version_id()
                || record.source_revision != request.source_revision()
                || record.source_content_digest != request.source_content_digest()
            {
                return Err(RedactionAuthorityError::IdempotencyConflict);
            }
            return RedactionArtifactAllocation::new(
                record.artifact_id,
                record.epoch,
                request.request_id(),
                record.request_digest,
                record.subject_id.clone(),
                record.session_id,
                record.turn_id,
                record.source_version_id,
                record.source_revision,
                record.source_content_digest,
            );
        }
        let mut epoch = self.epoch.lock().unwrap();
        *epoch += 1;
        let record = StoredArtifactAllocation {
            artifact_id: Uuid::new_v4(),
            epoch: *epoch,
            request_digest: request.canonical_digest(),
            subject_id: request.subject_id().clone(),
            session_id: request.session_id(),
            turn_id: request.turn_id(),
            source_version_id: request.source_version_id(),
            source_revision: request.source_revision(),
            source_content_digest: request.source_content_digest(),
            artifact: None,
        };
        let allocation = RedactionArtifactAllocation::new(
            record.artifact_id,
            *epoch,
            request.request_id(),
            record.request_digest,
            record.subject_id.clone(),
            record.session_id,
            record.turn_id,
            record.source_version_id,
            record.source_revision,
            record.source_content_digest,
        )?;
        records.insert(request.request_id(), record);
        Ok(allocation)
    }

    fn commit(
        &self,
        request: &RedactionArtifactRequest,
        artifact: RedactedArtifact,
    ) -> Result<RedactedArtifact, RedactionAuthorityError> {
        let mut records = self.records.lock().unwrap();
        let record = records
            .get_mut(&request.request_id())
            .ok_or(RedactionAuthorityError::InvalidRecord)?;
        if record.request_digest != request.canonical_digest()
            || record.subject_id != *request.subject_id()
            || record.session_id != request.session_id()
            || record.turn_id != request.turn_id()
            || record.source_version_id != request.source_version_id()
            || record.source_revision != request.source_revision()
            || record.source_content_digest != request.source_content_digest()
            || artifact.metadata().request_id() != request.request_id()
            || artifact.metadata().request_digest() != request.canonical_digest()
            || artifact.metadata().artifact_id() != record.artifact_id
            || artifact.metadata().epoch() != record.epoch
        {
            return Err(RedactionAuthorityError::IdempotencyConflict);
        }
        if let Some(stored) = &record.artifact {
            return Ok(stored.clone());
        }
        record.artifact = Some(artifact.clone());
        if self.fail_after_commit_once.swap(false, Ordering::SeqCst) {
            return Err(RedactionAuthorityError::Unavailable);
        }
        Ok(artifact)
    }
}

pub struct SyntheticTranscriptMutationAuthority {
    records: Mutex<HashMap<Uuid, TranscriptMutationReceipt>>,
    commit_count: AtomicUsize,
    fail_commit_once: AtomicBool,
}

impl SyntheticTranscriptMutationAuthority {
    pub fn new() -> Self {
        Self {
            records: Mutex::new(HashMap::new()),
            commit_count: AtomicUsize::new(0),
            fail_commit_once: AtomicBool::new(false),
        }
    }

    pub fn with_unavailable_commit() -> Self {
        Self {
            records: Mutex::new(HashMap::new()),
            commit_count: AtomicUsize::new(0),
            fail_commit_once: AtomicBool::new(true),
        }
    }

    pub fn commit_count(&self) -> usize {
        self.commit_count.load(Ordering::SeqCst)
    }
}

impl TranscriptMutationAuthority for SyntheticTranscriptMutationAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<TranscriptMutationReceipt>, TranscriptMutationAuthorityError> {
        Ok(self
            .records
            .lock()
            .unwrap()
            .get(&request_id)
            .filter(|receipt| receipt.subject_id() == subject_id)
            .cloned())
    }

    fn commit(
        &self,
        request: &hippo_redaction::TranscriptMutationRequest,
    ) -> Result<TranscriptMutationCommit, TranscriptMutationAuthorityError> {
        if self.fail_commit_once.swap(false, Ordering::SeqCst) {
            return Err(TranscriptMutationAuthorityError::Unavailable);
        }
        let mut records = self.records.lock().unwrap();
        if let Some(receipt) = records.get(&request.request_id()) {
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
        records.insert(request.request_id(), receipt.clone());
        self.commit_count.fetch_add(1, Ordering::SeqCst);
        Ok(TranscriptMutationCommit::committed(receipt))
    }
}

pub struct SyntheticReviewApprovalAuthority {
    records: Mutex<HashMap<Uuid, ReviewApprovalRecord>>,
    fail_after_commit_once: AtomicBool,
    outbox_count: AtomicUsize,
}

impl SyntheticReviewApprovalAuthority {
    pub fn new(fail_after_commit_once: bool) -> Self {
        Self {
            records: Mutex::new(HashMap::new()),
            fail_after_commit_once: AtomicBool::new(fail_after_commit_once),
            outbox_count: AtomicUsize::new(0),
        }
    }

    pub fn outbox_count(&self) -> usize {
        self.outbox_count.load(Ordering::SeqCst)
    }
}

impl ReviewApprovalAuthority for SyntheticReviewApprovalAuthority {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<ReviewApprovalRecord>, ReviewApprovalAuthorityError> {
        Ok(self
            .records
            .lock()
            .unwrap()
            .get(&request_id)
            .filter(|record| record.memory_candidate().subject_id() == subject_id)
            .cloned())
    }

    fn commit(
        &self,
        request: &ReviewApprovalRequest,
    ) -> Result<ReviewApprovalRecord, ReviewApprovalAuthorityError> {
        let mut records = self.records.lock().unwrap();
        if let Some(record) = records.get(&request.request_id()) {
            if record.approval_digest() != request.approval_digest()
                || record.memory_candidate() != request.memory_candidate()
            {
                return Err(ReviewApprovalAuthorityError::IdempotencyConflict);
            }
            return Ok(record.clone());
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
        records.insert(request.request_id(), record.clone());
        self.outbox_count.fetch_add(1, Ordering::SeqCst);
        if self.fail_after_commit_once.swap(false, Ordering::SeqCst) {
            return Err(ReviewApprovalAuthorityError::Unavailable);
        }
        Ok(record)
    }
}

pub struct SyntheticReviewerAuthenticator {
    allowed: Option<AllowedSyntheticReviewer>,
    bind_to_request: bool,
}

struct AllowedSyntheticReviewer {
    credential: &'static str,
    principal_id: &'static str,
    role: ReviewerRole,
}

impl SyntheticReviewerAuthenticator {
    pub fn allow(credential: &'static str, principal_id: &'static str, role: ReviewerRole) -> Self {
        Self {
            allowed: Some(AllowedSyntheticReviewer {
                credential,
                principal_id,
                role,
            }),
            bind_to_request: true,
        }
    }

    pub fn with_request_binding(mut self, bind_to_request: bool) -> Self {
        self.bind_to_request = bind_to_request;
        self
    }
}

impl Default for SyntheticReviewerAuthenticator {
    fn default() -> Self {
        Self {
            allowed: None,
            bind_to_request: true,
        }
    }
}

impl ReviewerAuthenticator for SyntheticReviewerAuthenticator {
    fn authenticate(
        &self,
        credential: &ReviewerCredential,
        request: &ReviewerAuthorizationRequest,
    ) -> Result<VerifiedReviewerAssertion, ReviewerAuthenticationError> {
        let allowed = self
            .allowed
            .as_ref()
            .filter(|allowed| credential.matches_opaque(allowed.credential))
            .ok_or(ReviewerAuthenticationError)?;
        let subject_id = if self.bind_to_request {
            request.subject_id().clone()
        } else {
            SubjectId::parse("synthetic-other-subject").unwrap()
        };
        VerifiedReviewerAssertion::new(
            allowed.principal_id,
            allowed.role,
            7,
            subject_id,
            request.session_id(),
            request.turn_id(),
            request.action_digest(),
            request.action_at() - chrono::Duration::seconds(1),
            request.action_at() + chrono::Duration::seconds(60),
        )
        .map_err(|_| ReviewerAuthenticationError)
    }
}

pub fn reviewer_authenticator() -> SyntheticReviewerAuthenticator {
    SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        "synthetic-reviewer",
        ReviewerRole::Researcher,
    )
}

pub fn reviewer_authority() -> Arc<dyn ReviewerAuthenticator> {
    Arc::new(reviewer_authenticator())
}

pub fn mutation_authority() -> Arc<SyntheticTranscriptMutationAuthority> {
    Arc::new(SyntheticTranscriptMutationAuthority::new())
}

pub fn approval_authority() -> Arc<SyntheticReviewApprovalAuthority> {
    Arc::new(SyntheticReviewApprovalAuthority::new(false))
}

pub fn pipeline() -> RedactionPipeline {
    pipeline_with_authority(Arc::new(SyntheticArtifactAuthority::new()))
}

pub fn pipeline_with_authority(
    authority: Arc<dyn RedactionArtifactAuthority>,
) -> RedactionPipeline {
    let master = TestKeySource::new([0x77; 32]).load_or_create().unwrap();
    let key = derive_restricted_raw_key(&master).unwrap();
    RedactionPipeline::new(key, authority)
}

pub fn redaction_source(text: impl Into<String>) -> TranscriptRevisionForRedaction {
    redaction_source_for_subject(SUBJECT, text)
}

pub fn redaction_source_for_subject(
    subject_id: &str,
    text: impl Into<String>,
) -> TranscriptRevisionForRedaction {
    let service = TranscriptService::new(reviewer_authority(), mutation_authority());
    let pending = service
        .begin_transcript(MachineTranscriptCommand {
            request_id: Uuid::new_v4(),
            subject_id: SubjectId::parse(subject_id).unwrap(),
            session_id: SESSION,
            turn_id: TURN,
            text: text.into(),
        })
        .unwrap();
    let transcript = service
        .create_machine_draft(pending, Uuid::new_v4())
        .unwrap();
    service.latest_for_redaction(&transcript).unwrap()
}

pub fn redact(
    pipeline: &RedactionPipeline,
    text: impl Into<String>,
) -> Result<RedactedArtifact, RedactionError> {
    pipeline.redact(redaction_source(text), Uuid::new_v4())
}

pub fn redact_with_transcript(
    pipeline: &RedactionPipeline,
    text: impl Into<String>,
) -> Result<(RedactedArtifact, TranscriptAggregate), RedactionError> {
    redact_with_transcript_for_subject(pipeline, SUBJECT, text)
}

pub fn redact_with_transcript_for_subject(
    pipeline: &RedactionPipeline,
    subject_id: &str,
    text: impl Into<String>,
) -> Result<(RedactedArtifact, TranscriptAggregate), RedactionError> {
    let service = TranscriptService::new(reviewer_authority(), mutation_authority());
    let pending = service
        .begin_transcript(MachineTranscriptCommand {
            request_id: PENDING_REQUEST,
            subject_id: SubjectId::parse(subject_id).unwrap(),
            session_id: SESSION,
            turn_id: TURN,
            text: text.into(),
        })
        .unwrap();
    let transcript = service
        .create_machine_draft(pending, DRAFT_REQUEST)
        .unwrap();
    let source = service.latest_for_redaction(&transcript).unwrap();
    let artifact = pipeline.redact(source, REDACTION_REQUEST)?;
    Ok((artifact, transcript))
}
