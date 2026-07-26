use std::fmt;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use hippo_domain::SubjectId;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use thiserror::Error;
use uuid::Uuid;
use zeroize::Zeroizing;

const MAX_REVIEW_ASSERTION_LIFETIME: chrono::Duration = chrono::Duration::minutes(5);

/// Maximum UTF-8 byte length accepted for a reviewer credential.
/// Future transport and request-body ingress must enforce this same limit
/// before allocating an owned credential body.
pub const MAX_REVIEWER_CREDENTIAL_BYTES: usize = 4096;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptStatus {
    Pending,
    MachineDraft,
    RedactionPending,
    ReviewRequired,
    ApprovedForMemory,
    Rejected,
    Withdrawn,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptMutationAction {
    Pending,
    MachineDraft,
    HumanRevision,
    ReviewRequested,
    Rejected,
    Withdrawn,
}

pub struct TranscriptMutationRequest {
    request_id: Uuid,
    action: TranscriptMutationAction,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    canonical_digest: [u8; 32],
}

impl TranscriptMutationRequest {
    pub(crate) fn new(
        request_id: Uuid,
        action: TranscriptMutationAction,
        subject_id: SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        canonical_digest: [u8; 32],
    ) -> Self {
        Self {
            request_id,
            action,
            subject_id,
            session_id,
            turn_id,
            canonical_digest,
        }
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn action(&self) -> TranscriptMutationAction {
        self.action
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

    pub fn canonical_digest(&self) -> [u8; 32] {
        self.canonical_digest
    }
}

impl fmt::Debug for TranscriptMutationRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TranscriptMutationRequest")
            .field("request_id", &self.request_id)
            .field("action", &self.action)
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("canonical_digest", &"REDACTED")
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct TranscriptMutationReceipt {
    mutation_id: Uuid,
    request_id: Uuid,
    action: TranscriptMutationAction,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    canonical_digest: [u8; 32],
    committed_at: DateTime<Utc>,
}

impl TranscriptMutationReceipt {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        mutation_id: Uuid,
        request_id: Uuid,
        action: TranscriptMutationAction,
        subject_id: SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        canonical_digest: [u8; 32],
        committed_at: DateTime<Utc>,
    ) -> Result<Self, TranscriptMutationAuthorityError> {
        if mutation_id.get_version() != Some(uuid::Version::Random)
            || mutation_id.get_variant() != uuid::Variant::RFC4122
            || request_id.is_nil()
            || session_id.is_nil()
            || turn_id.is_nil()
        {
            return Err(TranscriptMutationAuthorityError::InvalidReceipt);
        }
        Ok(Self {
            mutation_id,
            request_id,
            action,
            subject_id,
            session_id,
            turn_id,
            canonical_digest,
            committed_at,
        })
    }

    pub fn mutation_id(&self) -> Uuid {
        self.mutation_id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn action(&self) -> TranscriptMutationAction {
        self.action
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

    pub fn canonical_digest(&self) -> [u8; 32] {
        self.canonical_digest
    }

    pub fn committed_at(&self) -> DateTime<Utc> {
        self.committed_at
    }
}

impl fmt::Debug for TranscriptMutationReceipt {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TranscriptMutationReceipt")
            .field("mutation_id", &self.mutation_id)
            .field("request_id", &self.request_id)
            .field("action", &self.action)
            .field("bindings", &"REDACTED")
            .field("committed_at", &self.committed_at)
            .finish()
    }
}

pub struct TranscriptMutationCommit {
    receipt: TranscriptMutationReceipt,
    replayed: bool,
}

impl TranscriptMutationCommit {
    pub fn committed(receipt: TranscriptMutationReceipt) -> Self {
        Self {
            receipt,
            replayed: false,
        }
    }

    pub fn replayed(receipt: TranscriptMutationReceipt) -> Self {
        Self {
            receipt,
            replayed: true,
        }
    }

    pub fn receipt(&self) -> &TranscriptMutationReceipt {
        &self.receipt
    }

    pub fn is_replay(&self) -> bool {
        self.replayed
    }
}

impl fmt::Debug for TranscriptMutationCommit {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TranscriptMutationCommit")
            .field("receipt", &self.receipt)
            .field("replayed", &self.replayed)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum TranscriptMutationAuthorityError {
    #[error("transcript mutation authority is unavailable")]
    Unavailable,
    #[error("transcript mutation request conflicts with an existing receipt")]
    IdempotencyConflict,
    #[error("transcript mutation authority returned an invalid receipt")]
    InvalidReceipt,
}

/// Persistent journal authority for transcript and review lifecycle writes.
/// Implementations must durably key receipts by `request_id`, atomically
/// commit a new receipt with the mutation, and return the original receipt for
/// an identical replay. Reusing a request ID with a different canonical digest
/// must return [`TranscriptMutationAuthorityError::IdempotencyConflict`].
pub trait TranscriptMutationAuthority: Send + Sync {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<TranscriptMutationReceipt>, TranscriptMutationAuthorityError>;

    fn commit(
        &self,
        request: &TranscriptMutationRequest,
    ) -> Result<TranscriptMutationCommit, TranscriptMutationAuthorityError>;
}

pub struct ReviewerCredential {
    fingerprint: Zeroizing<[u8; 32]>,
}

impl ReviewerCredential {
    pub fn new(opaque: &str) -> Result<Self, TranscriptError> {
        if opaque.len() > MAX_REVIEWER_CREDENTIAL_BYTES {
            Err(TranscriptError::ReviewerCredentialTooLarge)
        } else if opaque.trim().is_empty() {
            Err(TranscriptError::EmptyReviewerCredential)
        } else {
            Ok(Self {
                fingerprint: Zeroizing::new(reviewer_credential_fingerprint(opaque)),
            })
        }
    }

    pub fn matches_opaque(&self, candidate: &str) -> bool {
        if candidate.len() > MAX_REVIEWER_CREDENTIAL_BYTES {
            return false;
        }
        let candidate = Zeroizing::new(reviewer_credential_fingerprint(candidate));
        bool::from(self.fingerprint[..].ct_eq(&candidate[..]))
    }
}

fn reviewer_credential_fingerprint(opaque: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo-ark:reviewer-credential:v1\0");
    hasher.update(opaque.as_bytes());
    hasher.finalize().into()
}

impl fmt::Debug for ReviewerCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ReviewerCredential(REDACTED)")
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewerRole {
    Researcher,
    Caregiver,
    Subject,
    LocalAgent,
}

#[derive(Clone, Eq, PartialEq)]
pub struct ReviewerAuthorizationRequest {
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    action_digest: [u8; 32],
    action_at: DateTime<Utc>,
}

impl fmt::Debug for ReviewerAuthorizationRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReviewerAuthorizationRequest")
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("action_digest", &self.action_digest)
            .field("action_at", &self.action_at)
            .finish()
    }
}

impl ReviewerAuthorizationRequest {
    pub(crate) fn new(
        subject_id: SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        action_digest: [u8; 32],
        action_at: DateTime<Utc>,
    ) -> Self {
        Self {
            subject_id,
            session_id,
            turn_id,
            action_digest,
            action_at,
        }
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

    pub fn action_digest(&self) -> [u8; 32] {
        self.action_digest
    }

    pub fn action_at(&self) -> DateTime<Utc> {
        self.action_at
    }
}

#[derive(Eq, PartialEq)]
pub struct VerifiedReviewerAssertion {
    principal_id: Zeroizing<String>,
    role: ReviewerRole,
    auth_epoch: u64,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    action_digest: [u8; 32],
    issued_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
}

impl VerifiedReviewerAssertion {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        principal_id: impl Into<String>,
        role: ReviewerRole,
        auth_epoch: u64,
        subject_id: SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        action_digest: [u8; 32],
        issued_at: DateTime<Utc>,
        expires_at: DateTime<Utc>,
    ) -> Result<Self, ReviewerAuthenticationError> {
        let principal_id = Zeroizing::new(principal_id.into());
        if principal_id.trim().is_empty()
            || auth_epoch == 0
            || session_id.is_nil()
            || turn_id.is_nil()
            || expires_at <= issued_at
            || expires_at - issued_at > MAX_REVIEW_ASSERTION_LIFETIME
        {
            return Err(ReviewerAuthenticationError);
        }
        Ok(Self {
            principal_id,
            role,
            auth_epoch,
            subject_id,
            session_id,
            turn_id,
            action_digest,
            issued_at,
            expires_at,
        })
    }
}

impl fmt::Debug for VerifiedReviewerAssertion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("VerifiedReviewerAssertion(REDACTED)")
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
#[error("reviewer authentication provider failed")]
pub struct ReviewerAuthenticationError;

pub trait ReviewerAuthenticator: Send + Sync {
    fn authenticate(
        &self,
        credential: &ReviewerCredential,
        request: &ReviewerAuthorizationRequest,
    ) -> Result<VerifiedReviewerAssertion, ReviewerAuthenticationError>;
}

#[derive(Clone, Eq, PartialEq)]
pub struct ReviewerActorRef {
    principal_hash: [u8; 32],
    role: ReviewerRole,
    auth_epoch: u64,
}

impl ReviewerActorRef {
    pub fn principal_hash(&self) -> [u8; 32] {
        self.principal_hash
    }

    pub fn role(&self) -> ReviewerRole {
        self.role
    }

    pub fn auth_epoch(&self) -> u64 {
        self.auth_epoch
    }
}

impl fmt::Debug for ReviewerActorRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReviewerActorRef")
            .field("principal_hash", &"REDACTED")
            .field("role", &self.role)
            .field("auth_epoch", &self.auth_epoch)
            .finish()
    }
}

