use std::collections::{BTreeMap, HashSet};

use hippo_domain::SubjectId;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

use crate::{compliance, context::ToolContext, dialogue, memory, recording, transcript};

pub const V1_INTERVIEW_TOOL_NAMES: &[&str] = &[
    "hippo.recording.get_status",
    "hippo.transcript.get_approved_turn",
    "hippo.dialogue.propose_prompt",
    "hippo.dialogue.deliver_prompt",
    "hippo.dialogue.switch_topic",
    "hippo.dialogue.pause",
    "hippo.dialogue.handoff",
    "hippo.memory.search",
    "hippo.memory.get_with_evidence",
    "hippo.memory.capture_turn",
    "hippo.memory.mark_conflict",
    "hippo.memory.consolidate_session",
    "hippo.consent.check_scope",
    "hippo.safety.check_prompt",
];

#[derive(Debug, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolKind {
    Read,
    Write,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct ToolSpec {
    pub name: &'static str,
    pub kind: ToolKind,
    pub requires_idempotency_key: bool,
}

pub trait ToolServices: Send + Sync {
    fn call(&self, tool_name: &str, args: &Value) -> Result<Value, String>;

    fn audit_failure(&self, tool_name: &str, result_code: &str, args: &Value) -> String;

    fn audit_success(&self, tool_name: &str, args: &Value) -> String;
}

#[derive(Clone)]
pub struct DomainToolRegistry<S> {
    services: S,
    specs: BTreeMap<&'static str, ToolSpec>,
}

impl<S> DomainToolRegistry<S>
where
    S: ToolServices,
{
    pub fn new(services: S) -> Self {
        v1_interview_registry(services)
    }

    pub fn get(&self, name: &str) -> Option<&ToolSpec> {
        self.specs.get(name)
    }

    pub fn tool_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.specs.keys().copied()
    }

    pub async fn call(
        &self,
        context: ToolContext,
        tool_name: &str,
        args: Value,
    ) -> Result<ToolResult, ToolError> {
        let spec = *self.specs.get(tool_name).ok_or(ToolError::UnknownTool)?;

        if let Err(error) = self.authorize_call(&context, spec, &args) {
            self.services
                .audit_failure(tool_name, error.result_code(), &args);
            return Err(error);
        }

        let data = match self.services.call(tool_name, &args) {
            Ok(data) => data,
            Err(_) => {
                let error = ToolError::ServiceFailed;
                self.services
                    .audit_failure(tool_name, error.result_code(), &args);
                return Err(error);
            }
        };

        let audit_event_id = self.services.audit_success(tool_name, &args);
        Ok(ToolResult::success(audit_event_id, data))
    }

    fn authorize_call(
        &self,
        context: &ToolContext,
        spec: ToolSpec,
        args: &Value,
    ) -> Result<(), ToolError> {
        if !context.is_authorized() {
            return Err(ToolError::InvalidAuthorizationContext);
        }

        let arg_subject = subject_from_args(args)?;
        require_same_subject(&context.subject_id, &arg_subject)?;
        require_repository_subject_match(&context.subject_id, args)?;

        if spec.requires_idempotency_key && !has_idempotency_key(args) {
            return Err(ToolError::MissingIdempotencyKey);
        }

        Ok(())
    }
}

pub fn v1_interview_registry<S>(services: S) -> DomainToolRegistry<S>
where
    S: ToolServices,
{
    let mut specs = BTreeMap::new();
    for spec in all_v1_specs() {
        specs.insert(spec.name, *spec);
    }

    debug_assert_eq!(
        specs.keys().copied().collect::<HashSet<_>>(),
        V1_INTERVIEW_TOOL_NAMES
            .iter()
            .copied()
            .collect::<HashSet<_>>()
    );

    DomainToolRegistry { services, specs }
}

fn all_v1_specs() -> impl Iterator<Item = &'static ToolSpec> {
    recording::SPECS
        .iter()
        .chain(transcript::SPECS)
        .chain(dialogue::SPECS)
        .chain(memory::SPECS)
        .chain(compliance::SPECS)
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ToolError {
    #[error("unknown tool")]
    UnknownTool,
    #[error("invalid tool arguments")]
    InvalidArguments,
    #[error("invalid subject id")]
    InvalidSubject,
    #[error("tool subject does not match authorized context")]
    SubjectMismatch,
    #[error("authorization context is invalid or stale")]
    InvalidAuthorizationContext,
    #[error("write tool requires idempotency_key")]
    MissingIdempotencyKey,
    #[error("tool service failed")]
    ServiceFailed,
}

impl ToolError {
    pub fn result_code(&self) -> &'static str {
        match self {
            Self::UnknownTool => "unknown_tool",
            Self::InvalidArguments => "invalid_arguments",
            Self::InvalidSubject => "invalid_subject",
            Self::SubjectMismatch => "subject_mismatch",
            Self::InvalidAuthorizationContext => "invalid_authorization_context",
            Self::MissingIdempotencyKey => "missing_idempotency_key",
            Self::ServiceFailed => "service_failed",
        }
    }

    fn retryable(&self) -> bool {
        matches!(self, Self::ServiceFailed)
    }

    fn human_action_required(&self) -> bool {
        matches!(
            self,
            Self::SubjectMismatch
                | Self::InvalidAuthorizationContext
                | Self::MissingIdempotencyKey
                | Self::ServiceFailed
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolResult {
    pub ok: bool,
    pub result_code: String,
    pub data: Value,
    pub audit_event_id: String,
    pub retryable: bool,
    pub human_action_required: bool,
}

impl ToolResult {
    pub fn success(audit_event_id: impl Into<String>, data: Value) -> Self {
        Self {
            ok: true,
            result_code: "ok".to_string(),
            data,
            audit_event_id: audit_event_id.into(),
            retryable: false,
            human_action_required: false,
        }
    }

    pub fn from_error(audit_event_id: impl Into<String>, error: ToolError) -> Self {
        Self {
            ok: false,
            result_code: error.result_code().to_string(),
            data: serde_json::json!({}),
            audit_event_id: audit_event_id.into(),
            retryable: error.retryable(),
            human_action_required: error.human_action_required(),
        }
    }
}

fn subject_from_args(args: &Value) -> Result<SubjectId, ToolError> {
    let raw = args
        .get("subject_id")
        .and_then(Value::as_str)
        .ok_or(ToolError::InvalidArguments)?;
    SubjectId::parse(raw.to_string()).map_err(|_| ToolError::InvalidSubject)
}

fn require_same_subject(expected: &SubjectId, actual: &SubjectId) -> Result<(), ToolError> {
    if expected == actual {
        Ok(())
    } else {
        Err(ToolError::SubjectMismatch)
    }
}

fn require_repository_subject_match(
    context_subject: &SubjectId,
    args: &Value,
) -> Result<(), ToolError> {
    for field in ["repository_subject_id", "source_subject_id"] {
        let Some(raw) = args.get(field).and_then(Value::as_str) else {
            continue;
        };
        let repository_subject =
            SubjectId::parse(raw.to_string()).map_err(|_| ToolError::InvalidSubject)?;
        require_same_subject(context_subject, &repository_subject)?;
    }
    Ok(())
}

fn has_idempotency_key(args: &Value) -> bool {
    args.get("idempotency_key")
        .and_then(Value::as_str)
        .is_some_and(|value| !value.trim().is_empty())
}
