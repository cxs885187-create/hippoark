#[path = "support/transcript.rs"]
mod support;

use hippo_domain::SubjectId;
use hippo_redaction::{
    HumanTranscriptRevision, MAX_REVIEWER_CREDENTIAL_BYTES, MAX_TRANSCRIPT_BYTES,
    MachineTranscriptCommand, ReviewerCredential, ReviewerRole, TranscriptAggregate,
    TranscriptError, TranscriptMutationAuthority, TranscriptService, TranscriptStatus,
    VerifiedReviewerAssertion,
};
use sha2::{Digest, Sha256};
use support::{
    DRAFT_REQUEST, PENDING_REQUEST, REVISION_REQUEST, SESSION, SUBJECT,
    SyntheticReviewerAuthenticator, TURN, mutation_authority, reviewer_authority,
};
use uuid::Uuid;

const ORIGINAL: &str = "今天在公园散步。";
const REVISION: &str = "今天上午在公园散步。";

#[test]
fn human_revision_appends_without_overwriting_the_machine_original() {
    let service = transcript_service();
    let mut transcript = machine_transcript(&service);
    let original_digest = transcript.original().content_digest();
    let original_id = transcript.original().version_id();

    service
        .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
        .unwrap();

    assert_eq!(transcript.versions().len(), 2);
    assert!(transcript.original().text() == ORIGINAL);
    assert!(transcript.current().text() == REVISION);
    assert_eq!(transcript.original().version_number(), 1);
    assert_eq!(transcript.current().version_number(), 2);
    assert_eq!(transcript.current().parent_version_id(), Some(original_id));
    assert_eq!(
        transcript.current().parent_content_digest(),
        Some(original_digest)
    );
    assert_eq!(transcript.status(), TranscriptStatus::MachineDraft);
}

#[test]
fn every_version_remains_bound_to_the_same_subject_session_and_turn() {
    let service = transcript_service();
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();
    service
        .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
        .unwrap();

    for version in transcript.versions() {
        assert_eq!(version.subject_id().as_str(), SUBJECT);
        assert_eq!(version.session_id(), SESSION);
        assert_eq!(version.turn_id(), TURN);
    }
    assert!(transcript.original().reviewer().is_none());
    assert_ne!(
        transcript.current().reviewer().unwrap().principal_hash(),
        [0; 32]
    );
    assert_ne!(
        transcript.current().reviewer_action_digest().unwrap(),
        [0; 32]
    );
    assert!(!format!("{:?}", transcript.current()).contains(REVISION));
    assert!(!format!("{:?}", transcript.current().reviewer()).contains("synthetic-reviewer"));
}

#[test]
fn transcript_version_debug_redacts_linkable_bindings() {
    let service = transcript_service();
    let transcript = machine_transcript(&service);

    let debug = format!("{:?}", transcript.current());

    assert!(!debug.contains(SUBJECT));
    assert!(!debug.contains(&SESSION.to_string()));
    assert!(!debug.contains(&TURN.to_string()));
    assert!(!debug.contains(ORIGINAL));
    assert!(debug.contains("TranscriptVersion"));
}

#[test]
fn invalid_append_commands_leave_the_aggregate_unchanged() {
    let service = transcript_service();
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();
    service
        .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
        .unwrap();
    let count = transcript.versions().len();
    let digest = transcript.current().content_digest();

    let mut stale_revision = human_revision(original_id, "陈旧父版本");
    stale_revision.request_id = Uuid::from_u128(0x509);
    let stale_parent = service
        .append_human_revision(&mut transcript, stale_revision)
        .unwrap_err();
    assert_eq!(stale_parent, TranscriptError::InvalidParentVersion);
    assert_eq!(transcript.current().content_digest(), digest);
    assert_eq!(transcript.versions().len(), count);
}

#[test]
fn nil_ids_empty_content_and_empty_reviewer_are_rejected() {
    let service = transcript_service();
    let mut input = machine_command();
    input.session_id = Uuid::nil();
    assert_eq!(
        service.begin_transcript(input).unwrap_err(),
        TranscriptError::InvalidIdentity
    );

    let mut input = machine_command();
    input.text.clear();
    assert_eq!(
        service.begin_transcript(input).unwrap_err(),
        TranscriptError::EmptyTranscript
    );
    assert_eq!(
        ReviewerCredential::new("  ").unwrap_err(),
        TranscriptError::EmptyReviewerCredential
    );
}