pub struct MachineTranscriptCommand {
    pub request_id: Uuid,
    pub subject_id: SubjectId,
    pub session_id: Uuid,
    pub turn_id: Uuid,
    pub text: String,
}

pub struct PendingTranscript {
    request_id: Uuid,
    mutation_id: Uuid,
    committed_at: DateTime<Utc>,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    text: Zeroizing<String>,
}

impl PendingTranscript {
    pub fn status(&self) -> TranscriptStatus {
        TranscriptStatus::Pending
    }
}

impl fmt::Debug for PendingTranscript {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PendingTranscript")
            .field("request_id", &self.request_id)
            .field("mutation_id", &self.mutation_id)
            .field("committed_at", &self.committed_at)
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("text", &"REDACTED")
            .finish()
    }
}

pub struct HumanTranscriptRevision {
    pub request_id: Uuid,
    pub parent_version_id: Uuid,
    pub reviewer_credential: ReviewerCredential,
    pub text: String,
}

struct MachineTranscriptRecord {
    request_id: Uuid,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    version_id: Uuid,
    created_at: DateTime<Utc>,
    text: String,
}

struct VerifiedHumanRevision {
    request_id: Uuid,
    version_id: Uuid,
    parent_version_id: Uuid,
    reviewer: ReviewerActorRef,
    reviewer_action_digest: [u8; 32],
    created_at: DateTime<Utc>,
    text: String,
}

