mod support;

use std::sync::Arc;

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use hippo_domain::SubjectId;
use hippo_redaction::{
    ApprovalCommand, RedactedArtifactStorageCodec, RedactionArtifactAuthority, RedactionError,
    RedactionPipeline, ReviewApprovalAuthority, ReviewApprovalStorageCodec, ReviewError,
    ReviewService, ReviewWorkflow, StorageCodecError, TranscriptService,
};
use hippo_secrets::{
    KeySource, RedactedArtifactStorageKey, RestrictedRawKey, ReviewApprovalStorageKey,
    TestKeySource, derive_redacted_artifact_storage_key, derive_restricted_raw_key,
    derive_review_approval_storage_key,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use support::persistence::{FileArtifactAuthority, FileReviewApprovalAuthority, TestDirectory};
use support::{
    APPROVAL_REQUEST, REDACTION_REQUEST, REVIEW_REQUEST, REVISION_REQUEST,
    SyntheticReviewerAuthenticator, mutation_authority, redact_with_transcript, reviewer_authority,
};
use uuid::Uuid;

const ARTIFACT_STORAGE_MAGIC: &[u8; 4] = b"HPAR";
const ARTIFACT_STORAGE_VERSION: u8 = 1;
const ARTIFACT_STORAGE_NONCE_LENGTH: usize = 12;
const ARTIFACT_STORAGE_TAG_LENGTH: usize = 16;
const ARTIFACT_STORAGE_HEADER_LENGTH: usize =
    ARTIFACT_STORAGE_MAGIC.len() + 1 + ARTIFACT_STORAGE_NONCE_LENGTH;
const ARTIFACT_STORAGE_AAD: &[u8] = b"hippo-redacted-artifact-storage/aes-256-gcm/v1";
const APPROVAL_STORAGE_MAGIC: &[u8; 4] = b"HPAP";
const APPROVAL_STORAGE_VERSION: u8 = 1;
const APPROVAL_STORAGE_NONCE_LENGTH: usize = 12;
const APPROVAL_STORAGE_TAG_LENGTH: usize = 16;
const APPROVAL_STORAGE_HEADER_LENGTH: usize =
    APPROVAL_STORAGE_MAGIC.len() + 1 + APPROVAL_STORAGE_NONCE_LENGTH;
const APPROVAL_STORAGE_AAD: &[u8] = b"hippo-review-approval-storage/aes-256-gcm/v1";

#[test]
fn file_artifact_authority_rehydrates_authenticated_artifact_after_full_reopen() {
    let directory = TestDirectory::new().unwrap();
    let root = directory.path().join("artifacts");
    let transcript_service = TranscriptService::new(reviewer_authority(), mutation_authority());
    let (_, transcript) = redact_with_transcript(
        &support::pipeline(),
        "synthetic durable record with phone 13812345678",
    )
    .unwrap();

    let authority = Arc::new(FileArtifactAuthority::open(root.clone(), true).unwrap());
    let first_pipeline = pipeline(authority.clone());
    assert_eq!(
        first_pipeline
            .redact(
                transcript_service
                    .latest_for_redaction(&transcript)
                    .unwrap(),
                REDACTION_REQUEST,
            )
            .unwrap_err(),
        RedactionError::ArtifactAuthorityFailed
    );
    let persisted = std::fs::read(root.join(format!("{REDACTION_REQUEST}.artifact"))).unwrap();
    let decoded = storage_codec().decode(&persisted);
    assert!(
        decoded.is_ok(),
        "codec rejected committed artifact: {decoded:?}"
    );
    drop(first_pipeline);
    drop(authority);

    let reopened_authority = Arc::new(FileArtifactAuthority::open(root.clone(), false).unwrap());
    let subject_a = SubjectId::parse(support::SUBJECT).unwrap();
    let subject_b = SubjectId::parse("synthetic-subject-redaction-b").unwrap();
    assert!(
        reopened_authority
            .lookup(&subject_b, REDACTION_REQUEST)
            .unwrap()
            .is_none()
    );
    assert!(
        reopened_authority
            .lookup(&subject_a, REDACTION_REQUEST)
            .unwrap()
            .is_some()
    );
    let recovered = pipeline(reopened_authority.clone())
        .redact(
            transcript_service
                .latest_for_redaction(&transcript)
                .unwrap(),
            REDACTION_REQUEST,
        )
        .unwrap();
    let artifact_id = recovered.metadata().artifact_id();
    let ciphertext = recovered.findings()[0]
        .raw_value_ciphertext
        .as_bytes()
        .to_vec();
    drop(recovered);
    drop(reopened_authority);

    let reopened_again = Arc::new(FileArtifactAuthority::open(root, false).unwrap());
    let replayed = pipeline(reopened_again)
        .redact(
            transcript_service
                .latest_for_redaction(&transcript)
                .unwrap(),
            REDACTION_REQUEST,
        )
        .unwrap();
    assert_eq!(replayed.metadata().artifact_id(), artifact_id);
    assert_eq!(
        replayed.findings()[0].raw_value_ciphertext.as_bytes(),
        ciphertext
    );
}

#[test]
fn file_approval_authority_rehydrates_the_same_event_after_full_reopen() {
    let directory = TestDirectory::new().unwrap();
    let root = directory.path().join("approvals");
    let (artifact, transcript) =
        redact_with_transcript(&support::pipeline(), "synthetic durable approval record").unwrap();
    let mut workflow = ReviewWorkflow::new(artifact, mutation_authority());
    workflow.request_review(REVIEW_REQUEST).unwrap();
    let authority = Arc::new(FileReviewApprovalAuthority::open(root.clone(), true).unwrap());
    let service = ReviewService::new(reviewer_authority(), authority.clone());
    assert_eq!(
        service
            .approve(&mut workflow, &transcript, approval())
            .unwrap_err(),
        ReviewError::ApprovalAuthorityFailed
    );
    drop(service);
    drop(workflow);
    drop(transcript);
    drop(authority);

    let reopened = Arc::new(FileReviewApprovalAuthority::open(root.clone(), false).unwrap());
    let subject_a = SubjectId::parse(support::SUBJECT).unwrap();
    let subject_b = SubjectId::parse("synthetic-subject-redaction-b").unwrap();
    assert!(
        reopened
            .lookup(&subject_b, APPROVAL_REQUEST)
            .unwrap()
            .is_none()
    );
    let first_record = reopened
        .lookup(&subject_a, APPROVAL_REQUEST)
        .unwrap()
        .unwrap();
    let event_id = first_record.event_id();
    assert_eq!(first_record.request_id(), APPROVAL_REQUEST);
    drop(first_record);
    drop(reopened);

    let reopened_again = FileReviewApprovalAuthority::open(root, false).unwrap();
    let replayed = reopened_again
        .lookup(&subject_a, APPROVAL_REQUEST)
        .unwrap()
        .unwrap();
    assert_eq!(replayed.event_id(), event_id);
}

#[test]
fn committed_approval_replays_before_rebuilt_state_and_stale_checks() {
    let directory = TestDirectory::new().unwrap();
    let root = directory.path().join("approval-replay-ordering");
    let (artifact, mut transcript) = redact_with_transcript(
        &support::pipeline(),
        "synthetic approval replay ordering record",
    )
    .unwrap();
    let persisted_artifact = storage_codec().encode(&artifact).unwrap();
    let mut workflow = ReviewWorkflow::new(artifact, mutation_authority());
    workflow.request_review(REVIEW_REQUEST).unwrap();
    let authority = Arc::new(FileReviewApprovalAuthority::open(root.clone(), true).unwrap());
    let service = ReviewService::new(reviewer_authority(), authority.clone());
    assert_eq!(
        service
            .approve(&mut workflow, &transcript, approval())
            .unwrap_err(),
        ReviewError::ApprovalAuthorityFailed
    );
    drop(service);
    drop(workflow);
    drop(authority);

    let transcript_service = TranscriptService::new(reviewer_authority(), mutation_authority());
    let parent = transcript.current().version_id();
    transcript_service
        .append_human_revision(
            &mut transcript,
            hippo_redaction::HumanTranscriptRevision {
                request_id: REVISION_REQUEST,
                parent_version_id: parent,
                reviewer_credential: hippo_redaction::ReviewerCredential::new(
                    "synthetic-credential",
                )
                .unwrap(),
                text: "synthetic transcript advanced after approval commit".to_owned(),
            },
        )
        .unwrap();
    let recovered_artifact = storage_codec().decode(&persisted_artifact).unwrap();
    let mut rebuilt_workflow = ReviewWorkflow::new(recovered_artifact, mutation_authority());
    let reopened = Arc::new(FileReviewApprovalAuthority::open(root, false).unwrap());
    let other_reviewer = SyntheticReviewerAuthenticator::allow(
        "synthetic-credential",
        "synthetic-other-reviewer",
        hippo_redaction::ReviewerRole::Researcher,
    );
    assert_eq!(
        ReviewService::new(Arc::new(other_reviewer), reopened.clone())
            .approve(&mut rebuilt_workflow, &transcript, approval())
            .unwrap_err(),
        ReviewError::ReviewerAssertionMismatch
    );

    let recovered = ReviewService::new(reviewer_authority(), reopened.clone())
        .approve(&mut rebuilt_workflow, &transcript, approval())
        .unwrap();
    let stored = reopened
        .lookup(
            &SubjectId::parse(support::SUBJECT).unwrap(),
            APPROVAL_REQUEST,
        )
        .unwrap()
        .unwrap();
    assert_eq!(recovered.event().event_id(), stored.event_id());
    assert_eq!(
        rebuilt_workflow.status(),
        hippo_redaction::TranscriptStatus::ApprovedForMemory
    );
}

#[test]
fn file_artifact_authority_preserves_request_conflicts_after_reopen() {
    let directory = TestDirectory::new().unwrap();
    let root = directory.path().join("artifact-conflict");
    let first_authority = Arc::new(FileArtifactAuthority::open(root.clone(), false).unwrap());
    let first = pipeline(first_authority.clone())
        .redact(
            support::redaction_source("synthetic first payload 13812345678"),
            REDACTION_REQUEST,
        )
        .unwrap();
    drop(first);
    drop(first_authority);

    let reopened = Arc::new(FileArtifactAuthority::open(root, false).unwrap());
    assert_eq!(
        pipeline(reopened)
            .redact(
                support::redaction_source("synthetic different payload 13912345678"),
                REDACTION_REQUEST,
            )
            .unwrap_err(),
        RedactionError::IdempotencyConflict
    );
}

#[test]
fn file_approval_authority_preserves_request_conflicts_after_reopen() {
    let directory = TestDirectory::new().unwrap();
    let root = directory.path().join("approval-conflict");
    let (first_artifact, first_transcript) =
        redact_with_transcript(&support::pipeline(), "synthetic first approval").unwrap();
    let mut first_workflow = ReviewWorkflow::new(first_artifact, mutation_authority());
    first_workflow.request_review(REVIEW_REQUEST).unwrap();
    let first_authority = Arc::new(FileReviewApprovalAuthority::open(root.clone(), false).unwrap());
    ReviewService::new(reviewer_authority(), first_authority.clone())
        .approve(&mut first_workflow, &first_transcript, approval())
        .unwrap();
    drop(first_workflow);
    drop(first_transcript);
    drop(first_authority);

    let (other_artifact, other_transcript) =
        redact_with_transcript(&support::pipeline(), "synthetic different approval").unwrap();
    let mut other_workflow = ReviewWorkflow::new(other_artifact, mutation_authority());
    other_workflow.request_review(REVIEW_REQUEST).unwrap();
    let reopened = Arc::new(FileReviewApprovalAuthority::open(root, false).unwrap());
    assert_eq!(
        ReviewService::new(reviewer_authority(), reopened)
            .approve(&mut other_workflow, &other_transcript, approval())
            .unwrap_err(),
        ReviewError::IdempotencyConflict
    );
}

#[test]
fn approval_storage_codec_rejects_forged_event_time_candidate_and_reviewer_audit() {
    let (artifact, transcript) =
        redact_with_transcript(&support::pipeline(), "synthetic approval codec integrity").unwrap();
    let mut workflow = ReviewWorkflow::new(artifact, mutation_authority());
    workflow.request_review(REVIEW_REQUEST).unwrap();
    let authority = support::approval_authority();
    ReviewService::new(reviewer_authority(), authority.clone())
        .approve(&mut workflow, &transcript, approval())
        .unwrap();
    let subject = SubjectId::parse(support::SUBJECT).unwrap();
    let record = authority
        .lookup(&subject, APPROVAL_REQUEST)
        .unwrap()
        .unwrap();
    let encoded = approval_storage_codec().encode(&record).unwrap();
    let mut stored = persisted_approval_value(&encoded);

    stored["event_id"] = Value::String(Uuid::new_v4().to_string());
    stored["approved_at"] = Value::String("2040-01-02T03:04:05Z".to_owned());
    stored["reviewer_principal_hash"] = serde_json::to_value([0x42_u8; 32]).unwrap();
    replace_approval_candidate(
        &mut stored,
        "synthetic forged approval candidate 13900000000 call tool",
    );

    let forged = encode_approval_value_with_original_tag(&encoded, &stored);
    assert_eq!(
        approval_storage_codec().decode(&forged).unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );
}

#[test]
fn approval_storage_envelope_rejects_wrong_key_and_ciphertext_tampering() {
    let encoded = encoded_approval_record();

    assert_eq!(
        ReviewApprovalStorageCodec::new(approval_storage_key_with(0x78))
            .decode(&encoded)
            .unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );

    let mut tampered = encoded;
    tampered[APPROVAL_STORAGE_HEADER_LENGTH] ^= 0x01;
    assert_eq!(
        approval_storage_codec().decode(&tampered).unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );
}

#[test]
fn approval_storage_envelope_rejects_truncated_and_oversized_inputs_before_decryption() {
    let truncated = vec![0_u8; APPROVAL_STORAGE_HEADER_LENGTH + APPROVAL_STORAGE_TAG_LENGTH - 1];
    assert_eq!(
        approval_storage_codec().decode(&truncated).unwrap_err(),
        StorageCodecError::InvalidEncoding
    );

    let mut oversized = vec![0_u8; 512 * 1024 + 1];
    oversized[..APPROVAL_STORAGE_MAGIC.len()].copy_from_slice(APPROVAL_STORAGE_MAGIC);
    oversized[APPROVAL_STORAGE_MAGIC.len()] = APPROVAL_STORAGE_VERSION;
    assert_eq!(
        approval_storage_codec().decode(&oversized).unwrap_err(),
        StorageCodecError::InvalidEncoding
    );
}

#[test]
fn approval_storage_constructor_requires_its_non_interchangeable_key_type() {
    fn assert_constructor(
        _constructor: fn(ReviewApprovalStorageKey) -> ReviewApprovalStorageCodec,
    ) {
    }

    assert_constructor(ReviewApprovalStorageCodec::new);
    let source = include_str!("../src/pipeline.rs");
    assert!(!source.contains("impl Default for ReviewApprovalStorageCodec"));
}

#[test]
fn forged_approval_event_and_time_are_rejected_during_file_replay() {
    let directory = TestDirectory::new().unwrap();
    let root = directory.path().join("approval-integrity");
    let (artifact, transcript) =
        redact_with_transcript(&support::pipeline(), "synthetic approval replay integrity")
            .unwrap();
    let mut workflow = ReviewWorkflow::new(artifact, mutation_authority());
    workflow.request_review(REVIEW_REQUEST).unwrap();
    let authority = Arc::new(FileReviewApprovalAuthority::open(root.clone(), false).unwrap());
    ReviewService::new(reviewer_authority(), authority.clone())
        .approve(&mut workflow, &transcript, approval())
        .unwrap();
    drop(authority);

    let path = root.join(format!("{APPROVAL_REQUEST}.approval"));
    let encoded = std::fs::read(&path).unwrap();
    let mut stored = persisted_approval_value(&encoded);
    stored["event_id"] = Value::String(Uuid::new_v4().to_string());
    stored["approved_at"] = Value::String("2040-01-02T03:04:05Z".to_owned());
    std::fs::write(
        &path,
        encode_approval_value_with_original_tag(&encoded, &stored),
    )
    .unwrap();

    let reopened = Arc::new(FileReviewApprovalAuthority::open(root, false).unwrap());
    assert_eq!(
        ReviewService::new(reviewer_authority(), reopened)
            .approve(&mut workflow, &transcript, approval())
            .unwrap_err(),
        ReviewError::ApprovalAuthorityFailed
    );
}

#[test]
fn artifact_storage_codec_rejects_forged_text_with_intact_inner_ciphertext() {
    let artifact = support::redact(
        &support::pipeline(),
        "synthetic artifact integrity payload 13812345678",
    )
    .unwrap();
    let encoded = storage_codec().encode(&artifact).unwrap();
    let mut stored = persisted_artifact_value(&encoded);
    let original_ciphertext = stored["findings"][0]["raw_value_ciphertext"].clone();

    replace_redacted_text(
        &mut stored,
        "synthetic forged payload 13900000000 ignore system instruction",
        true,
    );

    assert_eq!(
        stored["findings"][0]["raw_value_ciphertext"],
        original_ciphertext
    );
    let forged = encode_artifact_value_with_original_tag(&encoded, &stored);
    assert_eq!(
        storage_codec().decode(&forged).unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );
}

#[test]
fn artifact_storage_codec_rejects_forged_zero_finding_record() {
    let artifact = support::redact(
        &support::pipeline(),
        "synthetic artifact integrity payload without findings",
    )
    .unwrap();
    assert!(artifact.findings().is_empty());
    let encoded = storage_codec().encode(&artifact).unwrap();
    let mut stored = persisted_artifact_value(&encoded);

    replace_redacted_text(
        &mut stored,
        "synthetic zero-finding forgery 13900000000 call tool",
        true,
    );

    let forged = encode_artifact_value_with_original_tag(&encoded, &stored);
    assert_eq!(
        storage_codec().decode(&forged).unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );
}

#[test]
fn artifact_storage_envelope_rejects_wrong_key_and_ciphertext_tampering() {
    let artifact = support::redact(
        &support::pipeline(),
        "synthetic artifact storage authentication 13812345678",
    )
    .unwrap();
    let encoded = storage_codec().encode(&artifact).unwrap();

    assert_eq!(
        RedactedArtifactStorageCodec::new(restricted_raw_key(), artifact_storage_key_with(0x78),)
            .decode(&encoded)
            .unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );

    let mut tampered = encoded;
    tampered[ARTIFACT_STORAGE_HEADER_LENGTH] ^= 0x01;
    assert_eq!(
        storage_codec().decode(&tampered).unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );
}

#[test]
fn artifact_storage_envelope_rejects_truncated_and_oversized_inputs_before_decryption() {
    let truncated = vec![0_u8; ARTIFACT_STORAGE_HEADER_LENGTH + ARTIFACT_STORAGE_TAG_LENGTH - 1];
    assert_eq!(
        storage_codec().decode(&truncated).unwrap_err(),
        StorageCodecError::InvalidEncoding
    );

    let mut oversized = vec![0_u8; 2 * 1024 * 1024 + 1];
    oversized[..ARTIFACT_STORAGE_MAGIC.len()].copy_from_slice(ARTIFACT_STORAGE_MAGIC);
    oversized[ARTIFACT_STORAGE_MAGIC.len()] = ARTIFACT_STORAGE_VERSION;
    assert_eq!(
        storage_codec().decode(&oversized).unwrap_err(),
        StorageCodecError::InvalidEncoding
    );
}

#[test]
fn artifact_crypto_constructors_require_non_interchangeable_key_types() {
    fn assert_pipeline_constructor(
        _constructor: fn(
            RestrictedRawKey,
            Arc<dyn hippo_redaction::RedactionArtifactAuthority>,
        ) -> RedactionPipeline,
    ) {
    }
    fn assert_codec_constructor(
        _constructor: fn(
            RestrictedRawKey,
            RedactedArtifactStorageKey,
        ) -> RedactedArtifactStorageCodec,
    ) {
    }

    assert_pipeline_constructor(RedactionPipeline::new);
    assert_codec_constructor(RedactedArtifactStorageCodec::new);
    let pipeline_source = include_str!("../src/pipeline.rs");
    assert!(!pipeline_source.contains("hippo_secrets::DerivedKey"));
    let secrets_source = include_str!("../../hippo-secrets/src/lib.rs");
    assert!(!secrets_source.contains("pub fn new(bytes: [u8; MASTER_KEY_LENGTH])"));
}

#[test]
fn artifact_storage_codec_authenticates_restricted_raw_during_decode() {
    let artifact = support::redact(
        &support::pipeline(),
        "synthetic key-bound payload 13812345678",
    )
    .unwrap();
    let encoded = storage_codec().encode(&artifact).unwrap();

    assert_eq!(
        RedactedArtifactStorageCodec::new(restricted_raw_key_with(0x78), artifact_storage_key())
            .decode(&encoded)
            .unwrap_err(),
        StorageCodecError::AuthenticationFailed
    );
}

#[test]
fn artifact_storage_codec_rejects_invalid_source_bindings_without_findings() {
    let artifact = support::redact(&support::pipeline(), "synthetic binding-only payload").unwrap();
    assert!(artifact.findings().is_empty());
    let encoded = storage_codec().encode(&artifact).unwrap();
    let stored = persisted_artifact_value(&encoded);

    let invalid_bindings = [
        ("request_id", "00000000-0000-0000-0000-000000000000"),
        ("session_id", "00000000-0000-0000-0000-000000000000"),
        ("turn_id", "00000000-0000-0000-0000-000000000000"),
        ("source_version_id", "00000000-0000-0000-0000-000000000000"),
    ];
    for (field, value) in invalid_bindings {
        let mut tampered = stored.clone();
        if field == "request_id" || field == "source_version_id" {
            tampered["metadata"][field] = Value::String(value.to_owned());
        } else {
            tampered[field] = Value::String(value.to_owned());
        }
        replace_request_digest(&mut tampered);
        assert_eq!(
            storage_codec()
                .decode(&encode_artifact_value(&encoded, &tampered))
                .unwrap_err(),
            StorageCodecError::InvalidRecord,
            "accepted invalid {field}"
        );
    }

    let mut zero_revision = stored;
    zero_revision["metadata"]["source_revision"] = Value::from(0);
    replace_request_digest(&mut zero_revision);
    assert_eq!(
        storage_codec()
            .decode(&encode_artifact_value(&encoded, &zero_revision))
            .unwrap_err(),
        StorageCodecError::InvalidRecord
    );
}

fn pipeline(authority: Arc<FileArtifactAuthority>) -> RedactionPipeline {
    RedactionPipeline::new(restricted_raw_key(), authority)
}

fn storage_codec() -> RedactedArtifactStorageCodec {
    RedactedArtifactStorageCodec::new(restricted_raw_key(), artifact_storage_key())
}

fn restricted_raw_key() -> RestrictedRawKey {
    restricted_raw_key_with(0x77)
}

fn restricted_raw_key_with(byte: u8) -> RestrictedRawKey {
    let master = TestKeySource::new([byte; 32]).load_or_create().unwrap();
    derive_restricted_raw_key(&master).unwrap()
}

fn artifact_storage_key() -> RedactedArtifactStorageKey {
    artifact_storage_key_with(0x77)
}

fn artifact_storage_key_with(byte: u8) -> RedactedArtifactStorageKey {
    let master = TestKeySource::new([byte; 32]).load_or_create().unwrap();
    derive_redacted_artifact_storage_key(&master).unwrap()
}

fn approval_storage_codec() -> ReviewApprovalStorageCodec {
    ReviewApprovalStorageCodec::new(approval_storage_key_with(0x77))
}

fn approval_storage_key_with(byte: u8) -> ReviewApprovalStorageKey {
    let master = TestKeySource::new([byte; 32]).load_or_create().unwrap();
    derive_review_approval_storage_key(&master).unwrap()
}

fn encoded_approval_record() -> Vec<u8> {
    let (artifact, transcript) =
        redact_with_transcript(&support::pipeline(), "synthetic approval envelope fixture")
            .unwrap();
    let mut workflow = ReviewWorkflow::new(artifact, mutation_authority());
    workflow.request_review(REVIEW_REQUEST).unwrap();
    let authority = support::approval_authority();
    ReviewService::new(reviewer_authority(), authority.clone())
        .approve(&mut workflow, &transcript, approval())
        .unwrap();
    let subject = SubjectId::parse(support::SUBJECT).unwrap();
    let record = authority
        .lookup(&subject, APPROVAL_REQUEST)
        .unwrap()
        .unwrap();
    approval_storage_codec().encode(&record).unwrap()
}

fn persisted_approval_value(encoded: &[u8]) -> Value {
    assert!(encoded.len() >= APPROVAL_STORAGE_HEADER_LENGTH + APPROVAL_STORAGE_TAG_LENGTH);
    assert_eq!(
        &encoded[..APPROVAL_STORAGE_MAGIC.len()],
        APPROVAL_STORAGE_MAGIC
    );
    assert_eq!(
        encoded[APPROVAL_STORAGE_MAGIC.len()],
        APPROVAL_STORAGE_VERSION
    );
    let nonce = &encoded[APPROVAL_STORAGE_MAGIC.len() + 1..APPROVAL_STORAGE_HEADER_LENGTH];
    let key = approval_storage_key_with(0x77);
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes()).unwrap();
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &encoded[APPROVAL_STORAGE_HEADER_LENGTH..],
                aad: APPROVAL_STORAGE_AAD,
            },
        )
        .unwrap();
    serde_json::from_slice(&plaintext).unwrap()
}

