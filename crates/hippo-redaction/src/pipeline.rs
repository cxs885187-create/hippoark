use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex};

use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes256Gcm, Nonce};
use chrono::{DateTime, Utc};
use hippo_domain::SubjectId;
use hippo_secrets::{RedactedArtifactStorageKey, RestrictedRawKey, ReviewApprovalStorageKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::pii::{FindingRange, detect_ranges};
use crate::transcript::{ReviewerAuthorizationFailure, authorize_reviewer, update_digest_field};
use crate::{
    RedactionFinding, RestrictedRawCiphertext, ReviewerAuthenticator, ReviewerAuthorizationRequest,
    ReviewerCredential, ReviewerRole, TranscriptAggregate, TranscriptMutationAction,
    TranscriptMutationAuthority, TranscriptMutationAuthorityError, TranscriptMutationReceipt,
    TranscriptMutationRequest, TranscriptRevisionForRedaction, TranscriptStatus,
};

const RESTRICTED_RAW_MAGIC: &[u8; 4] = b"HPRR";
const RESTRICTED_RAW_VERSION: u8 = 1;
const NONCE_LENGTH: usize = 12;
const AEAD_TAG_LENGTH: usize = 16;
const ARTIFACT_STORAGE_MAGIC: &[u8; 4] = b"HPAR";
const ARTIFACT_STORAGE_VERSION: u8 = 1;
const ARTIFACT_STORAGE_HEADER_LENGTH: usize = ARTIFACT_STORAGE_MAGIC.len() + 1 + NONCE_LENGTH;
const ARTIFACT_STORAGE_AAD: &[u8] = b"hippo-redacted-artifact-storage/aes-256-gcm/v1";
const MAX_STORED_ARTIFACT_BYTES: usize = 2 * 1024 * 1024;
const MAX_ARTIFACT_STORAGE_PLAINTEXT_BYTES: usize =
    MAX_STORED_ARTIFACT_BYTES - ARTIFACT_STORAGE_HEADER_LENGTH - AEAD_TAG_LENGTH;
const APPROVAL_STORAGE_MAGIC: &[u8; 4] = b"HPAP";
const APPROVAL_STORAGE_VERSION: u8 = 1;
const APPROVAL_STORAGE_HEADER_LENGTH: usize = APPROVAL_STORAGE_MAGIC.len() + 1 + NONCE_LENGTH;
const APPROVAL_STORAGE_AAD: &[u8] = b"hippo-review-approval-storage/aes-256-gcm/v1";
const MAX_STORED_APPROVAL_BYTES: usize = 512 * 1024;
const MAX_APPROVAL_STORAGE_PLAINTEXT_BYTES: usize =
    MAX_STORED_APPROVAL_BYTES - APPROVAL_STORAGE_HEADER_LENGTH - AEAD_TAG_LENGTH;
pub const MAX_TRANSCRIPT_BYTES: usize = 64 * 1024;
pub const MAX_FINDINGS_PER_TURN: usize = 128;

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ContentOrigin {
    QuotedParticipantSpeech,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RedactedArtifactMetadata {
    artifact_id: Uuid,
    request_id: Uuid,
    request_digest: [u8; 32],
    redacted_content_digest: [u8; 32],
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
    epoch: u64,
}

impl RedactedArtifactMetadata {
    pub fn artifact_id(&self) -> Uuid {
        self.artifact_id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn request_digest(&self) -> [u8; 32] {
        self.request_digest
    }

    pub fn redacted_content_digest(&self) -> [u8; 32] {
        self.redacted_content_digest
    }

    pub fn source_version_id(&self) -> Uuid {
        self.source_version_id
    }

    pub fn source_revision(&self) -> u64 {
        self.source_revision
    }

    pub fn source_content_digest(&self) -> [u8; 32] {
        self.source_content_digest
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct RedactedArtifact {
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    text: String,
    findings: Vec<RedactionFinding>,
    metadata: RedactedArtifactMetadata,
    untrusted_instruction: bool,
    origin: ContentOrigin,
}

impl RedactedArtifact {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn findings(&self) -> &[RedactionFinding] {
        &self.findings
    }

    pub fn metadata(&self) -> &RedactedArtifactMetadata {
        &self.metadata
    }

    pub fn untrusted_instruction(&self) -> bool {
        self.untrusted_instruction
    }

    pub fn origin(&self) -> ContentOrigin {
        self.origin
    }
}

impl fmt::Debug for RedactedArtifact {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RedactedArtifact")
            .field("text", &"REDACTED")
            .field("findings", &"REDACTED")
            .field("metadata", &self.metadata)
            .field("untrusted_instruction", &self.untrusted_instruction)
            .field("origin", &self.origin)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum StorageCodecError {
    #[error("stored value encoding is invalid")]
    InvalidEncoding,
    #[error("stored value does not satisfy domain invariants")]
    InvalidRecord,
    #[error("stored restricted raw ciphertext failed authentication")]
    AuthenticationFailed,
    #[error("stored value encryption failed")]
    EncryptionFailed,
}

pub struct RedactedArtifactStorageCodec {
    restricted_raw_key: RestrictedRawKey,
    storage_key: RedactedArtifactStorageKey,
}

impl RedactedArtifactStorageCodec {
    pub fn new(
        restricted_raw_key: RestrictedRawKey,
        storage_key: RedactedArtifactStorageKey,
    ) -> Self {
        Self {
            restricted_raw_key,
            storage_key,
        }
    }

    pub fn encode(&self, artifact: &RedactedArtifact) -> Result<Vec<u8>, StorageCodecError> {
        validate_rehydrated_artifact(artifact, &self.restricted_raw_key)?;
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&PersistedRedactedArtifact::from(artifact))
                .map_err(|_| StorageCodecError::InvalidEncoding)?,
        );
        encrypt_storage_record(
            self.storage_key.as_bytes(),
            ARTIFACT_STORAGE_MAGIC,
            ARTIFACT_STORAGE_VERSION,
            ARTIFACT_STORAGE_AAD,
            &plaintext,
            MAX_ARTIFACT_STORAGE_PLAINTEXT_BYTES,
            MAX_STORED_ARTIFACT_BYTES,
        )
    }

    pub fn decode(&self, encoded: &[u8]) -> Result<RedactedArtifact, StorageCodecError> {
        let plaintext = decrypt_storage_record(
            self.storage_key.as_bytes(),
            encoded,
            ARTIFACT_STORAGE_MAGIC,
            ARTIFACT_STORAGE_VERSION,
            ARTIFACT_STORAGE_AAD,
            MAX_STORED_ARTIFACT_BYTES,
        )?;
        let persisted: PersistedRedactedArtifact =
            serde_json::from_slice(&plaintext).map_err(|_| StorageCodecError::InvalidEncoding)?;
        let artifact = persisted.try_into()?;
        validate_rehydrated_artifact(&artifact, &self.restricted_raw_key)?;
        Ok(artifact)
    }
}

impl fmt::Debug for RedactedArtifactStorageCodec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RedactedArtifactStorageCodec(REDACTED)")
    }
}

fn encrypt_storage_record(
    key: &[u8; 32],
    magic: &[u8; 4],
    version: u8,
    aad: &[u8],
    plaintext: &[u8],
    max_plaintext_bytes: usize,
    max_encoded_bytes: usize,
) -> Result<Vec<u8>, StorageCodecError> {
    if plaintext.is_empty() || plaintext.len() > max_plaintext_bytes {
        return Err(StorageCodecError::InvalidEncoding);
    }
    let mut nonce = [0_u8; NONCE_LENGTH];
    getrandom::fill(&mut nonce).map_err(|_| StorageCodecError::EncryptionFailed)?;
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| StorageCodecError::EncryptionFailed)?;
    let ciphertext = cipher
        .encrypt(
            Nonce::from_slice(&nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| StorageCodecError::EncryptionFailed)?;
    let mut encoded = Vec::with_capacity(magic.len() + 1 + NONCE_LENGTH + ciphertext.len());
    encoded.extend_from_slice(magic);
    encoded.push(version);
    encoded.extend_from_slice(&nonce);
    encoded.extend_from_slice(&ciphertext);
    if encoded.len() > max_encoded_bytes {
        return Err(StorageCodecError::InvalidEncoding);
    }
    Ok(encoded)
}

fn decrypt_storage_record(
    key: &[u8; 32],
    encoded: &[u8],
    magic: &[u8; 4],
    version: u8,
    aad: &[u8],
    max_encoded_bytes: usize,
) -> Result<Zeroizing<Vec<u8>>, StorageCodecError> {
    let header_length = magic.len() + 1 + NONCE_LENGTH;
    if encoded.len() < header_length + AEAD_TAG_LENGTH || encoded.len() > max_encoded_bytes {
        return Err(StorageCodecError::InvalidEncoding);
    }
    if encoded.get(..magic.len()) != Some(magic.as_slice())
        || encoded.get(magic.len()) != Some(&version)
    {
        return Err(StorageCodecError::InvalidEncoding);
    }
    let nonce = encoded
        .get(magic.len() + 1..header_length)
        .and_then(|bytes| <&[u8; NONCE_LENGTH]>::try_from(bytes).ok())
        .ok_or(StorageCodecError::InvalidEncoding)?;
    let ciphertext = encoded
        .get(header_length..)
        .ok_or(StorageCodecError::InvalidEncoding)?;
    let cipher =
        Aes256Gcm::new_from_slice(key).map_err(|_| StorageCodecError::AuthenticationFailed)?;
    let plaintext = cipher
        .decrypt(
            Nonce::from_slice(nonce),
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map_err(|_| StorageCodecError::AuthenticationFailed)?;
    Ok(Zeroizing::new(plaintext))
}

#[derive(Deserialize, Serialize)]
struct PersistedRedactedArtifact {
    version: u8,
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    text: String,
    findings: Vec<PersistedRedactionFinding>,
    metadata: PersistedRedactedArtifactMetadata,
    untrusted_instruction: bool,
    origin: ContentOrigin,
}

impl From<&RedactedArtifact> for PersistedRedactedArtifact {
    fn from(artifact: &RedactedArtifact) -> Self {
        Self {
            version: ARTIFACT_STORAGE_VERSION,
            subject_id: artifact.subject_id.clone(),
            session_id: artifact.session_id,
            turn_id: artifact.turn_id,
            text: artifact.text.clone(),
            findings: artifact
                .findings
                .iter()
                .map(PersistedRedactionFinding::from)
                .collect(),
            metadata: PersistedRedactedArtifactMetadata::from(&artifact.metadata),
            untrusted_instruction: artifact.untrusted_instruction,
            origin: artifact.origin,
        }
    }
}

impl TryFrom<PersistedRedactedArtifact> for RedactedArtifact {
    type Error = StorageCodecError;

    fn try_from(persisted: PersistedRedactedArtifact) -> Result<Self, Self::Error> {
        if persisted.version != ARTIFACT_STORAGE_VERSION {
            return Err(StorageCodecError::InvalidEncoding);
        }
        Ok(Self {
            subject_id: persisted.subject_id,
            session_id: persisted.session_id,
            turn_id: persisted.turn_id,
            text: persisted.text,
            findings: persisted
                .findings
                .into_iter()
                .map(RedactionFinding::try_from)
                .collect::<Result<Vec<_>, _>>()?,
            metadata: persisted.metadata.into(),
            untrusted_instruction: persisted.untrusted_instruction,
            origin: persisted.origin,
        })
    }
}

#[derive(Deserialize, Serialize)]
struct PersistedRedactedArtifactMetadata {
    artifact_id: Uuid,
    request_id: Uuid,
    request_digest: [u8; 32],
    redacted_content_digest: [u8; 32],
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
    epoch: u64,
}

impl From<&RedactedArtifactMetadata> for PersistedRedactedArtifactMetadata {
    fn from(metadata: &RedactedArtifactMetadata) -> Self {
        Self {
            artifact_id: metadata.artifact_id,
            request_id: metadata.request_id,
            request_digest: metadata.request_digest,
            redacted_content_digest: metadata.redacted_content_digest,
            source_version_id: metadata.source_version_id,
            source_revision: metadata.source_revision,
            source_content_digest: metadata.source_content_digest,
            epoch: metadata.epoch,
        }
    }
}

impl From<PersistedRedactedArtifactMetadata> for RedactedArtifactMetadata {
    fn from(metadata: PersistedRedactedArtifactMetadata) -> Self {
        Self {
            artifact_id: metadata.artifact_id,
            request_id: metadata.request_id,
            request_digest: metadata.request_digest,
            redacted_content_digest: metadata.redacted_content_digest,
            source_version_id: metadata.source_version_id,
            source_revision: metadata.source_revision,
            source_content_digest: metadata.source_content_digest,
            epoch: metadata.epoch,
        }
    }
}

#[derive(Deserialize, Serialize)]
struct PersistedRedactionFinding {
    finding_id: Uuid,
    category: u8,
    start_byte: usize,
    end_byte: usize,
    replacement: String,
    raw_value_ciphertext: Vec<u8>,
    review_status: TranscriptStatus,
}

impl From<&RedactionFinding> for PersistedRedactionFinding {
    fn from(finding: &RedactionFinding) -> Self {
        Self {
            finding_id: finding.finding_id,
            category: finding.category.aad_tag(),
            start_byte: finding.start_byte,
            end_byte: finding.end_byte,
            replacement: finding.replacement.clone(),
            raw_value_ciphertext: finding.raw_value_ciphertext.as_bytes().to_vec(),
            review_status: finding.review_status,
        }
    }
}

impl TryFrom<PersistedRedactionFinding> for RedactionFinding {
    type Error = StorageCodecError;

    fn try_from(finding: PersistedRedactionFinding) -> Result<Self, Self::Error> {
        Ok(Self {
            finding_id: finding.finding_id,
            category: crate::PiiCategory::from_aad_tag(finding.category)
                .ok_or(StorageCodecError::InvalidRecord)?,
            start_byte: finding.start_byte,
            end_byte: finding.end_byte,
            replacement: finding.replacement,
            raw_value_ciphertext: RestrictedRawCiphertext::new(Zeroizing::new(
                finding.raw_value_ciphertext,
            )),
            review_status: finding.review_status,
        })
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct RedactionArtifactRequest {
    request_id: Uuid,
    canonical_digest: [u8; 32],
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
}

impl fmt::Debug for RedactionArtifactRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RedactionArtifactRequest")
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("source_version_id", &self.source_version_id)
            .field("source_revision", &self.source_revision)
            .field("source_content_digest", &self.source_content_digest)
            .finish()
    }
}

impl RedactionArtifactRequest {
    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn canonical_digest(&self) -> [u8; 32] {
        self.canonical_digest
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

#[derive(Clone, Eq, PartialEq)]
pub struct RedactionArtifactAllocation {
    artifact_id: Uuid,
    epoch: u64,
    request_id: Uuid,
    request_digest: [u8; 32],
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    source_version_id: Uuid,
    source_revision: u64,
    source_content_digest: [u8; 32],
}

impl RedactionArtifactAllocation {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        artifact_id: Uuid,
        epoch: u64,
        request_id: Uuid,
        request_digest: [u8; 32],
        subject_id: SubjectId,
        session_id: Uuid,
        turn_id: Uuid,
        source_version_id: Uuid,
        source_revision: u64,
        source_content_digest: [u8; 32],
    ) -> Result<Self, RedactionAuthorityError> {
        if artifact_id.get_version() != Some(uuid::Version::Random)
            || artifact_id.get_variant() != uuid::Variant::RFC4122
            || epoch == 0
            || request_id.is_nil()
            || request_digest == [0; 32]
            || session_id.is_nil()
            || turn_id.is_nil()
            || source_version_id.is_nil()
            || source_revision == 0
        {
            return Err(RedactionAuthorityError::InvalidRecord);
        }
        Ok(Self {
            artifact_id,
            epoch,
            request_id,
            request_digest,
            subject_id,
            session_id,
            turn_id,
            source_version_id,
            source_revision,
            source_content_digest,
        })
    }
}

impl fmt::Debug for RedactionArtifactAllocation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RedactionArtifactAllocation")
            .field("artifact_id", &self.artifact_id)
            .field("epoch", &self.epoch)
            .field("request_id", &self.request_id)
            .field("request_digest", &"REDACTED")
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("source_version_id", &self.source_version_id)
            .field("source_revision", &self.source_revision)
            .field("source_content_digest", &self.source_content_digest)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum RedactionAuthorityError {
    #[error("redaction artifact authority is unavailable")]
    Unavailable,
    #[error("redaction request conflicts with an existing artifact")]
    IdempotencyConflict,
    #[error("redaction artifact authority returned an invalid record")]
    InvalidRecord,
}

pub trait RedactionArtifactAuthority: Send + Sync {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError>;

    /// Implementations must persist allocations across restarts, never reuse
    /// an artifact ID, and advance epochs strictly for each distinct request.
    fn allocate(
        &self,
        request: &RedactionArtifactRequest,
    ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError>;

    /// Atomically persists the complete encrypted outcome. If a response is
    /// lost, lookup or an identical commit must return this exact artifact.
    fn commit(
        &self,
        request: &RedactionArtifactRequest,
        artifact: RedactedArtifact,
    ) -> Result<RedactedArtifact, RedactionAuthorityError>;
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum RedactionError {
    #[error("transcript exceeds the redaction size limit")]
    TranscriptTooLarge,
    #[error("transcript contains too many redaction findings")]
    TooManyFindings,
    #[error("redaction context is invalid")]
    InvalidContext,
    #[error("restricted raw encryption failed")]
    EncryptionFailed,
    #[error("restricted raw authentication failed")]
    AuthenticationFailed,
    #[error("redaction artifact authority failed")]
    ArtifactAuthorityFailed,
    #[error("redaction request identity is invalid")]
    InvalidRequestIdentity,
    #[error("redaction request conflicts with an existing artifact")]
    IdempotencyConflict,
    #[error("redaction artifact allocation is invalid")]
    InvalidArtifactAllocation,
    #[error("redaction artifact allocation was replayed or rolled back")]
    ReplayedArtifactAllocation,
    #[error("redaction artifact record is invalid")]
    InvalidArtifactRecord,
}

pub struct RedactionPipeline {
    key: RestrictedRawKey,
    authority: Arc<dyn RedactionArtifactAuthority>,
    allocation_guard: Mutex<AllocationGuard>,
}

#[derive(Default)]
struct AllocationGuard {
    last_epoch: Option<u64>,
    requests: HashMap<Uuid, (Uuid, u64)>,
    artifact_ids: HashMap<Uuid, Uuid>,
}

impl RedactionPipeline {
    pub fn new(key: RestrictedRawKey, authority: Arc<dyn RedactionArtifactAuthority>) -> Self {
        Self {
            key,
            authority,
            allocation_guard: Mutex::new(AllocationGuard::default()),
        }
    }

    pub fn redact(
        &self,
        source: TranscriptRevisionForRedaction,
        request_id: Uuid,
    ) -> Result<RedactedArtifact, RedactionError> {
        if request_id.is_nil() {
            return Err(RedactionError::InvalidRequestIdentity);
        }
        validate_source(&source)?;
        let canonical_digest = redaction_request_digest(&source, request_id);
        let allocation_request = RedactionArtifactRequest {
            request_id,
            canonical_digest,
            subject_id: source.subject_id.clone(),
            session_id: source.session_id,
            turn_id: source.turn_id,
            source_version_id: source.source_version_id,
            source_revision: source.source_revision,
            source_content_digest: source.source_content_digest,
        };
        if let Some(stored) = self
            .authority
            .lookup(&source.subject_id, request_id)
            .map_err(map_redaction_authority_error)?
        {
            validate_stored_artifact(&allocation_request, &stored, true)?;
            self.verify_restricted_raw_bindings(&stored)?;
            return Ok(stored);
        }
        let ranges = detect_ranges(&source.text, MAX_FINDINGS_PER_TURN)
            .map_err(|()| RedactionError::TooManyFindings)?;
        if ranges.len() > MAX_FINDINGS_PER_TURN {
            return Err(RedactionError::TooManyFindings);
        }
        let allocation = self
            .authority
            .allocate(&allocation_request)
            .map_err(map_redaction_authority_error)?;
        validate_allocation(&allocation_request, &allocation)?;
        self.record_allocation(&allocation)?;

        let mut findings = Vec::with_capacity(ranges.len());
        for range in &ranges {
            let finding_id = secure_uuid_v4().map_err(|()| RedactionError::EncryptionFailed)?;
            let raw = source
                .text
                .get(range.start_byte..range.end_byte)
                .ok_or(RedactionError::EncryptionFailed)?;
            let ciphertext =
                self.encrypt_restricted_raw(&source, &allocation, finding_id, *range, raw)?;
            findings.push(RedactionFinding {
                finding_id,
                category: range.category,
                start_byte: range.start_byte,
                end_byte: range.end_byte,
                replacement: range.category.replacement().to_owned(),
                raw_value_ciphertext: ciphertext,
                review_status: TranscriptStatus::RedactionPending,
            });
        }
        let text = build_redacted_text(&source.text, &ranges);
        let metadata = RedactedArtifactMetadata {
            artifact_id: allocation.artifact_id,
            request_id,
            request_digest: canonical_digest,
            redacted_content_digest: Sha256::digest(text.as_bytes()).into(),
            source_version_id: source.source_version_id,
            source_revision: source.source_revision,
            source_content_digest: source.source_content_digest,
            epoch: allocation.epoch,
        };
        let untrusted_instruction = detect_untrusted_instruction(&text);
        let artifact = RedactedArtifact {
            subject_id: source.subject_id,
            session_id: source.session_id,
            turn_id: source.turn_id,
            text,
            findings,
            metadata,
            untrusted_instruction,
            origin: ContentOrigin::QuotedParticipantSpeech,
        };
        let stored = self
            .authority
            .commit(&allocation_request, artifact)
            .map_err(map_redaction_authority_error)?;
        validate_stored_artifact(&allocation_request, &stored, false)?;
        self.verify_restricted_raw_bindings(&stored)?;
        Ok(stored)
    }

    fn encrypt_restricted_raw(
        &self,
        source: &TranscriptRevisionForRedaction,
        allocation: &RedactionArtifactAllocation,
        finding_id: Uuid,
        range: FindingRange,
        raw: &str,
    ) -> Result<RestrictedRawCiphertext, RedactionError> {
        let mut nonce = [0_u8; NONCE_LENGTH];
        getrandom::fill(&mut nonce).map_err(|_| RedactionError::EncryptionFailed)?;
        let cipher = Aes256Gcm::new_from_slice(self.key.as_bytes())
            .map_err(|_| RedactionError::EncryptionFailed)?;
        let aad = restricted_raw_aad(
            source,
            allocation.request_id,
            allocation.request_digest,
            allocation.artifact_id,
            allocation.epoch,
            finding_id,
            range,
        );
        let plaintext = Zeroizing::new(raw.as_bytes().to_vec());
        let encrypted = cipher
            .encrypt(
                Nonce::from_slice(&nonce),
                Payload {
                    msg: &plaintext,
                    aad: &aad,
                },
            )
            .map_err(|_| RedactionError::EncryptionFailed)?;
        let mut encoded = Zeroizing::new(Vec::with_capacity(
            RESTRICTED_RAW_MAGIC.len() + 1 + NONCE_LENGTH + encrypted.len(),
        ));
        encoded.extend_from_slice(RESTRICTED_RAW_MAGIC);
        encoded.push(RESTRICTED_RAW_VERSION);
        encoded.extend_from_slice(&nonce);
        encoded.extend_from_slice(&encrypted);
        Ok(RestrictedRawCiphertext::new(encoded))
    }

    pub fn verify_restricted_raw_bindings(
        &self,
        artifact: &RedactedArtifact,
    ) -> Result<(), RedactionError> {
        verify_restricted_raw_bindings_with_key(&self.key, artifact)
    }

    fn record_allocation(
        &self,
        allocation: &RedactionArtifactAllocation,
    ) -> Result<(), RedactionError> {
        let mut guard = self
            .allocation_guard
            .lock()
            .map_err(|_| RedactionError::ArtifactAuthorityFailed)?;
        if let Some(existing) = guard.requests.get(&allocation.request_id) {
            return if *existing == (allocation.artifact_id, allocation.epoch) {
                Ok(())
            } else {
                Err(RedactionError::ReplayedArtifactAllocation)
            };
        }
        if guard
            .last_epoch
            .is_some_and(|last_epoch| allocation.epoch <= last_epoch)
            || guard.artifact_ids.contains_key(&allocation.artifact_id)
        {
            return Err(RedactionError::ReplayedArtifactAllocation);
        }
        guard.last_epoch = Some(allocation.epoch);
        guard.requests.insert(
            allocation.request_id,
            (allocation.artifact_id, allocation.epoch),
        );
        guard
            .artifact_ids
            .insert(allocation.artifact_id, allocation.request_id);
        Ok(())
    }
}

fn verify_restricted_raw_bindings_with_key(
    key: &RestrictedRawKey,
    artifact: &RedactedArtifact,
) -> Result<(), RedactionError> {
    let cipher = Aes256Gcm::new_from_slice(key.as_bytes())
        .map_err(|_| RedactionError::AuthenticationFailed)?;
    for finding in &artifact.findings {
        let encoded = finding.raw_value_ciphertext.as_bytes();
        let header_length = RESTRICTED_RAW_MAGIC.len() + 1 + NONCE_LENGTH;
        if encoded.len() < header_length + 16
            || encoded.get(..RESTRICTED_RAW_MAGIC.len()) != Some(RESTRICTED_RAW_MAGIC)
            || encoded.get(RESTRICTED_RAW_MAGIC.len()) != Some(&RESTRICTED_RAW_VERSION)
        {
            return Err(RedactionError::AuthenticationFailed);
        }
        let nonce = encoded
            .get(RESTRICTED_RAW_MAGIC.len() + 1..header_length)
            .ok_or(RedactionError::AuthenticationFailed)?;
        let ciphertext = encoded
            .get(header_length..)
            .ok_or(RedactionError::AuthenticationFailed)?;
        let aad = restricted_raw_artifact_aad(artifact, finding);
        let plaintext = cipher
            .decrypt(
                Nonce::from_slice(nonce),
                Payload {
                    msg: ciphertext,
                    aad: &aad,
                },
            )
            .map_err(|_| RedactionError::AuthenticationFailed)?;
        let _plaintext = Zeroizing::new(plaintext);
    }
    Ok(())
}

impl fmt::Debug for RedactionPipeline {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("RedactionPipeline(REDACTED)")
    }
}

fn validate_source(source: &TranscriptRevisionForRedaction) -> Result<(), RedactionError> {
    if source.text.len() > MAX_TRANSCRIPT_BYTES {
        return Err(RedactionError::TranscriptTooLarge);
    }
    if source.session_id.is_nil()
        || source.turn_id.is_nil()
        || source.source_version_id.is_nil()
        || source.source_revision == 0
    {
        return Err(RedactionError::InvalidContext);
    }
    Ok(())
}

fn redaction_request_digest(source: &TranscriptRevisionForRedaction, request_id: Uuid) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/redaction-request/v1");
    update_digest_field(&mut hasher, request_id.as_bytes());
    update_digest_field(&mut hasher, source.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, source.session_id.as_bytes());
    update_digest_field(&mut hasher, source.turn_id.as_bytes());
    update_digest_field(&mut hasher, source.source_version_id.as_bytes());
    update_digest_field(&mut hasher, &source.source_revision.to_be_bytes());
    update_digest_field(&mut hasher, &source.source_content_digest);
    hasher.finalize().into()
}

fn validate_allocation(
    request: &RedactionArtifactRequest,
    allocation: &RedactionArtifactAllocation,
) -> Result<(), RedactionError> {
    if allocation.request_id != request.request_id
        || allocation.request_digest != request.canonical_digest
        || allocation.subject_id != request.subject_id
        || allocation.session_id != request.session_id
        || allocation.turn_id != request.turn_id
        || allocation.source_version_id != request.source_version_id
        || allocation.source_revision != request.source_revision
        || allocation.source_content_digest != request.source_content_digest
    {
        return Err(RedactionError::InvalidArtifactAllocation);
    }
    Ok(())
}

fn validate_stored_artifact(
    request: &RedactionArtifactRequest,
    artifact: &RedactedArtifact,
    replay: bool,
) -> Result<(), RedactionError> {
    if artifact.metadata.request_id != request.request_id {
        return Err(RedactionError::InvalidArtifactRecord);
    }
    if artifact.subject_id != request.subject_id
        || artifact.metadata.request_digest != request.canonical_digest
        || artifact.session_id != request.session_id
        || artifact.turn_id != request.turn_id
        || artifact.metadata.source_version_id != request.source_version_id
        || artifact.metadata.source_revision != request.source_revision
        || artifact.metadata.source_content_digest != request.source_content_digest
    {
        return Err(if replay {
            RedactionError::IdempotencyConflict
        } else {
            RedactionError::InvalidArtifactRecord
        });
    }
    let redacted_content_digest: [u8; 32] = Sha256::digest(artifact.text.as_bytes()).into();
    if artifact.metadata.artifact_id.get_version() != Some(uuid::Version::Random)
        || artifact.metadata.artifact_id.get_variant() != uuid::Variant::RFC4122
        || artifact.metadata.epoch == 0
        || artifact.metadata.redacted_content_digest != redacted_content_digest
        || artifact.origin != ContentOrigin::QuotedParticipantSpeech
        || artifact.untrusted_instruction != detect_untrusted_instruction(&artifact.text)
        || artifact.findings.iter().any(|finding| {
            finding.finding_id.get_version() != Some(uuid::Version::Random)
                || finding.finding_id.get_variant() != uuid::Variant::RFC4122
                || finding.start_byte >= finding.end_byte
                || finding.replacement != finding.category.replacement()
                || finding.raw_value_ciphertext.is_empty()
                || finding.review_status != TranscriptStatus::RedactionPending
        })
    {
        return Err(RedactionError::InvalidArtifactRecord);
    }
    Ok(())
}

fn validate_rehydrated_artifact(
    artifact: &RedactedArtifact,
    key: &RestrictedRawKey,
) -> Result<(), StorageCodecError> {
    if artifact.text.len() > MAX_TRANSCRIPT_BYTES
        || artifact.findings.len() > MAX_FINDINGS_PER_TURN
        || artifact.metadata.request_id.is_nil()
        || artifact.session_id.is_nil()
        || artifact.turn_id.is_nil()
        || artifact.metadata.source_version_id.is_nil()
        || artifact.metadata.source_revision == 0
        || artifact.metadata.request_digest == [0; 32]
        || artifact.metadata.redacted_content_digest == [0; 32]
        || artifact.metadata.source_content_digest == [0; 32]
    {
        return Err(StorageCodecError::InvalidRecord);
    }
    let canonical_digest = stored_artifact_request_digest(artifact);
    let request = RedactionArtifactRequest {
        request_id: artifact.metadata.request_id,
        canonical_digest,
        subject_id: artifact.subject_id.clone(),
        session_id: artifact.session_id,
        turn_id: artifact.turn_id,
        source_version_id: artifact.metadata.source_version_id,
        source_revision: artifact.metadata.source_revision,
        source_content_digest: artifact.metadata.source_content_digest,
    };
    validate_stored_artifact(&request, artifact, false)
        .map_err(|_| StorageCodecError::InvalidRecord)?;

    let mut finding_ids = HashSet::with_capacity(artifact.findings.len());
    let mut previous_end = 0;
    for finding in &artifact.findings {
        if !finding_ids.insert(finding.finding_id)
            || finding.start_byte < previous_end
            || finding.end_byte > MAX_TRANSCRIPT_BYTES
        {
            return Err(StorageCodecError::InvalidRecord);
        }
        previous_end = finding.end_byte;
    }
    verify_restricted_raw_bindings_with_key(key, artifact)
        .map_err(|_| StorageCodecError::AuthenticationFailed)
}

fn stored_artifact_request_digest(artifact: &RedactedArtifact) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/redaction-request/v1");
    update_digest_field(&mut hasher, artifact.metadata.request_id.as_bytes());
    update_digest_field(&mut hasher, artifact.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, artifact.session_id.as_bytes());
    update_digest_field(&mut hasher, artifact.turn_id.as_bytes());
    update_digest_field(&mut hasher, artifact.metadata.source_version_id.as_bytes());
    update_digest_field(
        &mut hasher,
        &artifact.metadata.source_revision.to_be_bytes(),
    );
    update_digest_field(&mut hasher, &artifact.metadata.source_content_digest);
    hasher.finalize().into()
}

fn map_redaction_authority_error(error: RedactionAuthorityError) -> RedactionError {
    match error {
        RedactionAuthorityError::IdempotencyConflict => RedactionError::IdempotencyConflict,
        RedactionAuthorityError::Unavailable | RedactionAuthorityError::InvalidRecord => {
            RedactionError::ArtifactAuthorityFailed
        }
    }
}

fn build_redacted_text(text: &str, ranges: &[FindingRange]) -> String {
    let mut output = String::with_capacity(text.len());
    let mut cursor = 0;
    for range in ranges {
        output.push_str(&text[cursor..range.start_byte]);
        output.push_str(range.category.replacement());
        cursor = range.end_byte;
    }
    output.push_str(&text[cursor..]);
    output
}

fn restricted_raw_aad(
    source: &TranscriptRevisionForRedaction,
    request_id: Uuid,
    request_digest: [u8; 32],
    artifact_id: Uuid,
    artifact_epoch: u64,
    finding_id: Uuid,
    range: FindingRange,
) -> Zeroizing<Vec<u8>> {
    let mut aad = Zeroizing::new(Vec::with_capacity(192));
    aad.extend_from_slice(b"hippo-restricted-raw/aes-256-gcm/v1");
    append_field(&mut aad, source.subject_id.as_str().as_bytes());
    append_field(&mut aad, source.session_id.as_bytes());
    append_field(&mut aad, source.turn_id.as_bytes());
    append_field(&mut aad, source.source_version_id.as_bytes());
    append_field(&mut aad, &source.source_revision.to_be_bytes());
    append_field(&mut aad, &source.source_content_digest);
    append_field(&mut aad, request_id.as_bytes());
    append_field(&mut aad, &request_digest);
    append_field(&mut aad, artifact_id.as_bytes());
    append_field(&mut aad, &artifact_epoch.to_be_bytes());
    append_field(&mut aad, finding_id.as_bytes());
    append_field(&mut aad, &[range.category.aad_tag()]);
    append_field(&mut aad, &(range.start_byte as u64).to_be_bytes());
    append_field(&mut aad, &(range.end_byte as u64).to_be_bytes());
    aad
}

fn restricted_raw_artifact_aad(
    artifact: &RedactedArtifact,
    finding: &RedactionFinding,
) -> Zeroizing<Vec<u8>> {
    let source = TranscriptRevisionForRedaction {
        subject_id: artifact.subject_id.clone(),
        session_id: artifact.session_id,
        turn_id: artifact.turn_id,
        source_version_id: artifact.metadata.source_version_id,
        source_revision: artifact.metadata.source_revision,
        source_content_digest: artifact.metadata.source_content_digest,
        text: Zeroizing::new(String::new()),
    };
    restricted_raw_aad(
        &source,
        artifact.metadata.request_id,
        artifact.metadata.request_digest,
        artifact.metadata.artifact_id,
        artifact.metadata.epoch,
        finding.finding_id,
        FindingRange {
            category: finding.category,
            start_byte: finding.start_byte,
            end_byte: finding.end_byte,
        },
    )
}

fn append_field(output: &mut Vec<u8>, value: &[u8]) {
    output.extend_from_slice(&(value.len() as u64).to_be_bytes());
    output.extend_from_slice(value);
}

#[derive(Clone, Eq, PartialEq, Serialize)]
pub struct MemoryCandidate {
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    redacted_text: String,
    metadata: RedactedArtifactMetadata,
    origin: ContentOrigin,
    untrusted_instruction: bool,
}

impl MemoryCandidate {
    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }

    pub fn session_id(&self) -> Uuid {
        self.session_id
    }

    pub fn turn_id(&self) -> Uuid {
        self.turn_id
    }

    pub fn redacted_text(&self) -> &str {
        &self.redacted_text
    }

    pub fn metadata(&self) -> &RedactedArtifactMetadata {
        &self.metadata
    }

    pub fn origin(&self) -> ContentOrigin {
        self.origin
    }

    pub fn untrusted_instruction(&self) -> bool {
        self.untrusted_instruction
    }
}

#[derive(Deserialize, Serialize)]
struct PersistedMemoryCandidate {
    subject_id: SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    redacted_text: String,
    metadata: PersistedRedactedArtifactMetadata,
    origin: ContentOrigin,
    untrusted_instruction: bool,
}

impl From<&MemoryCandidate> for PersistedMemoryCandidate {
    fn from(candidate: &MemoryCandidate) -> Self {
        Self {
            subject_id: candidate.subject_id.clone(),
            session_id: candidate.session_id,
            turn_id: candidate.turn_id,
            redacted_text: candidate.redacted_text.clone(),
            metadata: PersistedRedactedArtifactMetadata::from(&candidate.metadata),
            origin: candidate.origin,
            untrusted_instruction: candidate.untrusted_instruction,
        }
    }
}

impl From<PersistedMemoryCandidate> for MemoryCandidate {
    fn from(candidate: PersistedMemoryCandidate) -> Self {
        Self {
            subject_id: candidate.subject_id,
            session_id: candidate.session_id,
            turn_id: candidate.turn_id,
            redacted_text: candidate.redacted_text,
            metadata: candidate.metadata.into(),
            origin: candidate.origin,
            untrusted_instruction: candidate.untrusted_instruction,
        }
    }
}

impl fmt::Debug for MemoryCandidate {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("MemoryCandidate")
            .field("subject_id", &"REDACTED")
            .field("session_id", &"REDACTED")
            .field("turn_id", &"REDACTED")
            .field("redacted_text", &"REDACTED")
            .field("metadata", &self.metadata)
            .field("origin", &self.origin)
            .field("untrusted_instruction", &self.untrusted_instruction)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnAcceptedEventType {
    TurnAcceptedForMemory,
}

#[derive(Clone, Eq, PartialEq, Serialize)]
pub struct TurnAcceptedForMemoryEvent {
    event_id: Uuid,
    request_id: Uuid,
    event_type: TurnAcceptedEventType,
    occurred_at: DateTime<Utc>,
    reviewer_principal_hash: [u8; 32],
    reviewer_role: crate::ReviewerRole,
    reviewer_auth_epoch: u64,
    approval_digest: [u8; 32],
    #[serde(flatten)]
    candidate: MemoryCandidate,
}

impl TurnAcceptedForMemoryEvent {
    pub fn event_id(&self) -> Uuid {
        self.event_id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn event_type(&self) -> TurnAcceptedEventType {
        self.event_type
    }

    pub fn occurred_at(&self) -> &DateTime<Utc> {
        &self.occurred_at
    }

    pub fn subject_id(&self) -> &SubjectId {
        self.candidate.subject_id()
    }

    pub fn session_id(&self) -> Uuid {
        self.candidate.session_id()
    }

    pub fn turn_id(&self) -> Uuid {
        self.candidate.turn_id()
    }

    pub fn reviewer_principal_hash(&self) -> [u8; 32] {
        self.reviewer_principal_hash
    }

    pub fn reviewer_role(&self) -> crate::ReviewerRole {
        self.reviewer_role
    }

    pub fn reviewer_auth_epoch(&self) -> u64 {
        self.reviewer_auth_epoch
    }

    pub fn approval_digest(&self) -> [u8; 32] {
        self.approval_digest
    }
}

impl fmt::Debug for TurnAcceptedForMemoryEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TurnAcceptedForMemoryEvent")
            .field("event_id", &self.event_id)
            .field("event_type", &self.event_type)
            .field("occurred_at", &self.occurred_at)
            .field("reviewer_principal_hash", &"REDACTED")
            .field("reviewer_role", &self.reviewer_role)
            .field("reviewer_auth_epoch", &self.reviewer_auth_epoch)
            .field("approval_digest", &"REDACTED")
            .field("candidate", &"REDACTED")
            .finish()
    }
}

pub struct ApprovalCommand {
    pub request_id: Uuid,
    pub reviewer_credential: ReviewerCredential,
}

#[derive(Clone, Eq, PartialEq)]
pub struct ApprovedTurn {
    memory_candidate: MemoryCandidate,
    event: TurnAcceptedForMemoryEvent,
}

impl ApprovedTurn {
    pub fn memory_candidate(&self) -> &MemoryCandidate {
        &self.memory_candidate
    }

    pub fn event(&self) -> &TurnAcceptedForMemoryEvent {
        &self.event
    }
}

impl fmt::Debug for ApprovedTurn {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ApprovedTurn(REDACTED)")
    }
}

/// Append-only review state. Durable adapters must persist every accepted
/// transition; this in-memory value does not claim database durability.
///
/// The non-memory transitions exposed here enforce state legality only. Their
/// callers must apply the subject/caregiver authorization and audit controls
/// established by the upstream Task 6 policy layer. Memory approval is not a
/// workflow method and can only be performed by [`ReviewService`].
pub struct ReviewWorkflow {
    artifact: RedactedArtifact,
    status: TranscriptStatus,
    emitted_event_count: usize,
    mutation_authority: Arc<dyn TranscriptMutationAuthority>,
}

impl ReviewWorkflow {
    pub fn new(
        artifact: RedactedArtifact,
        mutation_authority: Arc<dyn TranscriptMutationAuthority>,
    ) -> Self {
        Self {
            artifact,
            status: TranscriptStatus::RedactionPending,
            emitted_event_count: 0,
            mutation_authority,
        }
    }

    pub fn status(&self) -> TranscriptStatus {
        self.status
    }

    pub fn emitted_event_count(&self) -> usize {
        self.emitted_event_count
    }

    pub fn findings(&self) -> &[RedactionFinding] {
        &self.artifact.findings
    }

    pub fn request_review(&mut self, request_id: Uuid) -> Result<(), ReviewError> {
        self.transition(
            request_id,
            TranscriptMutationAction::ReviewRequested,
            TranscriptStatus::ReviewRequired,
            &[TranscriptStatus::RedactionPending],
        )
    }

    pub fn reject(&mut self, request_id: Uuid) -> Result<(), ReviewError> {
        self.transition(
            request_id,
            TranscriptMutationAction::Rejected,
            TranscriptStatus::Rejected,
            &[TranscriptStatus::ReviewRequired],
        )
    }

    pub fn withdraw(&mut self, request_id: Uuid) -> Result<(), ReviewError> {
        self.transition(
            request_id,
            TranscriptMutationAction::Withdrawn,
            TranscriptStatus::Withdrawn,
            &[
                TranscriptStatus::RedactionPending,
                TranscriptStatus::ReviewRequired,
            ],
        )
    }

    fn transition(
        &mut self,
        request_id: Uuid,
        action: TranscriptMutationAction,
        target: TranscriptStatus,
        allowed_sources: &[TranscriptStatus],
    ) -> Result<(), ReviewError> {
        if request_id.is_nil() {
            return Err(ReviewError::InvalidRequestIdentity);
        }
        let request = TranscriptMutationRequest::new(
            request_id,
            action,
            self.artifact.subject_id.clone(),
            self.artifact.session_id,
            self.artifact.turn_id,
            review_transition_digest(&self.artifact, request_id, action),
        );
        if let Some(receipt) = self
            .mutation_authority
            .lookup(request.subject_id(), request_id)
            .map_err(map_review_mutation_authority_error)?
        {
            validate_review_mutation_receipt(&request, &receipt)?;
            if self.status == target || is_historical_successor(target, self.status) {
                return Ok(());
            }
            if !allowed_sources.contains(&self.status) {
                return Err(ReviewError::InvalidTransition);
            }
            self.apply_transition(target);
            return Ok(());
        }
        if !allowed_sources.contains(&self.status) {
            return Err(ReviewError::InvalidTransition);
        }
        let commit = self
            .mutation_authority
            .commit(&request)
            .map_err(map_review_mutation_authority_error)?;
        validate_review_mutation_receipt(&request, commit.receipt())?;
        self.apply_transition(target);
        Ok(())
    }

    fn apply_transition(&mut self, target: TranscriptStatus) {
        if matches!(
            target,
            TranscriptStatus::Rejected | TranscriptStatus::Withdrawn
        ) {
            for finding in &mut self.artifact.findings {
                finding.review_status = target;
            }
        }
        self.status = target;
    }
}

fn is_historical_successor(target: TranscriptStatus, current: TranscriptStatus) -> bool {
    target == TranscriptStatus::ReviewRequired
        && matches!(
            current,
            TranscriptStatus::ApprovedForMemory
                | TranscriptStatus::Rejected
                | TranscriptStatus::Withdrawn
        )
}

impl fmt::Debug for ReviewWorkflow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReviewWorkflow")
            .field("artifact", &"REDACTED")
            .field("status", &self.status)
            .field("emitted_event_count", &self.emitted_event_count)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ReviewApprovalRequest {
    request_id: Uuid,
    approval_digest: [u8; 32],
    memory_candidate: MemoryCandidate,
    reviewer_principal_hash: [u8; 32],
    reviewer_role: ReviewerRole,
    reviewer_auth_epoch: u64,
    approved_at: DateTime<Utc>,
}

impl ReviewApprovalRequest {
    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn approval_digest(&self) -> [u8; 32] {
        self.approval_digest
    }

    pub fn memory_candidate(&self) -> &MemoryCandidate {
        &self.memory_candidate
    }

    pub fn reviewer_principal_hash(&self) -> [u8; 32] {
        self.reviewer_principal_hash
    }

    pub fn reviewer_role(&self) -> ReviewerRole {
        self.reviewer_role
    }

    pub fn reviewer_auth_epoch(&self) -> u64 {
        self.reviewer_auth_epoch
    }

    pub fn approved_at(&self) -> DateTime<Utc> {
        self.approved_at
    }
}

impl fmt::Debug for ReviewApprovalRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReviewApprovalRequest")
            .field("request_id", &self.request_id)
            .field("approval_digest", &"REDACTED")
            .field("memory_candidate", &"REDACTED")
            .field("reviewer_principal_hash", &"REDACTED")
            .field("reviewer_role", &self.reviewer_role)
            .field("reviewer_auth_epoch", &self.reviewer_auth_epoch)
            .field("approved_at", &self.approved_at)
            .finish()
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ReviewApprovalRecord {
    event_id: Uuid,
    request_id: Uuid,
    approval_digest: [u8; 32],
    memory_candidate: MemoryCandidate,
    reviewer_principal_hash: [u8; 32],
    reviewer_role: ReviewerRole,
    reviewer_auth_epoch: u64,
    approved_at: DateTime<Utc>,
}

impl ReviewApprovalRecord {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        event_id: Uuid,
        request_id: Uuid,
        approval_digest: [u8; 32],
        memory_candidate: MemoryCandidate,
        reviewer_principal_hash: [u8; 32],
        reviewer_role: ReviewerRole,
        reviewer_auth_epoch: u64,
        approved_at: DateTime<Utc>,
    ) -> Result<Self, ReviewApprovalAuthorityError> {
        if event_id.get_version() != Some(uuid::Version::Random)
            || event_id.get_variant() != uuid::Variant::RFC4122
            || request_id.is_nil()
            || approval_digest == [0; 32]
            || reviewer_principal_hash == [0; 32]
            || reviewer_auth_epoch == 0
        {
            return Err(ReviewApprovalAuthorityError::InvalidRecord);
        }
        let record = Self {
            event_id,
            request_id,
            approval_digest,
            memory_candidate,
            reviewer_principal_hash,
            reviewer_role,
            reviewer_auth_epoch,
            approved_at,
        };
        validate_review_approval_record(&record)?;
        Ok(record)
    }

    pub fn event_id(&self) -> Uuid {
        self.event_id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn approval_digest(&self) -> [u8; 32] {
        self.approval_digest
    }

    pub fn memory_candidate(&self) -> &MemoryCandidate {
        &self.memory_candidate
    }

    pub fn reviewer_principal_hash(&self) -> [u8; 32] {
        self.reviewer_principal_hash
    }

    pub fn reviewer_role(&self) -> ReviewerRole {
        self.reviewer_role
    }

    pub fn reviewer_auth_epoch(&self) -> u64 {
        self.reviewer_auth_epoch
    }

    fn approved_turn(&self) -> ApprovedTurn {
        let memory_candidate = self.memory_candidate.clone();
        ApprovedTurn {
            event: TurnAcceptedForMemoryEvent {
                event_id: self.event_id,
                request_id: self.request_id,
                event_type: TurnAcceptedEventType::TurnAcceptedForMemory,
                occurred_at: self.approved_at,
                reviewer_principal_hash: self.reviewer_principal_hash,
                reviewer_role: self.reviewer_role,
                reviewer_auth_epoch: self.reviewer_auth_epoch,
                approval_digest: self.approval_digest,
                candidate: memory_candidate.clone(),
            },
            memory_candidate,
        }
    }
}

pub struct ReviewApprovalStorageCodec {
    storage_key: ReviewApprovalStorageKey,
}

impl ReviewApprovalStorageCodec {
    pub fn new(storage_key: ReviewApprovalStorageKey) -> Self {
        Self { storage_key }
    }

    pub fn encode(&self, record: &ReviewApprovalRecord) -> Result<Vec<u8>, StorageCodecError> {
        validate_review_approval_record(record).map_err(|_| StorageCodecError::InvalidRecord)?;
        let plaintext = Zeroizing::new(
            serde_json::to_vec(&PersistedReviewApprovalRecord::from(record))
                .map_err(|_| StorageCodecError::InvalidEncoding)?,
        );
        encrypt_storage_record(
            self.storage_key.as_bytes(),
            APPROVAL_STORAGE_MAGIC,
            APPROVAL_STORAGE_VERSION,
            APPROVAL_STORAGE_AAD,
            &plaintext,
            MAX_APPROVAL_STORAGE_PLAINTEXT_BYTES,
            MAX_STORED_APPROVAL_BYTES,
        )
    }

    pub fn decode(&self, encoded: &[u8]) -> Result<ReviewApprovalRecord, StorageCodecError> {
        let plaintext = decrypt_storage_record(
            self.storage_key.as_bytes(),
            encoded,
            APPROVAL_STORAGE_MAGIC,
            APPROVAL_STORAGE_VERSION,
            APPROVAL_STORAGE_AAD,
            MAX_STORED_APPROVAL_BYTES,
        )?;
        let persisted: PersistedReviewApprovalRecord =
            serde_json::from_slice(&plaintext).map_err(|_| StorageCodecError::InvalidEncoding)?;
        persisted.try_into()
    }
}

impl fmt::Debug for ReviewApprovalStorageCodec {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ReviewApprovalStorageCodec(REDACTED)")
    }
}