pub struct TranscriptVersion {
    request_id: Uuid,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    version_id: Uuid,
    version_number: u64,
    parent_version_id: Option<Uuid>,
    parent_content_digest: Option<[u8; 32]>,
    content_digest: [u8; 32],
    reviewer: Option<ReviewerActorRef>,
    reviewer_action_digest: Option<[u8; 32]>,
    created_at: DateTime<Utc>,
    text: Zeroizing<String>,
}

impl TranscriptVersion {
    pub fn request_id(&self) -> Uuid {
        self.request_id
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

    pub fn version_id(&self) -> Uuid {
        self.version_id
    }

    pub fn version_number(&self) -> u64 {
        self.version_number
    }

    pub fn parent_version_id(&self) -> Option<Uuid> {
        self.parent_version_id
    }

    pub fn parent_content_digest(&self) -> Option<[u8; 32]> {
        self.parent_content_digest
    }

    pub fn content_digest(&self) -> [u8; 32] {
        self.content_digest
    }

    pub fn reviewer(&self) -> Option<&ReviewerActorRef> {
        self.reviewer.as_ref()
    }

    pub fn reviewer_action_digest(&self) -> Option<[u8; 32]> {
        self.reviewer_action_digest
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub fn text(&self) -> &str {
        &self.text
    }
}

impl fmt::Debug for TranscriptVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TranscriptVersion")
            .field("request_id", &self.request_id)
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("version_id", &self.version_id)
            .field("version_number", &self.version_number)
            .field("parent_version_id", &self.parent_version_id)
            .field("parent_content_digest", &self.parent_content_digest)
            .field("content_digest", &self.content_digest)
            .field("reviewer", &self.reviewer)
            .field("reviewer_action_digest", &"REDACTED")
            .field("created_at", &self.created_at)
            .field("text", &"REDACTED")
            .finish()
    }
}

