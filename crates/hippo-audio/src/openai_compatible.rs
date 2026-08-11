use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use hippo_domain::ConsentScope;
use serde::{Deserialize, Serialize};

use crate::provider::{AsrError, AsrInputKind, AsrProvider, AsrRequest, AsrResult, DataBoundary};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct OpenAiCompatibleConfig {
    pub endpoint: String,
    pub model: String,
    pub boundary: DataBoundary,
}

impl OpenAiCompatibleConfig {
    pub fn new(
        endpoint: impl Into<String>,
        model: impl Into<String>,
        boundary: DataBoundary,
    ) -> Self {
        Self {
            endpoint: endpoint.into(),
            model: model.into(),
            boundary,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AsrAuditRecord {
    pub provider: &'static str,
    pub model: String,
    pub data_type: AsrInputKind,
    pub subject_id: String,
    pub consent_version: Option<String>,
    pub request_hash: String,
    pub timestamp_ms: u64,
}

#[derive(Clone, Debug)]
pub struct OpenAiCompatibleProvider {
    config: OpenAiCompatibleConfig,
    audit_log: Arc<Mutex<Vec<AsrAuditRecord>>>,
}

impl OpenAiCompatibleProvider {
    pub fn new(config: OpenAiCompatibleConfig) -> Self {
        Self {
            config,
            audit_log: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn config(&self) -> &OpenAiCompatibleConfig {
        &self.config
    }

    pub fn audit_log(&self) -> Vec<AsrAuditRecord> {
        self.audit_log
            .lock()
            .map(|records| records.clone())
            .unwrap_or_default()
    }

    fn record_audit(&self, request: &AsrRequest) {
        let record = AsrAuditRecord {
            provider: self.provider_id(),
            model: self.config.model.clone(),
            data_type: request.input_kind,
            subject_id: request.subject_id.clone(),
            consent_version: request.consent_version.clone(),
            request_hash: request.request_hash(self.provider_id()),
            timestamp_ms: now_ms(),
        };

        if let Ok(mut audit_log) = self.audit_log.lock() {
            audit_log.push(record);
        }
    }

    fn verify_gate(&self, request: &AsrRequest) -> Result<(), AsrError> {
        if self.config.boundary != DataBoundary::ExternalService {
            return Ok(());
        }

        if !request.consent_state.allows(ConsentScope::ExternalModel) {
            return Err(AsrError::ExternalConsentRequired);
        }

        match request.input_kind {
            AsrInputKind::RawAudio => {
                if request.consent_state.allows(ConsentScope::AudioRecording)
                    && request.consent_state.allows(ConsentScope::Transcription)
                {
                    Ok(())
                } else {
                    Err(AsrError::ExternalConsentRequired)
                }
            }
            AsrInputKind::DesensitizedText => {
                if request.consent_state.allows(ConsentScope::Transcription) {
                    Ok(())
                } else {
                    Err(AsrError::ExternalConsentRequired)
                }
            }
        }
    }
}

#[async_trait]
impl AsrProvider for OpenAiCompatibleProvider {
    fn provider_id(&self) -> &'static str {
        "openai-compatible-asr"
    }

    fn data_boundary(&self) -> DataBoundary {
        self.config.boundary
    }

    async fn transcribe(&self, request: AsrRequest) -> Result<AsrResult, AsrError> {
        self.record_audit(&request);
        self.verify_gate(&request)?;
        Err(AsrError::TransportUnavailable)
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}
