#![allow(dead_code)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{Duration, Utc};
use hippo_domain::SubjectId;
use hippo_redaction::{
    ReviewerAuthenticationError, ReviewerAuthenticator, ReviewerAuthorizationRequest,
    ReviewerCredential, ReviewerRole, TranscriptMutationAuthority,
    TranscriptMutationAuthorityError, TranscriptMutationCommit, TranscriptMutationReceipt,
    TranscriptMutationRequest, VerifiedReviewerAssertion,
};
use uuid::Uuid;

pub const SUBJECT: &str = "synthetic-subject-redaction";
pub const SESSION: Uuid = Uuid::from_u128(0x100);
pub const TURN: Uuid = Uuid::from_u128(0x200);
pub const PENDING_REQUEST: Uuid = Uuid::from_u128(0x501);
pub const DRAFT_REQUEST: Uuid = Uuid::from_u128(0x502);
pub const REVISION_REQUEST: Uuid = Uuid::from_u128(0x506);

pub struct SyntheticTranscriptMutationAuthority {
    records: Mutex<HashMap<Uuid, TranscriptMutationReceipt>>,
    commit_count: AtomicUsize,
}

impl SyntheticTranscriptMutationAuthority {
    pub fn new() -> Self {
        Self {
            records: Mutex::new(HashMap::new()),
            commit_count: AtomicUsize::new(0),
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
        request: &TranscriptMutationRequest,
    ) -> Result<TranscriptMutationCommit, TranscriptMutationAuthorityError> {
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
            Utc::now(),
        )?;
        records.insert(request.request_id(), receipt.clone());
        self.commit_count.fetch_add(1, Ordering::SeqCst);
        Ok(TranscriptMutationCommit::committed(receipt))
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
            request.action_at() - Duration::seconds(1),
            request.action_at() + Duration::seconds(60),
        )
        .map_err(|_| ReviewerAuthenticationError)
    }
}

pub fn reviewer_authority() -> Arc<dyn ReviewerAuthenticator> {
    Arc::new(SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        "synthetic-reviewer",
        ReviewerRole::Researcher,
    ))
}

pub fn mutation_authority() -> Arc<SyntheticTranscriptMutationAuthority> {
    Arc::new(SyntheticTranscriptMutationAuthority::new())
}