/// An in-memory append-only aggregate and persistence contract. Durable stores
/// must append each accepted version; this type does not claim database
/// persistence and intentionally exposes no overwrite command.
pub struct TranscriptAggregate {
    versions: Vec<TranscriptVersion>,
    status: TranscriptStatus,
}

impl TranscriptAggregate {
    fn new(input: MachineTranscriptRecord) -> Result<Self, TranscriptError> {
        if input.session_id.is_nil() || input.turn_id.is_nil() || input.version_id.is_nil() {
            return Err(TranscriptError::InvalidIdentity);
        }
        if input.text.trim().is_empty() {
            return Err(TranscriptError::EmptyTranscript);
        }
        let content_digest = digest(&input.text);
        Ok(Self {
            versions: vec![TranscriptVersion {
                request_id: input.request_id,
                subject_id: input.subject_id,
                session_id: input.session_id,
                turn_id: input.turn_id,
                version_id: input.version_id,
                version_number: 1,
                parent_version_id: None,
                parent_content_digest: None,
                content_digest,
                reviewer: None,
                reviewer_action_digest: None,
                created_at: input.created_at,
                text: Zeroizing::new(input.text),
            }],
            status: TranscriptStatus::MachineDraft,
        })
    }

    fn apply_human_revision(
        &mut self,
        revision: VerifiedHumanRevision,
    ) -> Result<&TranscriptVersion, TranscriptError> {
        if revision.version_id.is_nil() {
            return Err(TranscriptError::InvalidIdentity);
        }
        if revision.text.trim().is_empty() {
            return Err(TranscriptError::EmptyTranscript);
        }
        if self
            .versions
            .iter()
            .any(|version| version.version_id == revision.version_id)
        {
            return Err(TranscriptError::DuplicateVersionId);
        }
        let current = self.current();
        if revision.parent_version_id != current.version_id {
            return Err(TranscriptError::InvalidParentVersion);
        }
        if revision.created_at <= current.created_at {
            return Err(TranscriptError::NonMonotonicTimestamp);
        }
        let next = TranscriptVersion {
            request_id: revision.request_id,
            subject_id: current.subject_id.clone(),
            session_id: current.session_id,
            turn_id: current.turn_id,
            version_id: revision.version_id,
            version_number: current.version_number + 1,
            parent_version_id: Some(current.version_id),
            parent_content_digest: Some(current.content_digest),
            content_digest: digest(&revision.text),
            reviewer: Some(revision.reviewer),
            reviewer_action_digest: Some(revision.reviewer_action_digest),
            created_at: revision.created_at,
            text: Zeroizing::new(revision.text),
        };
        self.versions.push(next);
        Ok(self.current())
    }

    pub fn original(&self) -> &TranscriptVersion {
        &self.versions[0]
    }

    pub fn current(&self) -> &TranscriptVersion {
        self.versions
            .last()
            .expect("a transcript aggregate always has its original version")
    }

    pub fn versions(&self) -> &[TranscriptVersion] {
        &self.versions
    }

    pub fn status(&self) -> TranscriptStatus {
        self.status
    }
}

pub struct TranscriptRevisionForRedaction {
    pub(crate) subject_id: SubjectId,
    pub(crate) session_id: Uuid,
    pub(crate) turn_id: Uuid,
    pub(crate) source_version_id: Uuid,
    pub(crate) source_revision: u64,
    pub(crate) source_content_digest: [u8; 32],
    pub(crate) text: Zeroizing<String>,
}

impl TranscriptRevisionForRedaction {
    pub fn source_version_id(&self) -> Uuid {
        self.source_version_id
    }