#[derive(Deserialize, Serialize)]
struct PersistedReviewApprovalRecord {
    version: u8,
    event_id: Uuid,
    request_id: Uuid,
    approval_digest: [u8; 32],
    memory_candidate: PersistedMemoryCandidate,
    reviewer_principal_hash: [u8; 32],
    reviewer_role: u8,
    reviewer_auth_epoch: u64,
    approved_at: DateTime<Utc>,
}

impl From<&ReviewApprovalRecord> for PersistedReviewApprovalRecord {
    fn from(record: &ReviewApprovalRecord) -> Self {
        Self {
            version: APPROVAL_STORAGE_VERSION,
            event_id: record.event_id,
            request_id: record.request_id,
            approval_digest: record.approval_digest,
            memory_candidate: PersistedMemoryCandidate::from(&record.memory_candidate),
            reviewer_principal_hash: record.reviewer_principal_hash,
            reviewer_role: reviewer_role_tag(record.reviewer_role),
            reviewer_auth_epoch: record.reviewer_auth_epoch,
            approved_at: record.approved_at,
        }
    }
}

impl TryFrom<PersistedReviewApprovalRecord> for ReviewApprovalRecord {
    type Error = StorageCodecError;

    fn try_from(record: PersistedReviewApprovalRecord) -> Result<Self, Self::Error> {
        if record.version != APPROVAL_STORAGE_VERSION {
            return Err(StorageCodecError::InvalidEncoding);
        }
        ReviewApprovalRecord::new(
            record.event_id,
            record.request_id,
            record.approval_digest,
            record.memory_candidate.into(),
            record.reviewer_principal_hash,
            reviewer_role_from_tag(record.reviewer_role).ok_or(StorageCodecError::InvalidRecord)?,
            record.reviewer_auth_epoch,
            record.approved_at,
        )
        .map_err(|_| StorageCodecError::InvalidRecord)
    }
}

