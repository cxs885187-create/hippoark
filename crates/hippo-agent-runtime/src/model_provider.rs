use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::chat_state::ModelMessage;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderBoundary {
    LocalProcess,
    ExternalService,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionDataClass {
    SyntheticDemo,
    RealSubject,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProviderSafetyEnvelope {
    pub external_model_consent_verified: bool,
    pub redaction_verified: bool,
}

impl ProviderSafetyEnvelope {
    pub fn local_only() -> Self {
        Self::default()
    }

    pub fn verified_external() -> Self {
        Self {
            external_model_consent_verified: true,
            redaction_verified: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModelRequest {
    pub subject_id: String,
    pub session_id: String,
    pub data_class: SessionDataClass,
    pub safety: ProviderSafetyEnvelope,
    pub messages: Vec<ModelMessage>,
}

impl ModelRequest {
    pub fn new(
        subject_id: impl Into<String>,
        session_id: impl Into<String>,
        data_class: SessionDataClass,
        safety: ProviderSafetyEnvelope,
    ) -> Self {
        Self {
            subject_id: subject_id.into(),
            session_id: session_id.into(),
            data_class,
            safety,
            messages: Vec::new(),
        }
    }

    pub fn synthetic_demo(
        subject_id: impl Into<String>,
        session_id: impl Into<String>,
        safety: ProviderSafetyEnvelope,
    ) -> Self {
        Self::new(
            subject_id,
            session_id,
            SessionDataClass::SyntheticDemo,
            safety,
        )
    }

    pub fn with_messages(mut self, messages: Vec<ModelMessage>) -> Self {
        self.messages = messages;
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StructuredToolCall {
    pub call_id: String,
    pub name: String,
    pub args: Value,
}

impl StructuredToolCall {
    pub fn new(call_id: impl Into<String>, name: impl Into<String>, args: Value) -> Self {
        Self {
            call_id: call_id.into(),
            name: name.into(),
            args,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ModelResponse {
    Text { text: String },
    ToolCall { call: StructuredToolCall },
    ToolCalls { calls: Vec<StructuredToolCall> },
}

impl ModelResponse {
    pub fn text(text: impl Into<String>) -> Self {
        Self::Text { text: text.into() }
    }

    pub fn tool_call(call: StructuredToolCall) -> Self {
        Self::ToolCall { call }
    }

    pub fn tool_calls(calls: Vec<StructuredToolCall>) -> Self {
        Self::ToolCalls { calls }
    }

    pub fn raw_for_log(&self) -> String {
        match self {
            Self::Text { text } => text.clone(),
            Self::ToolCall { call } => {
                format!("tool_call:{}:{}", call.call_id, call.name)
            }
            Self::ToolCalls { calls } => {
                let names = calls
                    .iter()
                    .map(|call| call.name.as_str())
                    .collect::<Vec<_>>()
                    .join(",");
                format!("tool_calls:{names}")
            }
        }
    }
}

#[derive(Clone, Debug, Error, Eq, PartialEq)]
pub enum ModelProviderError {
    #[error("external model consent scope must be verified before provider call")]
    ExternalConsentRequired,
    #[error("redaction proof must be verified before provider call")]
    RedactionProofRequired,
    #[error("scripted provider is forbidden for real subject sessions")]
    ScriptedProviderForbiddenForRealSubject,
    #[error("scripted provider has no remaining responses")]
    ScriptExhausted,
    #[error("provider transport is not wired in this runtime layer")]
    TransportUnavailable,
}

impl ModelProviderError {
    pub fn result_code(&self) -> &'static str {
        match self {
            Self::ExternalConsentRequired => "external_consent_required",
            Self::RedactionProofRequired => "redaction_proof_required",
            Self::ScriptedProviderForbiddenForRealSubject => {
                "scripted_provider_forbidden_for_real_subject"
            }
            Self::ScriptExhausted => "script_exhausted",
            Self::TransportUnavailable => "transport_unavailable",
        }
    }
}

#[async_trait]
pub trait ModelProvider {
    fn model_name(&self) -> &str;

    async fn respond(&mut self, request: ModelRequest)
    -> Result<ModelResponse, ModelProviderError>;
}