#[test]
fn reviewer_authentication_failure_or_empty_identity_never_appends() {
    let failing = SyntheticReviewerAuthenticator::default();
    let service = TranscriptService::new(std::sync::Arc::new(failing), mutation_authority());
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();

    assert_eq!(
        service
            .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
            .unwrap_err(),
        TranscriptError::ReviewerAuthenticationFailed
    );
    assert_eq!(transcript.versions().len(), 1);

    let wrong_binding = SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        "synthetic-reviewer",
        ReviewerRole::Researcher,
    )
    .with_request_binding(false);
    let service = TranscriptService::new(std::sync::Arc::new(wrong_binding), mutation_authority());
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();
    assert_eq!(
        service
            .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
            .unwrap_err(),
        TranscriptError::ReviewerAssertionMismatch
    );
    assert_eq!(transcript.versions().len(), 1);

    let forbidden_role = SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        "synthetic-local-agent",
        ReviewerRole::LocalAgent,
    );
    let service = TranscriptService::new(std::sync::Arc::new(forbidden_role), mutation_authority());
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();
    assert_eq!(
        service
            .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
            .unwrap_err(),
        TranscriptError::ReviewerRoleForbidden
    );
    assert_eq!(transcript.versions().len(), 1);
}

#[test]
fn reviewer_credential_supports_matching_without_exposing_its_value() {
    const SECRET: &str = "synthetic-reviewer-secret";
    let credential = ReviewerCredential::new(SECRET).unwrap();

    assert!(credential.matches_opaque(SECRET));
    assert!(!credential.matches_opaque("synthetic-wrong-secret"));
    assert_eq!(format!("{credential:?}"), "ReviewerCredential(REDACTED)");
    assert!(!format!("{credential:?}").contains(SECRET));

    let source = include_str!("../src/transcript.rs");
    assert!(!source.contains("pub fn as_opaque"));
}

#[test]
fn reviewer_credential_enforces_its_utf8_byte_limit_before_hashing() {
    let prefix = "synthetic-reviewer-credential-";
    let boundary = format!(
        "{prefix}{}",
        "x".repeat(MAX_REVIEWER_CREDENTIAL_BYTES - prefix.len())
    );
    let oversized = format!("{boundary}x");

    let credential = ReviewerCredential::new(&boundary).unwrap();
    assert!(credential.matches_opaque(&boundary));
    assert_eq!(
        ReviewerCredential::new(&oversized).unwrap_err(),
        TranscriptError::ReviewerCredentialTooLarge
    );
    assert!(!credential.matches_opaque(&oversized));
    assert_eq!(
        ReviewerCredential::new("  ").unwrap_err(),
        TranscriptError::EmptyReviewerCredential
    );

    let source = include_str!("../src/transcript.rs");
    assert!(source.contains("request-body ingress"));
}

#[test]
fn verified_reviewer_assertion_zeroizes_its_transient_principal() {
    const PRINCIPAL: &str = "synthetic-zeroized-reviewer";
    let issued_at = chrono::Utc::now();
    let assertion = VerifiedReviewerAssertion::new(
        PRINCIPAL,
        ReviewerRole::Researcher,
        7,
        SubjectId::parse(SUBJECT).unwrap(),
        SESSION,
        TURN,
        [0x5a; 32],
        issued_at,
        issued_at + chrono::Duration::seconds(60),
    )
    .unwrap();

    assert_eq!(
        format!("{assertion:?}"),
        "VerifiedReviewerAssertion(REDACTED)"
    );
    assert!(!format!("{assertion:?}").contains(PRINCIPAL));

    let authenticator = SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        PRINCIPAL,
        ReviewerRole::Researcher,
    );
    let service = TranscriptService::new(std::sync::Arc::new(authenticator), mutation_authority());
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();
    service
        .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
        .unwrap();

    let mut expected_hash = Sha256::new();
    expected_hash.update(b"hippo/reviewer-principal-hash/v1");
    expected_hash.update((PRINCIPAL.len() as u64).to_be_bytes());
    expected_hash.update(PRINCIPAL.as_bytes());
    let expected_hash: [u8; 32] = expected_hash.finalize().into();
    assert_eq!(
        transcript.current().reviewer().unwrap().principal_hash(),
        expected_hash
    );

    let source = include_str!("../src/transcript.rs");
    let struct_start = source.find("pub struct VerifiedReviewerAssertion").unwrap();
    let struct_end = struct_start + source[struct_start..].find("\n}\n").unwrap();
    let declaration = &source[struct_start..struct_end];
    let derive = source[..struct_start]
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap();
    assert!(declaration.contains("principal_id: Zeroizing<String>"));
    assert_eq!(derive.trim(), "#[derive(Eq, PartialEq)]");
    assert!(!declaration.contains("#[serde"));
    assert!(!source.contains("pub fn principal_id("));
}