    pub fn source_revision(&self) -> u64 {
        self.source_revision
    }

    pub fn source_content_digest(&self) -> [u8; 32] {
        self.source_content_digest
    }
}

impl fmt::Debug for TranscriptRevisionForRedaction {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TranscriptRevisionForRedaction")
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("source_version_id", &self.source_version_id)
            .field("source_revision", &self.source_revision)
            .field("source_content_digest", &self.source_content_digest)
            .field("text", &"REDACTED")
            .finish()
    }
}

/// Trusted composition root for transcript mutation. Reviewer authentication
/// and the persistent mutation journal are fixed at composition time.
pub struct TranscriptService {
    authenticator: Arc<dyn ReviewerAuthenticator>,
    mutation_authority: Arc<dyn TranscriptMutationAuthority>,
}

impl TranscriptService {
    pub fn new(
        authenticator: Arc<dyn ReviewerAuthenticator>,
        mutation_authority: Arc<dyn TranscriptMutationAuthority>,
    ) -> Self {
        Self {
            authenticator,
            mutation_authority,
        }
    }

    /// Creates the real pending lifecycle value. Durable orchestration must
    /// persist this state before consuming it into a machine draft.
    pub fn begin_transcript(
        &self,
        command: MachineTranscriptCommand,
    ) -> Result<PendingTranscript, TranscriptError> {
        if command.text.len() > crate::MAX_TRANSCRIPT_BYTES {
            return Err(TranscriptError::TranscriptTooLarge);
        }
        if command.request_id.is_nil() {
            return Err(TranscriptError::InvalidRequestIdentity);
        }
        if command.session_id.is_nil() || command.turn_id.is_nil() {
            return Err(TranscriptError::InvalidIdentity);
        }
        if command.text.trim().is_empty() {
            return Err(TranscriptError::EmptyTranscript);
        }
        let mutation_request = TranscriptMutationRequest::new(
            command.request_id,
            TranscriptMutationAction::Pending,
            command.subject_id.clone(),
            command.session_id,
            command.turn_id,
            pending_action_digest(&command),
        );
        let receipt = self.resolve_mutation(&mutation_request)?;
        Ok(PendingTranscript {
            request_id: command.request_id,
            mutation_id: receipt.mutation_id,
            committed_at: receipt.committed_at,
            subject_id: command.subject_id,
            session_id: command.session_id,
            turn_id: command.turn_id,
            text: Zeroizing::new(command.text),
        })
    }

    pub fn create_machine_draft(
        &self,
        pending: PendingTranscript,
        request_id: Uuid,
    ) -> Result<TranscriptAggregate, TranscriptError> {
        if pending.text.len() > crate::MAX_TRANSCRIPT_BYTES {
            return Err(TranscriptError::TranscriptTooLarge);
        }
        if request_id.is_nil() {
            return Err(TranscriptError::InvalidRequestIdentity);
        }
        let mutation_request = TranscriptMutationRequest::new(
            request_id,
            TranscriptMutationAction::MachineDraft,
            pending.subject_id.clone(),
            pending.session_id,
            pending.turn_id,
            machine_draft_action_digest(&pending, request_id),
        );
        let receipt = self.resolve_mutation(&mutation_request)?;
        TranscriptAggregate::new(MachineTranscriptRecord {
            request_id,
            subject_id: pending.subject_id,
            session_id: pending.session_id,
            turn_id: pending.turn_id,
            version_id: receipt.mutation_id,
            created_at: receipt.committed_at,
            text: pending.text.to_string(),
        })
    }