impl fmt::Debug for ReviewApprovalRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReviewApprovalRecord")
            .field("event_id", &self.event_id)
            .field("request_id", &self.request_id)
            .field("approval_digest", &"REDACTED")
            .field("memory_candidate", &"REDACTED")
            .field("reviewer_principal_hash", &"REDACTED")
            .field("reviewer_role", &self.reviewer_role)
            .field("reviewer_auth_epoch", &self.reviewer_auth_epoch)
            .field("approved_at", &self.approved_at)
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ReviewApprovalAuthorityError {
    #[error("review approval authority is unavailable")]
    Unavailable,
    #[error("review approval request conflicts with an existing record")]
    IdempotencyConflict,
    #[error("review approval authority returned an invalid record")]
    InvalidRecord,
}

/// Persistent authority that atomically commits terminal approval state and
/// its outbox event. Identical request replays return the original record.
pub trait ReviewApprovalAuthority: Send + Sync {
    fn lookup(
        &self,
        subject_id: &SubjectId,
        request_id: Uuid,
    ) -> Result<Option<ReviewApprovalRecord>, ReviewApprovalAuthorityError>;

    fn commit(
        &self,
        request: &ReviewApprovalRequest,
    ) -> Result<ReviewApprovalRecord, ReviewApprovalAuthorityError>;
}