#[test]
fn synthetic_reviewer_authenticator_is_default_deny_and_credential_allowlisted() {
    let journal = mutation_authority();
    let denied = TranscriptService::new(
        std::sync::Arc::new(SyntheticReviewerAuthenticator::default()),
        journal.clone(),
    );
    let mut transcript = machine_transcript(&denied);
    let parent = transcript.current().version_id();
    assert_eq!(
        denied
            .append_human_revision(&mut transcript, human_revision(parent, REVISION))
            .unwrap_err(),
        TranscriptError::ReviewerAuthenticationFailed
    );

    let allowed = TranscriptService::new(
        std::sync::Arc::new(SyntheticReviewerAuthenticator::allow(
            "synthetic-credential",
            "synthetic-reviewer",
            ReviewerRole::Researcher,
        )),
        journal,
    );
    let mut unknown = human_revision(parent, REVISION);
    unknown.reviewer_credential =
        ReviewerCredential::new("synthetic-unconfigured-credential").unwrap();
    assert_eq!(
        allowed
            .append_human_revision(&mut transcript, unknown)
            .unwrap_err(),
        TranscriptError::ReviewerAuthenticationFailed
    );
    allowed
        .append_human_revision(&mut transcript, human_revision(parent, REVISION))
        .unwrap();
}

#[test]
fn public_api_does_not_accept_per_call_authority_ids_or_timestamps() {
    let source = include_str!("../src/transcript.rs");
    assert!(!source.contains("pub fn append_human_revision(\n        &mut self"));
    assert!(!source.contains("pub version_id:"));
    assert!(!source.contains("pub created_at:"));
    assert!(source.contains("authenticator: Arc<dyn ReviewerAuthenticator>"));
    assert!(!source.contains("pub fn principal_id(&self)"));
    assert!(!source.contains("struct ReviewerActorRef {\n    principal_id: String"));
    assert!(!source.contains("pub text: String,\n}\n\npub struct TranscriptRevisionForRedaction"));
}

#[test]
fn redaction_source_is_issued_from_the_latest_immutable_revision() {
    let service = transcript_service();
    let mut transcript = machine_transcript(&service);
    let original_id = transcript.original().version_id();
    service
        .append_human_revision(&mut transcript, human_revision(original_id, REVISION))
        .unwrap();

    let source = service.latest_for_redaction(&transcript).unwrap();

    assert_eq!(
        source.source_version_id(),
        transcript.current().version_id()
    );
    assert_eq!(
        source.source_revision(),
        transcript.current().version_number()
    );
    assert_eq!(
        source.source_content_digest(),
        transcript.current().content_digest()
    );
    assert!(!format!("{source:?}").contains(REVISION));
}

#[test]
fn oversized_machine_and_human_text_is_rejected_before_redaction_copy() {
    let journal = mutation_authority();
    let service = TranscriptService::new(reviewer_authority(), journal.clone());
    let mut machine = machine_command();
    machine.text = "x".repeat(MAX_TRANSCRIPT_BYTES + 1);
    assert_eq!(
        service.begin_transcript(machine).unwrap_err(),
        TranscriptError::TranscriptTooLarge
    );
    assert_eq!(journal.commit_count(), 0);

    let mut transcript = machine_transcript(&service);
    let parent = transcript.current().version_id();
    assert_eq!(
        service
            .append_human_revision(
                &mut transcript,
                human_revision(parent, &"x".repeat(MAX_TRANSCRIPT_BYTES + 1)),
            )
            .unwrap_err(),
        TranscriptError::TranscriptTooLarge
    );
    assert_eq!(transcript.versions().len(), 1);
}

#[test]
fn mutation_receipts_are_idempotent_and_survive_service_rebuild() {
    let journal = mutation_authority();
    let first_service = TranscriptService::new(reviewer_authority(), journal.clone());
    let mut transcript = machine_transcript(&first_service);
    let parent = transcript.current().version_id();
    let first = first_service
        .append_human_revision(&mut transcript, human_revision(parent, REVISION))
        .unwrap()
        .version_id();
    assert_eq!(journal.commit_count(), 3);

    let rebuilt_service = TranscriptService::new(reviewer_authority(), journal.clone());
    let replayed = rebuilt_service
        .append_human_revision(&mut transcript, human_revision(parent, REVISION))
        .unwrap()
        .version_id();
    assert_eq!(replayed, first);
    assert_eq!(transcript.versions().len(), 2);
    assert_eq!(journal.commit_count(), 3);

    assert_eq!(
        rebuilt_service
            .append_human_revision(
                &mut transcript,
                human_revision(parent, "同一请求的冲突虚构文本。"),
            )
            .unwrap_err(),
        TranscriptError::IdempotencyConflict
    );
    assert_eq!(transcript.versions().len(), 2);
}

