//! Versioned transcript redaction primitives.
//!
//! V1 PII detection uses deterministic privacy-protection rules for Chinese
//! mobile numbers, checksum-valid PRC identity numbers, Luhn-valid bank card
//! numbers, contextual detailed addresses, email addresses, and conservative
//! relationship-context third-party names. These rules are neither general
//! named-entity recognition nor medical or identity diagnosis. Unrecognized
//! formats must remain pending human review rather than being treated as safe.

mod pii;
mod pipeline;
mod transcript;

pub use pii::{PiiCategory, RedactionFinding, RestrictedRawCiphertext};
pub use pipeline::{
    ApprovalCommand, ApprovedTurn, ContentOrigin, MAX_FINDINGS_PER_TURN, MAX_TRANSCRIPT_BYTES,
    MemoryCandidate, RedactedArtifact, RedactedArtifactMetadata, RedactedArtifactStorageCodec,
    RedactionArtifactAllocation, RedactionArtifactAuthority, RedactionArtifactRequest,
    RedactionAuthorityError, RedactionError, RedactionPipeline, ReviewApprovalAuthority,
    ReviewApprovalAuthorityError, ReviewApprovalRecord, ReviewApprovalRequest,
    ReviewApprovalStorageCodec, ReviewError, ReviewService, ReviewWorkflow, StorageCodecError,
    TurnAcceptedEventType, TurnAcceptedForMemoryEvent,
};
pub use transcript::{
    HumanTranscriptRevision, MAX_REVIEWER_CREDENTIAL_BYTES, MachineTranscriptCommand,
    PendingTranscript, ReviewerActorRef, ReviewerAuthenticationError, ReviewerAuthenticator,
    ReviewerAuthorizationRequest, ReviewerCredential, ReviewerRole, TranscriptAggregate,
    TranscriptError, TranscriptMutationAction, TranscriptMutationAuthority,
    TranscriptMutationAuthorityError, TranscriptMutationCommit, TranscriptMutationReceipt,
    TranscriptMutationRequest, TranscriptRevisionForRedaction, TranscriptService, TranscriptStatus,
    TranscriptVersion, VerifiedReviewerAssertion,
};