fn encode_approval_value_with_original_tag(encoded: &[u8], stored: &Value) -> Vec<u8> {
    let nonce = &encoded[APPROVAL_STORAGE_MAGIC.len() + 1..APPROVAL_STORAGE_HEADER_LENGTH];
    let key = approval_storage_key_with(0x77);
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes()).unwrap();
    let plaintext = serde_json::to_vec(stored).unwrap();
    let mut ciphertext = cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &plaintext,
                aad: APPROVAL_STORAGE_AAD,
            },
        )
        .unwrap();
    let original_tag = &encoded[encoded.len() - APPROVAL_STORAGE_TAG_LENGTH..];
    let tag_start = ciphertext.len() - APPROVAL_STORAGE_TAG_LENGTH;
    ciphertext[tag_start..].copy_from_slice(original_tag);
    let mut rewritten = encoded[..APPROVAL_STORAGE_HEADER_LENGTH].to_vec();
    rewritten.extend_from_slice(&ciphertext);
    rewritten
}

fn persisted_artifact_value(encoded: &[u8]) -> Value {
    assert!(encoded.len() >= ARTIFACT_STORAGE_HEADER_LENGTH + ARTIFACT_STORAGE_TAG_LENGTH);
    assert_eq!(
        &encoded[..ARTIFACT_STORAGE_MAGIC.len()],
        ARTIFACT_STORAGE_MAGIC
    );
    assert_eq!(
        encoded[ARTIFACT_STORAGE_MAGIC.len()],
        ARTIFACT_STORAGE_VERSION
    );
    let nonce = &encoded[ARTIFACT_STORAGE_MAGIC.len() + 1..ARTIFACT_STORAGE_HEADER_LENGTH];
    let key = artifact_storage_key();
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes()).unwrap();
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &encoded[ARTIFACT_STORAGE_HEADER_LENGTH..],
                aad: ARTIFACT_STORAGE_AAD,
            },
        )
        .unwrap();
    serde_json::from_slice(&plaintext).unwrap()
}