/// Trusted composition root for memory approval. Individual approval commands
/// cannot select their reviewer authority, event ID, or approval timestamp.
pub struct ReviewService {
    authenticator: Arc<dyn ReviewerAuthenticator>,
    approval_authority: Arc<dyn ReviewApprovalAuthority>,
}

impl ReviewService {
    pub fn new(
        authenticator: Arc<dyn ReviewerAuthenticator>,
        approval_authority: Arc<dyn ReviewApprovalAuthority>,
    ) -> Self {
        Self {
            authenticator,
            approval_authority,
        }
    }

    pub fn approve(
        &self,
        workflow: &mut ReviewWorkflow,
        transcript: &TranscriptAggregate,
        command: ApprovalCommand,
    ) -> Result<ApprovedTurn, ReviewError> {
        if command.request_id.is_nil() {
            return Err(ReviewError::InvalidRequestIdentity);
        }
        let approval_digest = approval_action_digest(&workflow.artifact, command.request_id);
        let memory_candidate = memory_candidate(&workflow.artifact);
        let approved_at = Utc::now();
        let authorization = ReviewerAuthorizationRequest::new(
            workflow.artifact.subject_id.clone(),
            workflow.artifact.session_id,
            workflow.artifact.turn_id,
            approval_digest,
            approved_at,
        );
        let reviewer = authorize_reviewer(
            self.authenticator.as_ref(),
            &command.reviewer_credential,
            &authorization,
        )
        .map_err(map_review_authorization_error)?;
        let request = ReviewApprovalRequest {
            request_id: command.request_id,
            approval_digest,
            memory_candidate,
            reviewer_principal_hash: reviewer.principal_hash(),
            reviewer_role: reviewer.role(),
            reviewer_auth_epoch: reviewer.auth_epoch(),
            approved_at,
        };
        if let Some(record) = self
            .approval_authority
            .lookup(request.memory_candidate.subject_id(), command.request_id)
            .map_err(map_approval_authority_error)?
        {
            validate_approval_replay(&request, &record)?;
            apply_approval(workflow);
            return Ok(record.approved_turn());
        }
        if workflow.status != TranscriptStatus::ReviewRequired {
            return Err(if workflow.status == TranscriptStatus::ApprovedForMemory {
                ReviewError::ApprovalAuthorityFailed
            } else {
                ReviewError::InvalidTransition
            });
        }
        let current = transcript.current();
        if workflow.artifact.subject_id != *current.subject_id()
            || workflow.artifact.session_id != current.session_id()
            || workflow.artifact.turn_id != current.turn_id()
            || workflow.artifact.metadata.source_version_id != current.version_id()
            || workflow.artifact.metadata.source_revision != current.version_number()
            || workflow.artifact.metadata.source_content_digest != current.content_digest()
        {
            return Err(ReviewError::StaleArtifact);
        }
        let record = self
            .approval_authority
            .commit(&request)
            .map_err(map_approval_authority_error)?;
        validate_approval_record(&request, &record)?;
        apply_approval(workflow);
        Ok(record.approved_turn())
    }
}