#[test]
fn mutation_receipt_lookup_is_subject_scoped_and_global_request_reuse_conflicts() {
    let journal = mutation_authority();
    let service = TranscriptService::new(reviewer_authority(), journal.clone());
    let subject_a = SubjectId::parse(SUBJECT).unwrap();
    let subject_b = SubjectId::parse("synthetic-subject-redaction-b").unwrap();

    service.begin_transcript(machine_command()).unwrap();
    assert!(
        journal
            .lookup(&subject_a, PENDING_REQUEST)
            .unwrap()
            .is_some()
    );
    assert!(
        journal
            .lookup(&subject_b, PENDING_REQUEST)
            .unwrap()
            .is_none()
    );

    service.begin_transcript(machine_command()).unwrap();
    assert_eq!(journal.commit_count(), 1);

    let mut cross_subject = machine_command();
    cross_subject.subject_id = subject_b;
    assert_eq!(
        service.begin_transcript(cross_subject).unwrap_err(),
        TranscriptError::IdempotencyConflict
    );
    assert_eq!(journal.commit_count(), 1);
}

#[test]
fn human_revision_replay_is_owned_by_the_original_reviewer() {
    let journal = mutation_authority();
    let first_service = TranscriptService::new(reviewer_authority(), journal.clone());
    let mut transcript = machine_transcript(&first_service);
    let parent = transcript.current().version_id();
    first_service
        .append_human_revision(&mut transcript, human_revision(parent, REVISION))
        .unwrap();
    let original_reviewer = transcript.current().reviewer().unwrap().clone();
    let original_action_digest = transcript.current().reviewer_action_digest().unwrap();

    let other_reviewer = SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        "synthetic-other-reviewer",
        ReviewerRole::Researcher,
    );
    let rebuilt = TranscriptService::new(std::sync::Arc::new(other_reviewer), journal);
    assert_eq!(
        rebuilt
            .append_human_revision(&mut transcript, human_revision(parent, REVISION))
            .unwrap_err(),
        TranscriptError::IdempotencyConflict
    );
    assert_eq!(transcript.versions().len(), 2);
    assert_eq!(transcript.current().reviewer(), Some(&original_reviewer));
    assert_eq!(
        transcript.current().reviewer_action_digest(),
        Some(original_action_digest)
    );
}

#[test]
fn every_transcript_write_rejects_a_nil_request_id() {
    let service = transcript_service();
    let mut machine = machine_command();
    machine.request_id = Uuid::nil();
    assert_eq!(
        service.begin_transcript(machine).unwrap_err(),
        TranscriptError::InvalidRequestIdentity
    );

    let mut transcript = machine_transcript(&service);
    let parent = transcript.current().version_id();
    let mut revision = human_revision(parent, REVISION);
    revision.request_id = Uuid::nil();
    assert_eq!(
        service
            .append_human_revision(&mut transcript, revision)
            .unwrap_err(),
        TranscriptError::InvalidRequestIdentity
    );
}

fn transcript_service() -> TranscriptService {
    TranscriptService::new(reviewer_authority(), mutation_authority())
}

fn machine_transcript(service: &TranscriptService) -> TranscriptAggregate {
    let pending = service.begin_transcript(machine_command()).unwrap();
    service
        .create_machine_draft(pending, DRAFT_REQUEST)
        .unwrap()
}

fn machine_command() -> MachineTranscriptCommand {
    MachineTranscriptCommand {
        request_id: PENDING_REQUEST,
        subject_id: SubjectId::parse(SUBJECT).unwrap(),
        session_id: SESSION,
        turn_id: TURN,
        text: ORIGINAL.to_owned(),
    }
}

fn human_revision(parent_version_id: Uuid, text: &str) -> HumanTranscriptRevision {
    HumanTranscriptRevision {
        request_id: REVISION_REQUEST,
        parent_version_id,
        reviewer_credential: ReviewerCredential::new("synthetic-credential").unwrap(),
        text: text.to_owned(),
    }
}
