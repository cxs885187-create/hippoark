use std::path::PathBuf;

use async_trait::async_trait;
use hippo_domain::ConsentState;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::quality::QualitySignals;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataBoundary {
    LocalProcess,
    ExternalService,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AsrInputKind {
    RawAudio,
    DesensitizedText,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsrRequest {
    pub recording_id: String,
    pub subject_id: String,
    pub audio_bytes: Vec<u8>,
    pub input_kind: AsrInputKind,
    pub consent_state: ConsentState,
    pub consent_version: Option<String>,
}

impl AsrRequest {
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
            input_kind: AsrInputKind::RawAudio,
            consent_state,
            consent_version: None,
        }
    }

    pub fn with_input_kind(mut self, input_kind: AsrInputKind) -> Self {
        self.input_kind = input_kind;
        self
    }

    pub fn with_consent_version(mut self, consent_version: impl Into<String>) -> Self {
        self.consent_version = Some(consent_version.into());
        self
    }

    pub fn request_hash(&self, provider_id: &str) -> String {
        let mut hasher = Sha256::new();
        hasher.update(provider_id.as_bytes());
        hasher.update([0]);
        hasher.update(self.recording_id.as_bytes());
        hasher.update([0]);
        hasher.update(self.subject_id.as_bytes());
        hasher.update([0]);
        hasher.update(match self.input_kind {
            AsrInputKind::RawAudio => b"raw_audio".as_slice(),
            AsrInputKind::DesensitizedText => b"desensitized_text".as_slice(),
        });
        hasher.update([0]);
        if let Some(version) = &self.consent_version {
            hasher.update(version.as_bytes());
        }
        hasher.update([0]);
        if let Ok(snapshot) = serde_json::to_vec(&self.consent_state) {
            hasher.update(snapshot);
        }
        hasher.update([0]);
        hasher.update(&self.audio_bytes);
        sha256_hex(&hasher.finalize())
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsrSegment {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub confidence: f32,
}

impl AsrSegment {
    pub fn new(start_ms: u64, end_ms: u64, text: impl Into<String>, confidence: f32) -> Self {
        Self {
            start_ms,
            end_ms,
            text: text.into(),
            confidence,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsrResult {
    pub provider_id: String,
    pub transcript: String,
    pub segments: Vec<AsrSegment>,
    pub language_tag: Option<String>,
    pub confidence: f32,
    pub quality_signals: QualitySignals,
    pub request_hash: String,
}

impl AsrResult {
    pub fn new(
        provider_id: impl Into<String>,
        transcript: impl Into<String>,
        confidence: f32,
        request_hash: impl Into<String>,
    ) -> Self {
        let transcript = transcript.into();
        Self {
            provider_id: provider_id.into(),
            transcript,
            segments: Vec::new(),
            language_tag: None,
            confidence,
            quality_signals: QualitySignals {
                confidence,
                ..QualitySignals::default()
            },
            request_hash: request_hash.into(),
        }
    }

    pub fn with_segments(mut self, segments: Vec<AsrSegment>) -> Self {
        self.segments = segments;
        self
    }

    pub fn with_language_tag(mut self, language_tag: impl Into<String>) -> Self {
        self.language_tag = Some(language_tag.into());
        self
    }

    pub fn with_quality_signals(mut self, quality_signals: QualitySignals) -> Self {
        self.confidence = quality_signals.confidence;
        self.quality_signals = quality_signals;
        self
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum AsrError {
    #[error("provider is unavailable")]
    ProviderUnavailable,
    #[error("transport is not wired in this runtime layer")]
    TransportUnavailable,
    #[error("external model consent required")]
    ExternalConsentRequired,
    #[error("quality needs human review")]
    QualityReviewRequired,
    #[error("request is invalid: {0}")]
    InvalidRequest(String),
    #[error("local whisper binary is unavailable at {path}")]
    LocalBinaryUnavailable { path: PathBuf },
    #[error("local whisper binary hash mismatch at {path}")]
    LocalBinaryInvalid { path: PathBuf },
}

#[async_trait]
pub trait AsrProvider: Send + Sync {
    fn provider_id(&self) -> &'static str;
    fn data_boundary(&self) -> DataBoundary;
    async fn transcribe(&self, request: AsrRequest) -> Result<AsrResult, AsrError>;
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}