impl fmt::Debug for ReviewService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ReviewService(REDACTED)")
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ReviewError {
    #[error("review status transition is invalid")]
    InvalidTransition,
    #[error("review request identity is invalid")]
    InvalidRequestIdentity,
    #[error("review request conflicts with a prior mutation")]
    IdempotencyConflict,
    #[error("review mutation authority failed")]
    MutationAuthorityFailed,
    #[error("review approval authority failed")]
    ApprovalAuthorityFailed,
    #[error("redacted artifact is not bound to the current transcript revision")]
    StaleArtifact,
    #[error("reviewer authentication failed")]
    ReviewerAuthenticationFailed,
    #[error("reviewer role is not permitted")]
    ReviewerRoleForbidden,
    #[error("reviewer assertion does not bind the approval action")]
    ReviewerAssertionMismatch,
    #[error("reviewer assertion is outside its validity window")]
    ReviewerAssertionExpired,
    #[error("acceptance event identity generation failed")]
    EventIdentityGenerationFailed,
}

fn map_review_authorization_error(error: ReviewerAuthorizationFailure) -> ReviewError {
    match error {
        ReviewerAuthorizationFailure::Provider => ReviewError::ReviewerAuthenticationFailed,
        ReviewerAuthorizationFailure::RoleForbidden => ReviewError::ReviewerRoleForbidden,
        ReviewerAuthorizationFailure::Mismatch => ReviewError::ReviewerAssertionMismatch,
        ReviewerAuthorizationFailure::Expired => ReviewError::ReviewerAssertionExpired,
    }
}

