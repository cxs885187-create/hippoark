//! Fail-closed consent, identity, safety, redaction, and execution policy.
//!
//! Descriptive gate outcomes never grant execution. [`PolicyService`] owns a
//! trusted typed dispatcher, and only private registry records can produce its
//! non-cloneable authorized requests. Registry state is intentionally
//! process-local: restarting the process invalidates every outstanding permit.
//!
//! The text safety layer is a deterministic protective ruleset. It is not a
//! medical diagnosis system or a claim of comprehensive natural-language
//! understanding; authoritative structured observations remain the primary
//! safety input.
//!
//! The former generic closure API is intentionally unavailable:
//!
//! ```compile_fail
//! use hippo_policy::PolicyService;
//!
//! fn bypass(service: &PolicyService) {
//!     service.execute_authorized(|| std::fs::write("outside-policy", b"data"));
//! }
//! ```

mod consent_gate;
mod external_model_gate;
mod ports;
mod role_gate;
mod safety_gate;
mod service;

use std::fmt;

use chrono::{DateTime, Utc};
use hippo_domain::{ConsentState, SubjectId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use uuid::Uuid;

pub use consent_gate::ConsentGate;
pub use external_model_gate::ExternalModelGate;
pub use ports::{
    ApprovalAssertion, ArtifactRef, AuthContext, AuthorizationCoordinator,
    AuthorizedExternalModelRequest, AuthorizedRequest, AuthorizedToolRequest,
    AuthorizedUtteranceRequest, Clock, DecisionIdSource, ExecutionEpochs, HumanApprovalProvider,
    IdentityProvider, IdentitySnapshot, MAX_REGISTRY_TTL, PolicyPorts, PolicyRuntime,
    ProviderError, RedactionProofProvider, RegistryLimits, SafetyContextProvider,
    SafetyContextSnapshot, SystemClock, TrustedDispatcher, UuidV4Source, VerifiedHumanApproval,
    VerifiedRedactedArtifact,
};
pub use role_gate::{Role, RoleGate};
pub use safety_gate::{
    CONTINUOUS_SILENCE_THRESHOLD_SECONDS, REPEATED_QUESTION_THRESHOLD, RiskCategory, RiskSeverity,
    RiskSignal, SafetyAssessment, SafetyGate, SafetyObservation,
};
pub use service::PolicyService;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    Allow,
    Deny,
    RequireHumanApproval,
    Rewrite,
    SwitchTopic,
    Pause,
    Stop,
}

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReasonCode {
    PolicySatisfied,
    ConsentUnavailable,
    ConsentInactive,
    ConsentVersionMismatch,
    MissingConsentScope,
    IdentityUnavailable,
    IdentityChanged,
    RoleForbidden,
    SafetyUnavailable,
    SafetyContextMismatch,
    SafetyCheckRequired,
    UnsupportedAction,
    InvalidRequest,
    RegistryUnavailable,
    RegistryCapacityExceeded,
    RedactionProofUnavailable,
    RedactionProofMismatch,
    ApprovalUnavailable,
    ApprovalMismatch,
    SafetyExplicitRefusal,
    SafetyContinuousSilence,
    SafetySignificantSadness,
    SafetySelfHarm,
    SafetyHarmToOthers,
    SafetyMedicalJudgment,
    SafetyThirdPartyPrivacy,
    SafetyRepeatedQuestioning,
    SafetyCoerciveTraumaPrompt,
    ParticipantStop,
    HumanApproved,
}

macro_rules! positive_revision {
    ($type:ident, $inner:ty, $error:ident, $message:literal) => {
        #[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
        #[serde(transparent)]
        pub struct $type($inner);

        impl $type {
            pub fn new(value: $inner) -> Result<Self, $error> {
                if value > 0 {
                    Ok(Self(value))
                } else {
                    Err($error)
                }
            }

            pub fn get(self) -> $inner {
                self.0
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: serde::Deserializer<'de>,
            {
                let value = <$inner>::deserialize(deserializer)?;
                Self::new(value).map_err(serde::de::Error::custom)
            }
        }

        #[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
        #[error($message)]
        pub struct $error;
    };
}

positive_revision!(
    ConsentVersion,
    i64,
    ConsentVersionError,
    "consent version must be greater than zero"
);
positive_revision!(
    PolicyEpoch,
    u64,
    PolicyEpochError,
    "policy epoch must be greater than zero"
);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    StartRecording,
    Transcribe,
    SearchMemory,
    AgentUtterance,
    CallExternalModel,
    ExportResearchData,
    FamilyAccess,
    PauseSession,
    ToolCall,
    LocalStop,
    Unsupported,
}

#[derive(Clone, Eq, PartialEq, Serialize)]
pub struct Action {
    kind: ActionKind,
    binding: ActionBinding,
}

#[derive(Clone, Eq, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ActionBinding {
    None,
    AgentUtterance {
        content_sha256: [u8; 32],
    },
    ExternalArtifact {
        artifact_id: String,
    },
    ToolCall {
        tool_name: String,
        payload_sha256: [u8; 32],
    },
}

impl Action {
    pub fn start_recording() -> Self {
        Self::unbound(ActionKind::StartRecording)
    }

    pub fn transcribe() -> Self {
        Self::unbound(ActionKind::Transcribe)
    }

    pub fn search_memory() -> Self {
        Self::unbound(ActionKind::SearchMemory)
    }

    pub fn agent_utterance(candidate: &str) -> Self {
        Self {
            kind: ActionKind::AgentUtterance,
            binding: ActionBinding::AgentUtterance {
                content_sha256: sha256(candidate.as_bytes()),
            },
        }
    }