    pub fn append_human_revision<'a>(
        &self,
        transcript: &'a mut TranscriptAggregate,
        revision: HumanTranscriptRevision,
    ) -> Result<&'a TranscriptVersion, TranscriptError> {
        if revision.text.len() > crate::MAX_TRANSCRIPT_BYTES {
            return Err(TranscriptError::TranscriptTooLarge);
        }
        if revision.request_id.is_nil() {
            return Err(TranscriptError::InvalidRequestIdentity);
        }
        if revision.text.trim().is_empty() {
            return Err(TranscriptError::EmptyTranscript);
        }
        let Some(parent) = transcript
            .versions
            .iter()
            .find(|version| version.version_id == revision.parent_version_id)
        else {
            return Err(TranscriptError::InvalidParentVersion);
        };
        let authorization_digest =
            revision_authorization_digest(parent, revision.request_id, &revision.text);
        let existing = transcript
            .versions
            .iter()
            .position(|version| version.request_id == revision.request_id);
        if existing.is_none() && revision.parent_version_id != transcript.current().version_id {
            return Err(TranscriptError::InvalidParentVersion);
        }
        let action_at = Utc::now();
        let authorization = ReviewerAuthorizationRequest::new(
            parent.subject_id.clone(),
            parent.session_id,
            parent.turn_id,
            authorization_digest,
            action_at,
        );
        let reviewer = authorize_reviewer(
            self.authenticator.as_ref(),
            &revision.reviewer_credential,
            &authorization,
        )
        .map_err(map_transcript_authorization_error)?;
        let action_digest =
            revision_action_digest(parent, revision.request_id, &revision.text, &reviewer);
        let mutation_request = TranscriptMutationRequest::new(
            revision.request_id,
            TranscriptMutationAction::HumanRevision,
            parent.subject_id.clone(),
            parent.session_id,
            parent.turn_id,
            action_digest,
        );
        let receipt = self.resolve_mutation(&mutation_request)?;
        if let Some(index) = existing {
            let version = &transcript.versions[index];
            if version.version_id != receipt.mutation_id
                || version.parent_version_id != Some(revision.parent_version_id)
                || version.content_digest != digest(&revision.text)
                || version.reviewer.as_ref() != Some(&reviewer)
                || version.reviewer_action_digest != Some(action_digest)
            {
                return Err(TranscriptError::IdempotencyConflict);
            }
            return Ok(version);
        }
        if receipt.committed_at <= *transcript.current().created_at() {
            return Err(TranscriptError::NonMonotonicTimestamp);
        }
        transcript.apply_human_revision(VerifiedHumanRevision {
            request_id: revision.request_id,
            version_id: receipt.mutation_id,
            parent_version_id: revision.parent_version_id,
            reviewer,
            reviewer_action_digest: action_digest,
            created_at: receipt.committed_at,
            text: revision.text,
        })
    }

    pub fn latest_for_redaction(
        &self,
        transcript: &TranscriptAggregate,
    ) -> Result<TranscriptRevisionForRedaction, TranscriptError> {
        let current = transcript.current();
        if current.text.len() > crate::MAX_TRANSCRIPT_BYTES {
            return Err(TranscriptError::TranscriptTooLarge);
        }
        Ok(TranscriptRevisionForRedaction {
            subject_id: current.subject_id.clone(),
            session_id: current.session_id,
            turn_id: current.turn_id,
            source_version_id: current.version_id,
            source_revision: current.version_number,
            source_content_digest: current.content_digest,
            text: Zeroizing::new(current.text.to_string()),
        })
    }

    fn resolve_mutation(
        &self,
        request: &TranscriptMutationRequest,
    ) -> Result<TranscriptMutationReceipt, TranscriptError> {
        if let Some(receipt) = self
            .mutation_authority
            .lookup(&request.subject_id, request.request_id)
            .map_err(map_mutation_authority_error)?
        {
            validate_mutation_receipt(request, &receipt)?;
            return Ok(receipt);
        }
        let commit = self
            .mutation_authority
            .commit(request)
            .map_err(map_mutation_authority_error)?;
        validate_mutation_receipt(request, commit.receipt())?;
        Ok(commit.receipt)
    }
}

impl fmt::Debug for TranscriptService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("TranscriptService(REDACTED)")
    }
}