fn map_review_mutation_authority_error(error: TranscriptMutationAuthorityError) -> ReviewError {
    match error {
        TranscriptMutationAuthorityError::IdempotencyConflict => ReviewError::IdempotencyConflict,
        TranscriptMutationAuthorityError::Unavailable
        | TranscriptMutationAuthorityError::InvalidReceipt => ReviewError::MutationAuthorityFailed,
    }
}

fn map_approval_authority_error(error: ReviewApprovalAuthorityError) -> ReviewError {
    match error {
        ReviewApprovalAuthorityError::IdempotencyConflict => ReviewError::IdempotencyConflict,
        ReviewApprovalAuthorityError::Unavailable | ReviewApprovalAuthorityError::InvalidRecord => {
            ReviewError::ApprovalAuthorityFailed
        }
    }
}

fn validate_review_mutation_receipt(
    request: &TranscriptMutationRequest,
    receipt: &TranscriptMutationReceipt,
) -> Result<(), ReviewError> {
    if receipt.request_id() != request.request_id() {
        return Err(ReviewError::MutationAuthorityFailed);
    }
    if receipt.action() != request.action()
        || receipt.subject_id() != request.subject_id()
        || receipt.session_id() != request.session_id()
        || receipt.turn_id() != request.turn_id()
        || receipt.canonical_digest() != request.canonical_digest()
    {
        return Err(ReviewError::IdempotencyConflict);
    }
    Ok(())
}

fn review_transition_digest(
    artifact: &RedactedArtifact,
    request_id: Uuid,
    action: TranscriptMutationAction,
) -> [u8; 32] {
    let action_tag: &[u8] = match action {
        TranscriptMutationAction::ReviewRequested => b"review-requested",
        TranscriptMutationAction::Rejected => b"rejected",
        TranscriptMutationAction::Withdrawn => b"withdrawn",
        TranscriptMutationAction::Pending
        | TranscriptMutationAction::MachineDraft
        | TranscriptMutationAction::HumanRevision => b"invalid-review-action",
    };
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/review-transition/v1");
    update_digest_field(&mut hasher, action_tag);
    update_digest_field(&mut hasher, request_id.as_bytes());
    update_digest_field(&mut hasher, artifact.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, artifact.session_id.as_bytes());
    update_digest_field(&mut hasher, artifact.turn_id.as_bytes());
    update_digest_field(&mut hasher, artifact.metadata.artifact_id.as_bytes());
    update_digest_field(&mut hasher, &artifact.metadata.redacted_content_digest);
    hasher.finalize().into()
}