    pub fn call_external_model(artifact: ArtifactRef) -> Self {
        Self {
            kind: ActionKind::CallExternalModel,
            binding: ActionBinding::ExternalArtifact {
                artifact_id: artifact.as_str().to_owned(),
            },
        }
    }

    pub fn export_research_data() -> Self {
        Self::unbound(ActionKind::ExportResearchData)
    }

    pub fn family_access() -> Self {
        Self::unbound(ActionKind::FamilyAccess)
    }

    pub fn pause_session() -> Self {
        Self::unbound(ActionKind::PauseSession)
    }

    pub fn tool_call(tool_name: &str, payload: &serde_json::Value) -> Result<Self, ActionError> {
        if tool_name.trim().is_empty() {
            return Err(ActionError::EmptyToolName);
        }
        let encoded = serde_json::to_vec(payload).map_err(|_| ActionError::InvalidPayload)?;
        Ok(Self {
            kind: ActionKind::ToolCall,
            binding: ActionBinding::ToolCall {
                tool_name: tool_name.to_owned(),
                payload_sha256: sha256(&encoded),
            },
        })
    }

    pub fn local_stop() -> Self {
        Self::unbound(ActionKind::LocalStop)
    }

    pub fn unsupported() -> Self {
        Self::unbound(ActionKind::Unsupported)
    }

    pub fn kind(&self) -> ActionKind {
        self.kind
    }

    pub(crate) fn digest(&self) -> [u8; 32] {
        let encoded = serde_json::to_vec(self).expect("Action serialization is infallible");
        sha256(&encoded)
    }

    pub(crate) fn artifact_ref(&self) -> Option<ArtifactRef> {
        match &self.binding {
            ActionBinding::ExternalArtifact { artifact_id } => {
                ArtifactRef::new(artifact_id.clone()).ok()
            }
            _ => None,
        }
    }

    fn unbound(kind: ActionKind) -> Self {
        Self {
            kind,
            binding: ActionBinding::None,
        }
    }
}

impl fmt::Debug for Action {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Action")
            .field("kind", &self.kind)
            .field("binding", &"REDACTED")
            .finish()
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ActionError {
    #[error("tool name must not be empty")]
    EmptyToolName,
    #[error("tool payload is not serializable")]
    InvalidPayload,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PolicyOutcome {
    pub effect: Effect,
    pub reason_code: ReasonCode,
}

impl PolicyOutcome {
    pub fn new(effect: Effect, reason_code: ReasonCode) -> Self {
        Self {
            effect,
            reason_code,
        }
    }

    pub fn allow() -> Self {
        Self::new(Effect::Allow, ReasonCode::PolicySatisfied)
    }

    pub fn deny(reason_code: ReasonCode) -> Self {
        Self::new(Effect::Deny, reason_code)
    }
}

pub struct PolicyGate;

impl PolicyGate {
    pub fn evaluate(role: Role, state: &ConsentState, action: &Action) -> PolicyOutcome {
        let consent = if action.kind() == ActionKind::CallExternalModel {
            ExternalModelGate::evaluate(state)
        } else {
            ConsentGate::evaluate(state, action)
        };
        if consent.effect != Effect::Allow {
            return consent;
        }
        RoleGate::evaluate(role, action.kind())
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConsentSnapshot {
    pub state: ConsentState,
    pub version: ConsentVersion,
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
#[error("policy dependency unavailable")]
pub struct DependencyError;

pub trait ConsentProvider: Send + Sync {
    /// `version` must be persisted across restarts, advance strictly on every
    /// authorization-relevant change, and never be reused or rolled back,
    /// including when restoring an earlier visible state.
    fn load_consent(&self, subject_id: &SubjectId) -> Result<ConsentSnapshot, DependencyError>;
}

#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct PolicyDecision {
    pub decision_id: Uuid,
    pub effect: Effect,
    pub reason_code: ReasonCode,
    /// `None` means the request was denied before a trusted consent snapshot
    /// could be loaded; no sentinel version is fabricated for audit output.
    pub consent_version: Option<ConsentVersion>,
    pub evaluated_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub approval_id: Option<Uuid>,
    pub reviewer_principal_hash: Option<[u8; 32]>,
}

#[derive(Clone, Eq, PartialEq)]
pub struct PolicyRequest {
    pub(crate) subject_id: SubjectId,
    pub(crate) session_id: Uuid,
    pub(crate) action: Action,
}

impl PolicyRequest {
    pub fn new(subject_id: SubjectId, session_id: Uuid, action: Action) -> Self {
        Self {
            subject_id,
            session_id,
            action,
        }
    }
}

impl fmt::Debug for PolicyRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PolicyRequest")
            .field("subject_id", &self.subject_id)
            .field("session_id", &self.session_id)
            .field("action", &self.action)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct LocalStopDirective {
    pub directive_id: Uuid,
    pub subject_id: SubjectId,
    pub session_id: Uuid,
    pub effect: Effect,
    pub reason_code: ReasonCode,
    pub requires_audit: bool,
    pub requested_at: DateTime<Utc>,
}

impl LocalStopDirective {
    pub fn request(subject_id: SubjectId, session_id: Uuid) -> Self {
        Self {
            directive_id: Uuid::new_v4(),
            subject_id,
            session_id,
            effect: Effect::Stop,
            reason_code: ReasonCode::ParticipantStop,
            requires_audit: true,
            requested_at: Utc::now(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum DispatchError {
    #[error("authorization denied")]
    Denied,
    #[error("trusted provider failed after permit consumption")]
    ProviderFailed,
}

#[derive(Clone, Copy, Debug, Eq, Error, PartialEq)]
pub enum ApprovalError {
    #[error("human approval transition denied")]
    Denied,
}

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}
