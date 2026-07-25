use chrono::{DateTime, Utc};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use thiserror::Error;
use uuid::Uuid;

use crate::{ConsentScope, SubjectId};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainEventType {
    ConsentConfirmed,
    ConsentActivated,
    ConsentPaused,
    ConsentScopeReduced,
    ConsentCompleted,
    ConsentWithdrawn,
    AudioCaptured,
    TranscriptCreated,
    MemoryCaptured,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorType {
    Subject,
    Caregiver,
    Researcher,
    LocalAgent,
    System,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct DomainEvent {
    event_id: Uuid,
    event_type: DomainEventType,
    subject_id: SubjectId,
    session_id: Uuid,
    occurred_at: DateTime<Utc>,
    actor_type: ActorType,
    actor_id: String,
    request_id: Uuid,
    payload: Value,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DomainEventInput {
    pub event_id: Uuid,
    pub event_type: DomainEventType,
    pub subject_id: SubjectId,
    pub session_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub actor_type: ActorType,
    pub actor_id: String,
    pub request_id: Uuid,
    pub payload: Value,
}

#[derive(Clone, Debug, Eq, Error, PartialEq)]
pub enum DomainEventError {
    #[error("event_id must not be nil")]
    NilEventId,
    #[error("session_id must not be nil")]
    NilSessionId,
    #[error("request_id must not be nil")]
    NilRequestId,
    #[error("actor_id must not be empty")]
    EmptyActorId,
    #[error("subject actors must use the event subject_id as actor_id")]
    SubjectActorMismatch,
    #[error("event payload must be a JSON object")]
    PayloadMustBeObject,
    #[error("consent_scope_reduced payload must contain scopes")]
    MissingConsentScopes,
    #[error("consent_scope_reduced payload scopes must be an array")]
    ConsentScopesMustBeArray,
    #[error("consent_scope_reduced payload scopes must not be empty")]
    EmptyConsentScopes,
    #[error("consent_scope_reduced payload contains an invalid scope")]
    InvalidConsentScope,
}

impl DomainEvent {
    pub fn new(input: DomainEventInput) -> Result<Self, DomainEventError> {
        validate_input(&input)?;
        Ok(Self {
            event_id: input.event_id,
            event_type: input.event_type,
            subject_id: input.subject_id,
            session_id: input.session_id,
            occurred_at: input.occurred_at,
            actor_type: input.actor_type,
            actor_id: input.actor_id,
            request_id: input.request_id,
            payload: input.payload,
        })
    }

    pub fn event_id(&self) -> Uuid {
        self.event_id
    }

    pub fn event_type(&self) -> DomainEventType {
        self.event_type
    }

    pub fn subject_id(&self) -> &SubjectId {
        &self.subject_id
    }

    pub fn session_id(&self) -> Uuid {
        self.session_id
    }

    pub fn occurred_at(&self) -> &DateTime<Utc> {
        &self.occurred_at
    }

    pub fn actor_type(&self) -> ActorType {
        self.actor_type
    }

    pub fn actor_id(&self) -> &str {
        &self.actor_id
    }

    pub fn request_id(&self) -> Uuid {
        self.request_id
    }

    pub fn payload(&self) -> &Value {
        &self.payload
    }
}

impl<'de> Deserialize<'de> for DomainEvent {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let input = DomainEventInput::deserialize(deserializer)?;
        Self::new(input).map_err(serde::de::Error::custom)
    }
}

fn validate_input(input: &DomainEventInput) -> Result<(), DomainEventError> {
    if input.event_id.is_nil() {
        return Err(DomainEventError::NilEventId);
    }
    if input.session_id.is_nil() {
        return Err(DomainEventError::NilSessionId);
    }
    if input.request_id.is_nil() {
        return Err(DomainEventError::NilRequestId);
    }
    if input.actor_id.trim().is_empty() {
        return Err(DomainEventError::EmptyActorId);
    }
    if input.actor_type == ActorType::Subject && input.actor_id != input.subject_id.as_str() {
        return Err(DomainEventError::SubjectActorMismatch);
    }

    let payload = input
        .payload
        .as_object()
        .ok_or(DomainEventError::PayloadMustBeObject)?;
    if input.event_type != DomainEventType::ConsentScopeReduced {
        return Ok(());
    }

    let scopes = payload
        .get("scopes")
        .ok_or(DomainEventError::MissingConsentScopes)?
        .as_array()
        .ok_or(DomainEventError::ConsentScopesMustBeArray)?;
    if scopes.is_empty() {
        return Err(DomainEventError::EmptyConsentScopes);
    }
    for scope in scopes {
        serde_json::from_value::<ConsentScope>(scope.clone())
            .map_err(|_| DomainEventError::InvalidConsentScope)?;
    }

    Ok(())
}