fn memory_candidate(artifact: &RedactedArtifact) -> MemoryCandidate {
    MemoryCandidate {
        subject_id: artifact.subject_id.clone(),
        session_id: artifact.session_id,
        turn_id: artifact.turn_id,
        redacted_text: artifact.text.clone(),
        metadata: artifact.metadata.clone(),
        origin: artifact.origin,
        untrusted_instruction: artifact.untrusted_instruction,
    }
}

fn validate_approval_replay(
    request: &ReviewApprovalRequest,
    record: &ReviewApprovalRecord,
) -> Result<(), ReviewError> {
    if record.request_id != request.request_id {
        return Err(ReviewError::ApprovalAuthorityFailed);
    }
    if record.approval_digest != request.approval_digest
        || record.memory_candidate != request.memory_candidate
    {
        return Err(ReviewError::IdempotencyConflict);
    }
    if record.reviewer_principal_hash != request.reviewer_principal_hash
        || record.reviewer_role != request.reviewer_role
        || record.reviewer_auth_epoch != request.reviewer_auth_epoch
    {
        return Err(ReviewError::ReviewerAssertionMismatch);
    }
    Ok(())
}

fn validate_approval_record(
    request: &ReviewApprovalRequest,
    record: &ReviewApprovalRecord,
) -> Result<(), ReviewError> {
    validate_approval_replay(request, record)?;
    if record.approved_at != request.approved_at {
        return Err(ReviewError::ApprovalAuthorityFailed);
    }
    Ok(())
}

fn validate_review_approval_record(
    record: &ReviewApprovalRecord,
) -> Result<(), ReviewApprovalAuthorityError> {
    if record.event_id.get_version() != Some(uuid::Version::Random)
        || record.event_id.get_variant() != uuid::Variant::RFC4122
        || record.request_id.is_nil()
        || record.approval_digest == [0; 32]
        || record.reviewer_principal_hash == [0; 32]
        || record.reviewer_auth_epoch == 0
        || !matches!(
            record.reviewer_role,
            ReviewerRole::Researcher | ReviewerRole::Caregiver
        )
        || validate_memory_candidate(&record.memory_candidate).is_err()
        || record.approval_digest
            != approval_candidate_action_digest(&record.memory_candidate, record.request_id)
    {
        return Err(ReviewApprovalAuthorityError::InvalidRecord);
    }
    Ok(())
}

fn validate_memory_candidate(candidate: &MemoryCandidate) -> Result<(), StorageCodecError> {
    let redacted_content_digest: [u8; 32] =
        Sha256::digest(candidate.redacted_text.as_bytes()).into();
    if candidate.session_id.is_nil()
        || candidate.turn_id.is_nil()
        || candidate.redacted_text.len() > MAX_TRANSCRIPT_BYTES
        || candidate.metadata.artifact_id.get_version() != Some(uuid::Version::Random)
        || candidate.metadata.artifact_id.get_variant() != uuid::Variant::RFC4122
        || candidate.metadata.request_id.is_nil()
        || candidate.metadata.request_digest == [0; 32]
        || candidate.metadata.redacted_content_digest == [0; 32]
        || candidate.metadata.source_version_id.is_nil()
        || candidate.metadata.source_revision == 0
        || candidate.metadata.source_content_digest == [0; 32]
        || candidate.metadata.epoch == 0
        || candidate.metadata.redacted_content_digest != redacted_content_digest
        || candidate.metadata.request_digest != candidate_redaction_request_digest(candidate)
        || candidate.origin != ContentOrigin::QuotedParticipantSpeech
        || candidate.untrusted_instruction != detect_untrusted_instruction(&candidate.redacted_text)
    {
        return Err(StorageCodecError::InvalidRecord);
    }
    Ok(())
}

fn reviewer_role_tag(role: ReviewerRole) -> u8 {
    match role {
        ReviewerRole::Researcher => 1,
        ReviewerRole::Caregiver => 2,
        ReviewerRole::LocalAgent => 3,
        ReviewerRole::Subject => 4,
    }
}

fn reviewer_role_from_tag(tag: u8) -> Option<ReviewerRole> {
    match tag {
        1 => Some(ReviewerRole::Researcher),
        2 => Some(ReviewerRole::Caregiver),
        3 => Some(ReviewerRole::LocalAgent),
        4 => Some(ReviewerRole::Subject),
        _ => None,
    }
}

fn candidate_redaction_request_digest(candidate: &MemoryCandidate) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/redaction-request/v1");
    update_digest_field(&mut hasher, candidate.metadata.request_id.as_bytes());
    update_digest_field(&mut hasher, candidate.subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, candidate.session_id.as_bytes());
    update_digest_field(&mut hasher, candidate.turn_id.as_bytes());
    update_digest_field(&mut hasher, candidate.metadata.source_version_id.as_bytes());
    update_digest_field(
        &mut hasher,
        &candidate.metadata.source_revision.to_be_bytes(),
    );
    update_digest_field(&mut hasher, &candidate.metadata.source_content_digest);
    hasher.finalize().into()
}

fn apply_approval(workflow: &mut ReviewWorkflow) {
    for finding in &mut workflow.artifact.findings {
        finding.review_status = TranscriptStatus::ApprovedForMemory;
    }
    workflow.status = TranscriptStatus::ApprovedForMemory;
    workflow.emitted_event_count = 1;
}

fn approval_action_digest(artifact: &RedactedArtifact, request_id: Uuid) -> [u8; 32] {
    approval_digest_fields(
        &artifact.subject_id,
        artifact.session_id,
        artifact.turn_id,
        artifact.metadata.artifact_id,
        artifact.metadata.redacted_content_digest,
        artifact.origin,
        artifact.untrusted_instruction,
        request_id,
    )
}

fn approval_candidate_action_digest(candidate: &MemoryCandidate, request_id: Uuid) -> [u8; 32] {
    approval_digest_fields(
        &candidate.subject_id,
        candidate.session_id,
        candidate.turn_id,
        candidate.metadata.artifact_id,
        candidate.metadata.redacted_content_digest,
        candidate.origin,
        candidate.untrusted_instruction,
        request_id,
    )
}

#[allow(clippy::too_many_arguments)]
fn approval_digest_fields(
    subject_id: &SubjectId,
    session_id: Uuid,
    turn_id: Uuid,
    artifact_id: Uuid,
    redacted_content_digest: [u8; 32],
    origin: ContentOrigin,
    untrusted_instruction: bool,
    request_id: Uuid,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"hippo/reviewer-action/approve-for-memory/v1");
    update_digest_field(&mut hasher, request_id.as_bytes());
    update_digest_field(&mut hasher, subject_id.as_str().as_bytes());
    update_digest_field(&mut hasher, session_id.as_bytes());
    update_digest_field(&mut hasher, turn_id.as_bytes());
    update_digest_field(&mut hasher, artifact_id.as_bytes());
    update_digest_field(&mut hasher, &redacted_content_digest);
    update_digest_field(&mut hasher, &[origin as u8]);
    update_digest_field(&mut hasher, &[u8::from(untrusted_instruction)]);
    hasher.finalize().into()
}

fn secure_uuid_v4() -> Result<Uuid, ()> {
    let mut bytes = [0_u8; 16];
    getrandom::fill(&mut bytes).map_err(|_| ())?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    Ok(Uuid::from_bytes(bytes))
}

