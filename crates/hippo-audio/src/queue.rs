use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use hippo_domain::{ConsentScope, ConsentState};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::provider::{
    AsrError, AsrInputKind, AsrProvider, AsrRequest, AsrResult, DataBoundary, sha256_hex,
};
use crate::quality::{QualityAssessment, assess};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TranscriptionJob {
    pub recording_id: String,
    pub subject_id: String,
    pub audio_bytes: Vec<u8>,
    pub consent_state: ConsentState,
    pub created_at_ms: u64,
}

impl TranscriptionJob {
    pub fn new(
        recording_id: impl Into<String>,
        subject_id: impl Into<String>,
        audio_bytes: Vec<u8>,
        consent_state: ConsentState,
    ) -> Self {
        Self {
            recording_id: recording_id.into(),
            subject_id: subject_id.into(),
            audio_bytes,
            consent_state,
            created_at_ms: now_ms(),
        }
    }

    pub fn evidence_hash(&self) -> String {
        let mut payload = Vec::new();
        payload.extend_from_slice(self.recording_id.as_bytes());
        payload.push(0);
        payload.extend_from_slice(self.subject_id.as_bytes());
        payload.push(0);
        payload.extend_from_slice(&self.audio_bytes);
        sha256_hex(&payload)
    }

    pub fn as_request(&self) -> AsrRequest {
        AsrRequest::new(
            self.recording_id.clone(),
            self.subject_id.clone(),
            self.audio_bytes.clone(),
            self.consent_state.clone(),
        )
        .with_input_kind(AsrInputKind::RawAudio)
        .with_consent_version(self.consent_state_snapshot())
    }