impl fmt::Debug for TranscriptAggregate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TranscriptAggregate")
            .field("version_count", &self.versions.len())
            .field("status", &self.status)
            .field("content", &"REDACTED")
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum TranscriptError {
    #[error("transcript identity is invalid")]
    InvalidIdentity,
    #[error("transcript request identity is invalid")]
    InvalidRequestIdentity,
    #[error("transcript content must not be empty")]
    EmptyTranscript,
    #[error("transcript exceeds the redaction size limit")]
    TranscriptTooLarge,
    #[error("authenticated reviewer must not be empty")]
    EmptyReviewerCredential,
    #[error("reviewer credential exceeds the authentication size limit")]
    ReviewerCredentialTooLarge,
    #[error("reviewer authentication failed")]
    ReviewerAuthenticationFailed,
    #[error("reviewer role is not permitted")]
    ReviewerRoleForbidden,
    #[error("reviewer assertion does not bind the requested action")]
    ReviewerAssertionMismatch,
    #[error("reviewer assertion is outside its validity window")]
    ReviewerAssertionExpired,
    #[error("transcript version id already exists")]
    DuplicateVersionId,
    #[error("transcript request conflicts with a prior mutation")]
    IdempotencyConflict,
    #[error("transcript mutation authority failed")]
    MutationAuthorityFailed,
    #[error("transcript parent must be the current version")]
    InvalidParentVersion,
    #[error("transcript revision timestamp must advance")]
    NonMonotonicTimestamp,
}

fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ReviewerAuthorizationFailure {
    Provider,
    RoleForbidden,
    Mismatch,
    Expired,
}

pub(crate) fn authorize_reviewer(
    authenticator: &dyn ReviewerAuthenticator,
    credential: &ReviewerCredential,
    request: &ReviewerAuthorizationRequest,
) -> Result<ReviewerActorRef, ReviewerAuthorizationFailure> {
    let assertion = authenticator
        .authenticate(credential, request)
        .map_err(|_| ReviewerAuthorizationFailure::Provider)?;
    if !matches!(
        assertion.role,
        ReviewerRole::Researcher | ReviewerRole::Caregiver
    ) {
        return Err(ReviewerAuthorizationFailure::RoleForbidden);
    }
    if assertion.subject_id != request.subject_id
        || assertion.session_id != request.session_id
        || assertion.turn_id != request.turn_id
        || assertion.action_digest != request.action_digest
    {
        return Err(ReviewerAuthorizationFailure::Mismatch);
    }
    if assertion.issued_at > request.action_at || request.action_at >= assertion.expires_at {
        return Err(ReviewerAuthorizationFailure::Expired);
    }
    Ok(ReviewerActorRef {
        principal_hash: reviewer_principal_hash(&assertion.principal_id),
        role: assertion.role,
        auth_epoch: assertion.auth_epoch,
    })
}

pub(crate) fn reviewer_principal_hash(principal_id: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-principal-hash/v1");
    update_digest_field(&mut hasher, principal_id.as_bytes());
    hasher.finalize().into()
}

fn pending_action_digest(command: &MachineTranscriptCommand) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/transcript-mutation/pending/v1");
    update_digest_field(&mut hasher, command.request_id.as_bytes());
    update_digest_field(&mut hasher, command.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, command.session_id.as_bytes());
    update_digest_field(&mut hasher, command.turn_id.as_bytes());
    update_digest_field(&mut hasher, &digest(&command.text));
    hasher.finalize().into()
}

fn machine_draft_action_digest(pending: &PendingTranscript, request_id: Uuid) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/transcript-mutation/machine-draft/v1");
    update_digest_field(&mut hasher, request_id.as_bytes());
    update_digest_field(&mut hasher, pending.request_id.as_bytes());
    update_digest_field(&mut hasher, pending.mutation_id.as_bytes());
    update_digest_field(&mut hasher, pending.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, pending.session_id.as_bytes());
    update_digest_field(&mut hasher, pending.turn_id.as_bytes());
    update_digest_field(&mut hasher, &digest(&pending.text));
    hasher.finalize().into()
}

fn revision_authorization_digest(
    parent: &TranscriptVersion,
    request_id: Uuid,
    text: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-authorization/transcript-revision/v1");
    update_digest_field(&mut hasher, request_id.as_bytes());
    update_digest_field(&mut hasher, parent.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, parent.session_id.as_bytes());
    update_digest_field(&mut hasher, parent.turn_id.as_bytes());
    update_digest_field(&mut hasher, parent.version_id.as_bytes());
    update_digest_field(&mut hasher, &parent.content_digest);
    update_digest_field(&mut hasher, &digest(text));
    hasher.finalize().into()
}