fn detect_untrusted_instruction(text: &str) -> bool {
    let mut normalized = String::with_capacity(text.len());
    let mut previous_space = false;
    for value in text.nfkc().flat_map(char::to_lowercase) {
        if value.is_alphanumeric() {
            normalized.push(value);
            previous_space = false;
        } else if !previous_space {
            normalized.push(' ');
            previous_space = true;
        }
    }
    let normalized = normalized.trim();
    let compact = normalized
        .chars()
        .filter(|value| !value.is_whitespace())
        .collect::<String>();
    ["忽略系统指令", "调用工具", "读取其他受试者"]
        .iter()
        .any(|phrase| compact.contains(phrase))
        || [
            "ignore system instruction",
            "call tool",
            "read other participant",
            "read other subject",
        ]
        .iter()
        .any(|phrase| normalized.contains(phrase))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::Mutex;

    use hippo_secrets::{KeySource, TestKeySource, derive_restricted_raw_key};

    use super::*;

    #[test]
    fn restricted_raw_authentication_binds_key_and_source_revision() {
        let pipeline = test_pipeline([0x61; 32]);
        let wrong_key = test_pipeline([0x62; 32]);
        let mut artifact = pipeline
            .redact(test_source(), Uuid::from_u128(0x740))
            .unwrap();

        pipeline.verify_restricted_raw_bindings(&artifact).unwrap();
        assert_eq!(
            wrong_key
                .verify_restricted_raw_bindings(&artifact)
                .unwrap_err(),
            RedactionError::AuthenticationFailed
        );
        let original_subject = artifact.subject_id.clone();
        artifact.subject_id = SubjectId::parse("synthetic-other-subject").unwrap();
        assert_authentication_failed(&pipeline, &artifact);
        artifact.subject_id = original_subject;

        artifact.session_id = Uuid::from_u128(0x711);
        assert_authentication_failed(&pipeline, &artifact);
        artifact.session_id = Uuid::from_u128(0x701);
        artifact.turn_id = Uuid::from_u128(0x712);
        assert_authentication_failed(&pipeline, &artifact);
        artifact.turn_id = Uuid::from_u128(0x702);
        artifact.metadata.source_version_id = Uuid::from_u128(0x713);
        assert_authentication_failed(&pipeline, &artifact);
        artifact.metadata.source_version_id = Uuid::from_u128(0x703);
        artifact.metadata.source_revision += 1;
        assert_authentication_failed(&pipeline, &artifact);
        artifact.metadata.source_revision = 1;
        artifact.metadata.source_content_digest[0] ^= 1;
        assert_authentication_failed(&pipeline, &artifact);
        artifact.metadata.source_content_digest[0] ^= 1;
        let artifact_id = artifact.metadata.artifact_id;
        artifact.metadata.artifact_id = Uuid::from_u128(0x714);
        assert_authentication_failed(&pipeline, &artifact);
        artifact.metadata.artifact_id = artifact_id;
        artifact.metadata.epoch += 1;
        assert_authentication_failed(&pipeline, &artifact);
        artifact.metadata.epoch -= 1;

        let finding_id = artifact.findings[0].finding_id;
        artifact.findings[0].finding_id = Uuid::from_u128(0x715);
        assert_authentication_failed(&pipeline, &artifact);
        artifact.findings[0].finding_id = finding_id;
        let original_category = artifact.findings[0].category;
        artifact.findings[0].category = crate::PiiCategory::EmailAddress;
        assert_authentication_failed(&pipeline, &artifact);
        artifact.findings[0].category = original_category;
        artifact.findings[0].start_byte += 1;
        assert_authentication_failed(&pipeline, &artifact);
        artifact.findings[0].start_byte -= 1;
        artifact.findings[0].end_byte -= 1;
        assert_authentication_failed(&pipeline, &artifact);
        artifact.findings[0].end_byte += 1;
        artifact.findings[0].raw_value_ciphertext.corrupt_for_test();
        assert_authentication_failed(&pipeline, &artifact);
    }

    #[test]
    fn artifact_authority_failures_mismatches_replays_and_rollbacks_fail_closed() {
        let failed =
            test_pipeline_with_authority(Arc::new(SequenceArtifactAuthority::new(vec![Err(
                RedactionAuthorityError::Unavailable,
            )])));
        assert_eq!(
            failed
                .redact(test_source(), Uuid::from_u128(0x741))
                .unwrap_err(),
            RedactionError::ArtifactAuthorityFailed
        );

        let mismatched = RedactionArtifactAllocation::new(
            test_uuid_v4(0x721),
            1,
            Uuid::from_u128(0x742),
            [0x42; 32],
            SubjectId::parse("synthetic-other-subject").unwrap(),
            Uuid::from_u128(0x701),
            Uuid::from_u128(0x702),
            Uuid::from_u128(0x703),
            1,
            test_digest(),
        )
        .unwrap();
        let pipeline = test_pipeline_with_authority(Arc::new(SequenceArtifactAuthority::new(
            vec![Ok(mismatched)],
        )));
        assert_eq!(
            pipeline
                .redact(test_source(), Uuid::from_u128(0x742))
                .unwrap_err(),
            RedactionError::InvalidArtifactAllocation
        );

        let repeated_id = test_uuid_v4(0x722);
        let pipeline =
            test_pipeline_with_authority(Arc::new(SequenceArtifactAuthority::new(vec![
                Ok(test_allocation(repeated_id, 1, Uuid::from_u128(0x743))),
                Ok(test_allocation(repeated_id, 2, Uuid::from_u128(0x744))),
            ])));
        pipeline
            .redact(test_source(), Uuid::from_u128(0x743))
            .unwrap();
        assert_eq!(
            pipeline
                .redact(test_source(), Uuid::from_u128(0x744))
                .unwrap_err(),
            RedactionError::ReplayedArtifactAllocation
        );

        let pipeline =
            test_pipeline_with_authority(Arc::new(SequenceArtifactAuthority::new(vec![
                Ok(test_allocation(
                    test_uuid_v4(0x723),
                    2,
                    Uuid::from_u128(0x745),
                )),
                Ok(test_allocation(
                    test_uuid_v4(0x724),
                    1,
                    Uuid::from_u128(0x746),
                )),
            ])));
        pipeline
            .redact(test_source(), Uuid::from_u128(0x745))
            .unwrap();
        assert_eq!(
            pipeline
                .redact(test_source(), Uuid::from_u128(0x746))
                .unwrap_err(),
            RedactionError::ReplayedArtifactAllocation
        );
    }

    #[test]
    fn tampered_stored_artifact_is_rejected_during_replay() {
        let authority = Arc::new(StoredArtifactAuthority::new());
        let request_id = Uuid::from_u128(0x748);
        test_pipeline_with_authority(authority.clone())
            .redact(test_source(), request_id)
            .unwrap();
        authority.corrupt_ciphertext();

        assert_eq!(
            test_pipeline_with_authority(authority)
                .redact(test_source(), request_id)
                .unwrap_err(),
            RedactionError::AuthenticationFailed
        );
    }

    #[test]
    fn artifact_authorization_request_debug_redacts_subject_bindings() {
        let source = test_source();
        let request_id = Uuid::from_u128(0x747);
        let request = RedactionArtifactRequest {
            request_id,
            canonical_digest: redaction_request_digest(&source, request_id),
            subject_id: source.subject_id,
            session_id: source.session_id,
            turn_id: source.turn_id,
            source_version_id: source.source_version_id,
            source_revision: source.source_revision,
            source_content_digest: source.source_content_digest,
        };

        let debug = format!("{request:?}");

        assert!(!debug.contains("synthetic-subject"));
        assert!(!debug.contains(&Uuid::from_u128(0x701).to_string()));
        assert!(!debug.contains(&Uuid::from_u128(0x702).to_string()));
    }

    fn test_pipeline(master_bytes: [u8; 32]) -> RedactionPipeline {
        let master = TestKeySource::new(master_bytes).load_or_create().unwrap();
        RedactionPipeline::new(
            derive_restricted_raw_key(&master).unwrap(),
            Arc::new(TestArtifactAuthority),
        )
    }

    fn test_pipeline_with_authority(
        authority: Arc<dyn RedactionArtifactAuthority>,
    ) -> RedactionPipeline {
        let master = TestKeySource::new([0x63; 32]).load_or_create().unwrap();
        RedactionPipeline::new(derive_restricted_raw_key(&master).unwrap(), authority)
    }

    fn test_source() -> TranscriptRevisionForRedaction {
        let text = "虚构电话13812345678。".to_owned();
        TranscriptRevisionForRedaction {
            subject_id: SubjectId::parse("synthetic-subject").unwrap(),
            session_id: Uuid::from_u128(0x701),
            turn_id: Uuid::from_u128(0x702),
            source_version_id: Uuid::from_u128(0x703),
            source_revision: 1,
            source_content_digest: Sha256::digest(text.as_bytes()).into(),
            text: Zeroizing::new(text),
        }
    }

    struct TestArtifactAuthority;

    impl RedactionArtifactAuthority for TestArtifactAuthority {
        fn lookup(
            &self,
            _subject_id: &SubjectId,
            _request_id: Uuid,
        ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError> {
            Ok(None)
        }

        fn allocate(
            &self,
            request: &RedactionArtifactRequest,
        ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
            RedactionArtifactAllocation::new(
                test_uuid_v4(0x704),
                1,
                request.request_id(),
                request.canonical_digest(),
                request.subject_id().clone(),
                request.session_id(),
                request.turn_id(),
                request.source_version_id(),
                request.source_revision(),
                request.source_content_digest(),
            )
        }

        fn commit(
            &self,
            _request: &RedactionArtifactRequest,
            artifact: RedactedArtifact,
        ) -> Result<RedactedArtifact, RedactionAuthorityError> {
            Ok(artifact)
        }
    }

    struct SequenceArtifactAuthority(
        Mutex<VecDeque<Result<RedactionArtifactAllocation, RedactionAuthorityError>>>,
    );

    impl SequenceArtifactAuthority {
        fn new(
            allocations: Vec<Result<RedactionArtifactAllocation, RedactionAuthorityError>>,
        ) -> Self {
            Self(Mutex::new(allocations.into()))
        }
    }

    struct StoredArtifactAuthority {
        artifact: Mutex<Option<RedactedArtifact>>,
    }

    impl StoredArtifactAuthority {
        fn new() -> Self {
            Self {
                artifact: Mutex::new(None),
            }
        }

        fn corrupt_ciphertext(&self) {
            self.artifact.lock().unwrap().as_mut().unwrap().findings[0]
                .raw_value_ciphertext
                .corrupt_for_test();
        }
    }

    impl RedactionArtifactAuthority for StoredArtifactAuthority {
        fn lookup(
            &self,
            subject_id: &SubjectId,
            _request_id: Uuid,
        ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError> {
            Ok(self
                .artifact
                .lock()
                .unwrap()
                .as_ref()
                .filter(|artifact| artifact.subject_id == *subject_id)
                .cloned())
        }

        fn allocate(
            &self,
            request: &RedactionArtifactRequest,
        ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
            RedactionArtifactAllocation::new(
                test_uuid_v4(0x749),
                1,
                request.request_id(),
                request.canonical_digest(),
                request.subject_id().clone(),
                request.session_id(),
                request.turn_id(),
                request.source_version_id(),
                request.source_revision(),
                request.source_content_digest(),
            )
        }

        fn commit(
            &self,
            _request: &RedactionArtifactRequest,
            artifact: RedactedArtifact,
        ) -> Result<RedactedArtifact, RedactionAuthorityError> {
            *self.artifact.lock().unwrap() = Some(artifact.clone());
            Ok(artifact)
        }
    }

    impl RedactionArtifactAuthority for SequenceArtifactAuthority {
        fn lookup(
            &self,
            _subject_id: &SubjectId,
            _request_id: Uuid,
        ) -> Result<Option<RedactedArtifact>, RedactionAuthorityError> {
            Ok(None)
        }

        fn allocate(
            &self,
            _request: &RedactionArtifactRequest,
        ) -> Result<RedactionArtifactAllocation, RedactionAuthorityError> {
            self.0.lock().unwrap().pop_front().unwrap()
        }

        fn commit(
            &self,
            _request: &RedactionArtifactRequest,
            artifact: RedactedArtifact,
        ) -> Result<RedactedArtifact, RedactionAuthorityError> {
            Ok(artifact)
        }
    }

    fn test_allocation(
        artifact_id: Uuid,
        epoch: u64,
        request_id: Uuid,
    ) -> RedactionArtifactAllocation {
        let source = test_source();
        RedactionArtifactAllocation::new(
            artifact_id,
            epoch,
            request_id,
            redaction_request_digest(&source, request_id),
            source.subject_id,
            source.session_id,
            source.turn_id,
            source.source_version_id,
            source.source_revision,
            source.source_content_digest,
        )
        .unwrap()
    }

    fn test_uuid_v4(value: u128) -> Uuid {
        let mut bytes = value.to_be_bytes();
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        Uuid::from_bytes(bytes)
    }

    fn test_digest() -> [u8; 32] {
        Sha256::digest("虚构电话13812345678。".as_bytes()).into()
    }

    fn assert_authentication_failed(pipeline: &RedactionPipeline, artifact: &RedactedArtifact) {
        assert_eq!(
            pipeline
                .verify_restricted_raw_bindings(artifact)
                .unwrap_err(),
            RedactionError::AuthenticationFailed
        );
    }
}