    fn consent_state_snapshot(&self) -> String {
        serde_json::to_string(&self.consent_state).unwrap_or_else(|_| "unavailable".to_owned())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TranscriptionStatus {
    Queued,
    Processing,
    PendingConsent,
    PendingProvider,
    DraftReady,
    ReviewRequired,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TranscriptionOutcome {
    pub recording_id: String,
    pub status: TranscriptionStatus,
    pub request_hash: Option<String>,
    pub result: Option<AsrResult>,
    pub quality: Option<QualityAssessment>,
}

impl TranscriptionOutcome {
    pub fn pending(recording_id: impl Into<String>, status: TranscriptionStatus) -> Self {
        Self {
            recording_id: recording_id.into(),
            status,
            request_hash: None,
            result: None,
            quality: None,
        }
    }

    pub fn pending_with_hash(
        recording_id: impl Into<String>,
        status: TranscriptionStatus,
        request_hash: impl Into<String>,
    ) -> Self {
        Self {
            recording_id: recording_id.into(),
            status,
            request_hash: Some(request_hash.into()),
            result: None,
            quality: None,
        }
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum TranscriptionQueueError {
    #[error("transcription job not found: {0}")]
    NotFound(String),
    #[error("transcription job already exists: {0}")]
    DuplicateJob(String),
    #[error("transcription job is invalid: {0}")]
    InvalidJob(String),
}

struct StoredJob {
    job: TranscriptionJob,
    status: TranscriptionStatus,
    evidence_hash: String,
    last_result: Option<AsrResult>,
    last_quality: Option<QualityAssessment>,
    last_request_hash: Option<String>,
}

pub struct TranscriptionQueue {
    provider: Arc<dyn AsrProvider>,
    jobs: HashMap<String, StoredJob>,
}

impl TranscriptionQueue {
    pub fn new(provider: Arc<dyn AsrProvider>) -> Self {
        Self {
            provider,
            jobs: HashMap::new(),
        }
    }

    pub fn enqueue(&mut self, job: TranscriptionJob) -> Result<(), TranscriptionQueueError> {
        validate_job(&job)?;

        if self.jobs.contains_key(&job.recording_id) {
            return Err(TranscriptionQueueError::DuplicateJob(job.recording_id));
        }

        let evidence_hash = job.evidence_hash();
        self.jobs.insert(
            job.recording_id.clone(),
            StoredJob {
                job,
                status: TranscriptionStatus::Queued,
                evidence_hash,
                last_result: None,
                last_quality: None,
                last_request_hash: None,
            },
        );
        Ok(())
    }

    pub fn evidence_exists(&self, recording_id: &str) -> bool {
        self.jobs
            .get(recording_id)
            .map(|record| !record.evidence_hash.is_empty())
            .unwrap_or(false)
    }

    pub async fn process(
        &mut self,
        recording_id: &str,
    ) -> Result<TranscriptionOutcome, TranscriptionQueueError> {
        self.process_internal(recording_id).await
    }

    pub async fn process_without_scope(
        &mut self,
        recording_id: &str,
    ) -> Result<TranscriptionOutcome, TranscriptionQueueError> {
        self.process_internal(recording_id).await
    }

    async fn process_internal(
        &mut self,
        recording_id: &str,
    ) -> Result<TranscriptionOutcome, TranscriptionQueueError> {
        let provider = Arc::clone(&self.provider);
        let job = {
            let stored = self
                .jobs
                .get_mut(recording_id)
                .ok_or_else(|| TranscriptionQueueError::NotFound(recording_id.to_owned()))?;
            stored.status = TranscriptionStatus::Processing;
            stored.job.clone()
        };

        let request = job.as_request();
        let request_hash = request.request_hash(provider.provider_id());

        if provider.data_boundary() == DataBoundary::ExternalService
            && !job.consent_state.allows(ConsentScope::ExternalModel)
        {
            self.set_pending(
                recording_id,
                TranscriptionStatus::PendingConsent,
                None,
                None,
                Some(request_hash.clone()),
            )?;
            return Ok(TranscriptionOutcome::pending_with_hash(
                recording_id.to_owned(),
                TranscriptionStatus::PendingConsent,
                request_hash,
            ));
        }

        match provider.transcribe(request).await {
            Ok(result) => {
                if result.provider_id != provider.provider_id()
                    || result.request_hash != request_hash
                {
                    self.set_pending(
                        recording_id,
                        TranscriptionStatus::ReviewRequired,
                        None,
                        None,
                        Some(request_hash.clone()),
                    )?;
                    return Ok(TranscriptionOutcome::pending_with_hash(
                        recording_id.to_owned(),
                        TranscriptionStatus::ReviewRequired,
                        request_hash,
                    ));
                }

                let quality = assess(result.quality_signals);
                let status = if quality.needs_review() {
                    TranscriptionStatus::ReviewRequired
                } else {
                    TranscriptionStatus::DraftReady
                };
                self.set_pending(
                    recording_id,
                    status,
                    Some(result.clone()),
                    Some(quality.clone()),
                    Some(request_hash.clone()),
                )?;
                Ok(TranscriptionOutcome {
                    recording_id: recording_id.to_owned(),
                    status,
                    request_hash: Some(request_hash),
                    result: Some(result),
                    quality: Some(quality),
                })
            }
            Err(AsrError::ExternalConsentRequired) => {
                self.set_pending(
                    recording_id,
                    TranscriptionStatus::PendingConsent,
                    None,
                    None,
                    Some(request_hash.clone()),
                )?;
                Ok(TranscriptionOutcome::pending_with_hash(
                    recording_id.to_owned(),
                    TranscriptionStatus::PendingConsent,
                    request_hash,
                ))
            }
            Err(AsrError::ProviderUnavailable)
            | Err(AsrError::TransportUnavailable)
            | Err(AsrError::LocalBinaryUnavailable { .. })
            | Err(AsrError::LocalBinaryInvalid { .. }) => {
                self.set_pending(
                    recording_id,
                    TranscriptionStatus::PendingProvider,
                    None,
                    None,
                    Some(request_hash.clone()),
                )?;
                Ok(TranscriptionOutcome::pending_with_hash(
                    recording_id.to_owned(),
                    TranscriptionStatus::PendingProvider,
                    request_hash,
                ))
            }
            Err(AsrError::QualityReviewRequired) => {
                self.set_pending(
                    recording_id,
                    TranscriptionStatus::ReviewRequired,
                    None,
                    None,
                    Some(request_hash.clone()),
                )?;
                Ok(TranscriptionOutcome::pending_with_hash(
                    recording_id.to_owned(),
                    TranscriptionStatus::ReviewRequired,
                    request_hash,
                ))
            }
            Err(AsrError::InvalidRequest(message)) => Err(TranscriptionQueueError::InvalidJob(
                format!("{recording_id}: {message}"),
            )),
        }
    }

    fn set_pending(
        &mut self,
        recording_id: &str,
        status: TranscriptionStatus,
        last_result: Option<AsrResult>,
        last_quality: Option<QualityAssessment>,
        last_request_hash: Option<String>,
    ) -> Result<(), TranscriptionQueueError> {
        let stored = self
            .jobs
            .get_mut(recording_id)
            .ok_or_else(|| TranscriptionQueueError::NotFound(recording_id.to_owned()))?;
        stored.status = status;
        stored.last_result = last_result;
        stored.last_quality = last_quality;
        stored.last_request_hash = last_request_hash;
        Ok(())
    }
}

fn validate_job(job: &TranscriptionJob) -> Result<(), TranscriptionQueueError> {
    if job.recording_id.trim().is_empty() {
        return Err(TranscriptionQueueError::InvalidJob(
            "recording_id must not be empty".to_owned(),
        ));
    }
    if job.subject_id.trim().is_empty() {
        return Err(TranscriptionQueueError::InvalidJob(
            "subject_id must not be empty".to_owned(),
        ));
    }
    if job.audio_bytes.is_empty() {
        return Err(TranscriptionQueueError::InvalidJob(
            "audio_bytes must not be empty".to_owned(),
        ));
    }
    if !job.consent_state.allows(ConsentScope::AudioRecording) {
        return Err(TranscriptionQueueError::InvalidJob(
            "audio recording consent is required".to_owned(),
        ));
    }
    if !job.consent_state.allows(ConsentScope::Transcription) {
        return Err(TranscriptionQueueError::InvalidJob(
            "transcription consent is required".to_owned(),
        ));
    }
    Ok(())
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