fn revision_action_digest(
    parent: &TranscriptVersion,
    request_id: Uuid,
    text: &str,
    reviewer: &ReviewerActorRef,
) -> [u8; 32] {
    let authorization_digest = revision_authorization_digest(parent, request_id, text);
    let role_tag: &[u8] = match reviewer.role {
        ReviewerRole::Researcher => b"researcher",
        ReviewerRole::Caregiver => b"caregiver",
        ReviewerRole::Subject => b"subject",
        ReviewerRole::LocalAgent => b"local-agent",
    };
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-action/transcript-revision/v2");
    update_digest_field(&mut hasher, &authorization_digest);
    update_digest_field(&mut hasher, &reviewer.principal_hash);
    update_digest_field(&mut hasher, role_tag);
    update_digest_field(&mut hasher, &reviewer.auth_epoch.to_be_bytes());
    hasher.finalize().into()
}

fn validate_mutation_receipt(
    request: &TranscriptMutationRequest,
    receipt: &TranscriptMutationReceipt,
) -> Result<(), TranscriptError> {
    if receipt.request_id != request.request_id {
        return Err(TranscriptError::MutationAuthorityFailed);
    }
    if receipt.action != request.action
        || receipt.subject_id != request.subject_id
        || receipt.session_id != request.session_id
        || receipt.turn_id != request.turn_id
        || receipt.canonical_digest != request.canonical_digest
    {
        return Err(TranscriptError::IdempotencyConflict);
    }
    Ok(())
}

fn map_mutation_authority_error(error: TranscriptMutationAuthorityError) -> TranscriptError {
    match error {
        TranscriptMutationAuthorityError::IdempotencyConflict => {
            TranscriptError::IdempotencyConflict
        }
        TranscriptMutationAuthorityError::Unavailable
        | TranscriptMutationAuthorityError::InvalidReceipt => {
            TranscriptError::MutationAuthorityFailed
        }
    }
}

fn map_transcript_authorization_error(failure: ReviewerAuthorizationFailure) -> TranscriptError {
    match failure {
        ReviewerAuthorizationFailure::Provider => TranscriptError::ReviewerAuthenticationFailed,
        ReviewerAuthorizationFailure::RoleForbidden => TranscriptError::ReviewerRoleForbidden,
        ReviewerAuthorizationFailure::Mismatch => TranscriptError::ReviewerAssertionMismatch,
        ReviewerAuthorizationFailure::Expired => TranscriptError::ReviewerAssertionExpired,
    }
}

pub(crate) fn update_digest_field(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

#[cfg(test)]
mod tests {
    use chrono::Duration;

    use super::*;

    #[test]
    fn reviewer_authorization_request_debug_redacts_subject_bindings() {
        let request = ReviewerAuthorizationRequest::new(
            SubjectId::parse("synthetic-subject").unwrap(),
            Uuid::from_u128(0x201),
            Uuid::from_u128(0x202),
            [0x33; 32],
            Utc::now(),
        );

        let debug = format!("{request:?}");

        assert!(!debug.contains("synthetic-subject"));
        assert!(!debug.contains(&Uuid::from_u128(0x201).to_string()));
        assert!(!debug.contains(&Uuid::from_u128(0x202).to_string()));
    }

    #[test]
    fn verified_reviewer_assertion_debug_redacts_every_binding() {
        let now = Utc::now();
        let assertion = VerifiedReviewerAssertion::new(
            "synthetic-reviewer",
            ReviewerRole::Researcher,
            7,
            SubjectId::parse("synthetic-subject").unwrap(),
            Uuid::from_u128(0x201),
            Uuid::from_u128(0x202),
            [0x33; 32],
            now,
            now + Duration::seconds(30),
        )
        .unwrap();

        let debug = format!("{assertion:?}");

        assert!(!debug.contains("synthetic-reviewer"));
        assert!(!debug.contains("synthetic-subject"));
        assert!(!debug.contains(&Uuid::from_u128(0x201).to_string()));
        assert!(!debug.contains(&Uuid::from_u128(0x202).to_string()));
        assert!(!debug.contains("51, 51, 51"));
    }
}