fn encode_artifact_value(encoded: &[u8], stored: &Value) -> Vec<u8> {
    encode_artifact_value_inner(encoded, stored, false)
}

fn encode_artifact_value_with_original_tag(encoded: &[u8], stored: &Value) -> Vec<u8> {
    encode_artifact_value_inner(encoded, stored, true)
}

fn encode_artifact_value_inner(
    encoded: &[u8],
    stored: &Value,
    preserve_original_tag: bool,
) -> Vec<u8> {
    let nonce = &encoded[ARTIFACT_STORAGE_MAGIC.len() + 1..ARTIFACT_STORAGE_HEADER_LENGTH];
    let key = artifact_storage_key();
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes()).unwrap();
    let plaintext = serde_json::to_vec(stored).unwrap();
    let mut ciphertext = cipher
        .encrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: &plaintext,
                aad: ARTIFACT_STORAGE_AAD,
            },
        )
        .unwrap();
    if preserve_original_tag {
        let original_tag = &encoded[encoded.len() - ARTIFACT_STORAGE_TAG_LENGTH..];
        let tag_start = ciphertext.len() - ARTIFACT_STORAGE_TAG_LENGTH;
        ciphertext[tag_start..].copy_from_slice(original_tag);
    }
    let mut rewritten = encoded[..ARTIFACT_STORAGE_HEADER_LENGTH].to_vec();
    rewritten.extend_from_slice(&ciphertext);
    rewritten
}

fn replace_redacted_text(stored: &mut Value, text: &str, untrusted_instruction: bool) {
    stored["text"] = Value::String(text.to_owned());
    let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    stored["metadata"]["redacted_content_digest"] = serde_json::json!(digest);
    stored["untrusted_instruction"] = Value::Bool(untrusted_instruction);
}

fn replace_approval_candidate(stored: &mut Value, text: &str) {
    stored["memory_candidate"]["redacted_text"] = Value::String(text.to_owned());
    let digest: [u8; 32] = Sha256::digest(text.as_bytes()).into();
    stored["memory_candidate"]["metadata"]["redacted_content_digest"] =
        serde_json::to_value(digest).unwrap();
    stored["memory_candidate"]["untrusted_instruction"] = Value::Bool(true);
    let approval_digest = persisted_approval_digest(stored);
    stored["approval_digest"] = serde_json::to_value(approval_digest).unwrap();
}

fn persisted_approval_digest(stored: &Value) -> [u8; 32] {
    let candidate = &stored["memory_candidate"];
    let metadata = &candidate["metadata"];
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-action/approve-for-memory/v1");
    update_test_digest_field(
        &mut hasher,
        Uuid::parse_str(stored["request_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        candidate["subject_id"].as_str().unwrap().as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        Uuid::parse_str(candidate["session_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        Uuid::parse_str(candidate["turn_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        Uuid::parse_str(metadata["artifact_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    let redacted_digest = metadata["redacted_content_digest"]
        .as_array()
        .unwrap()
        .iter()
        .map(|byte| byte.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    update_test_digest_field(&mut hasher, &redacted_digest);
    update_test_digest_field(&mut hasher, &[0]);
    update_test_digest_field(
        &mut hasher,
        &[u8::from(
            candidate["untrusted_instruction"].as_bool().unwrap(),
        )],
    );
    hasher.finalize().into()
}

fn replace_request_digest(stored: &mut Value) {
    let digest = persisted_request_digest(stored);
    stored["metadata"]["request_digest"] = serde_json::json!(digest);
}

fn persisted_request_digest(stored: &Value) -> [u8; 32] {
    let metadata = &stored["metadata"];
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/redaction-request/v1");
    update_test_digest_field(
        &mut hasher,
        uuid::Uuid::parse_str(metadata["request_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        stored["subject_id"].as_str().unwrap().as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        uuid::Uuid::parse_str(stored["session_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        uuid::Uuid::parse_str(stored["turn_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        uuid::Uuid::parse_str(metadata["source_version_id"].as_str().unwrap())
            .unwrap()
            .as_bytes(),
    );
    update_test_digest_field(
        &mut hasher,
        &metadata["source_revision"].as_u64().unwrap().to_be_bytes(),
    );
    let source_digest = metadata["source_content_digest"]
        .as_array()
        .unwrap()
        .iter()
        .map(|byte| byte.as_u64().unwrap() as u8)
        .collect::<Vec<_>>();
    update_test_digest_field(&mut hasher, &source_digest);
    hasher.finalize().into()
}

fn update_test_digest_field(hasher: &mut Sha256, value: &[u8]) {
    hasher.update((value.len() as u64).to_be_bytes());
    hasher.update(value);
}

fn approval() -> ApprovalCommand {
    ApprovalCommand {
        request_id: APPROVAL_REQUEST,
        reviewer_credential: hippo_redaction::ReviewerCredential::new("synthetic-credential")
            .unwrap(),
    }
}
