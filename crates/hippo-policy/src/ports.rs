use std::fmt;
use std::sync::{Arc, RwLock, RwLockReadGuard};
use std::time::Duration;

use chrono::{DateTime, Utc};
use hippo_domain::SubjectId;
use uuid::Uuid;

use crate::{
    Action, ActionKind, ConsentVersion, DependencyError, PolicyEpoch, Role, SafetyObservation,
    sha256,
};

pub const MAX_REGISTRY_TTL: Duration = Duration::from_secs(24 * 60 * 60);

/// Serializes authorization-state mutations against the final provider
/// revalidation and trusted dispatch boundary.
///
/// Trusted providers must share this coordinator and perform every mutation
/// of consent, identity, safety, redaction, or approval state through
/// [`Self::mutate`]. Revision values persisted by those providers must be
/// strictly monotonic and must never be reused or rolled back, including
/// across process restarts and restoration of an earlier visible value.
#[derive(Clone, Default)]
pub struct AuthorizationCoordinator {
    boundary: Arc<RwLock<()>>,
}

impl AuthorizationCoordinator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs one trusted authorization-state mutation under the exclusive
    /// boundary. A poisoned boundary fails closed without invoking `mutation`.
    pub fn mutate<T>(&self, mutation: impl FnOnce() -> T) -> Result<T, DependencyError> {
        let _guard = self.boundary.write().map_err(|_| DependencyError)?;
        Ok(mutation())
    }

    pub(crate) fn acquire_execution(&self) -> Result<ExecutionLease<'_>, DependencyError> {
        self.boundary
            .read()
            .map(ExecutionLease)
            .map_err(|_| DependencyError)
    }
}

pub(crate) struct ExecutionLease<'a>(#[allow(dead_code)] RwLockReadGuard<'a, ()>);

#[derive(Clone, Eq, PartialEq)]
pub struct AuthContext(String);

impl AuthContext {
    pub fn new(value: impl Into<String>) -> Result<Self, DependencyError> {
        let value = value.into();
        if value.trim().is_empty() {
            Err(DependencyError)
        } else {
            Ok(Self(value))
        }
    }

    pub fn as_opaque(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for AuthContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AuthContext(REDACTED)")
    }
}

#[derive(Clone, Eq, Hash, PartialEq, serde::Serialize)]
#[serde(transparent)]
pub struct ArtifactRef(String);

impl ArtifactRef {
    pub fn new(value: impl Into<String>) -> Result<Self, DependencyError> {
        let value = value.into();
        if value.trim().is_empty() {
            Err(DependencyError)
        } else {
            Ok(Self(value))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ArtifactRef {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ArtifactRef(REDACTED)")
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct ApprovalAssertion(String);

impl ApprovalAssertion {
    pub fn new(value: impl Into<String>) -> Result<Self, DependencyError> {
        let value = value.into();
        if value.trim().is_empty() {
            Err(DependencyError)
        } else {
            Ok(Self(value))
        }
    }

    pub fn as_opaque(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ApprovalAssertion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ApprovalAssertion(REDACTED)")
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct IdentitySnapshot {
    pub(crate) principal_id: String,
    pub(crate) role: Role,
    pub(crate) epoch: PolicyEpoch,
}

impl fmt::Debug for IdentitySnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("IdentitySnapshot")
            .field("principal_id", &"REDACTED")
            .field("role", &self.role)
            .field("epoch", &self.epoch)
            .finish()
    }
}

impl IdentitySnapshot {
    pub fn new(
        principal_id: impl Into<String>,
        role: Role,
        epoch: PolicyEpoch,
    ) -> Result<Self, DependencyError> {
        let principal_id = principal_id.into();
        if principal_id.trim().is_empty() {
            return Err(DependencyError);
        }
        Ok(Self {
            principal_id,
            role,
            epoch,
        })
    }

    pub fn principal_id(&self) -> &str {
        &self.principal_id
    }

    pub fn role(&self) -> Role {
        self.role
    }

    pub fn epoch(&self) -> PolicyEpoch {
        self.epoch
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct SafetyContextSnapshot {
    pub(crate) epoch: PolicyEpoch,
    pub(crate) candidate: String,
    pub(crate) candidate_sha256: [u8; 32],
    pub(crate) observations: Vec<SafetyObservation>,
}

impl SafetyContextSnapshot {
    pub fn new(
        epoch: PolicyEpoch,
        candidate: impl Into<String>,
        observations: Vec<SafetyObservation>,
    ) -> Self {
        let candidate = candidate.into();
        let candidate_sha256 = sha256(candidate.as_bytes());
        Self {
            epoch,
            candidate,
            candidate_sha256,
            observations,
        }
    }

    pub fn epoch(&self) -> PolicyEpoch {
        self.epoch
    }

    pub fn observations(&self) -> &[SafetyObservation] {
        &self.observations
    }
}

impl fmt::Debug for SafetyContextSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SafetyContextSnapshot")
            .field("epoch", &self.epoch)
            .field("candidate", &"REDACTED")
            .field("observations", &self.observations)
            .finish()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VerifiedRedactedArtifact {
    pub(crate) artifact: ArtifactRef,
    pub(crate) source_sha256: [u8; 32],
    pub(crate) payload_sha256: [u8; 32],
    pub(crate) epoch: PolicyEpoch,
}

impl VerifiedRedactedArtifact {
    pub fn new(
        artifact: ArtifactRef,
        source_sha256: [u8; 32],
        payload: &[u8],
        epoch: PolicyEpoch,
    ) -> Self {
        Self {
            artifact,
            source_sha256,
            payload_sha256: sha256(payload),
            epoch,
        }
    }

    pub fn artifact(&self) -> &ArtifactRef {
        &self.artifact
    }

    pub fn epoch(&self) -> PolicyEpoch {
        self.epoch
    }
}

#[derive(Clone, Eq, PartialEq)]
pub struct VerifiedHumanApproval {
    pub(crate) approval_id: Uuid,
    pub(crate) pending_decision_id: Uuid,
    pub(crate) reviewer_auth: AuthContext,
    pub(crate) subject_id: SubjectId,
    pub(crate) session_id: Uuid,
    pub(crate) action_sha256: [u8; 32],
    pub(crate) nonce_sha256: [u8; 32],
    pub(crate) expires_at: DateTime<Utc>,
    pub(crate) epoch: PolicyEpoch,
}

impl VerifiedHumanApproval {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        approval_id: Uuid,
        pending_decision_id: Uuid,
        reviewer_auth: AuthContext,
        subject_id: SubjectId,
        session_id: Uuid,
        action: &Action,
        nonce: &[u8],
        expires_at: DateTime<Utc>,
        epoch: PolicyEpoch,
    ) -> Self {
        Self {
            approval_id,
            pending_decision_id,
            reviewer_auth,
            subject_id,
            session_id,
            action_sha256: action.digest(),
            nonce_sha256: sha256(nonce),
            expires_at,
            epoch,
        }
    }

    pub fn approval_id(&self) -> Uuid {
        self.approval_id
    }
}

impl fmt::Debug for VerifiedHumanApproval {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("VerifiedHumanApproval")
            .field("approval_id", &self.approval_id)
            .field("pending_decision_id", &self.pending_decision_id)
            .field("reviewer_auth", &"REDACTED")
            .field("subject_id", &self.subject_id)
            .field("session_id", &self.session_id)
            .field("expires_at", &self.expires_at)
            .field("epoch", &self.epoch)
            .finish()
    }
}

pub trait IdentityProvider: Send + Sync {
    /// `IdentitySnapshot::epoch` must be persisted across restarts, advance
    /// strictly on every authorization-relevant identity or role change, and
    /// never be reused or rolled back.
    fn resolve(
        &self,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<IdentitySnapshot, DependencyError>;
}

pub trait SafetyContextProvider: Send + Sync {
    /// `SafetyContextSnapshot::epoch` must be persisted across restarts,
    /// advance strictly on every candidate or observation change, and never
    /// be reused or rolled back.
    fn load_context(
        &self,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<SafetyContextSnapshot, DependencyError>;
}

/// Implementations are the trust boundary supplied by the redaction pipeline.
/// Returning a value asserts that the artifact contains neither raw audio nor
/// direct identifiers. `VerifiedRedactedArtifact::epoch` must be persisted
/// across restarts, advance strictly on every relevant update, and never be
/// reused or rolled back.
pub trait RedactionProofProvider: Send + Sync {
    fn verify(&self, artifact: &ArtifactRef) -> Result<VerifiedRedactedArtifact, DependencyError>;
}

pub trait HumanApprovalProvider: Send + Sync {
    /// Approval IDs must be globally unique and never reused. Approval epochs
    /// must be persisted across restarts, advance strictly on every approval
    /// state change, and never be reused or rolled back.
    fn verify(
        &self,
        assertion: &ApprovalAssertion,
    ) -> Result<VerifiedHumanApproval, DependencyError>;

    fn load(&self, approval_id: Uuid) -> Result<VerifiedHumanApproval, DependencyError>;
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ExecutionEpochs {
    pub consent_version: ConsentVersion,
    pub identity_epoch: PolicyEpoch,
    pub safety_epoch: Option<PolicyEpoch>,
    pub redaction_epoch: Option<PolicyEpoch>,
    pub approval_id: Option<Uuid>,
    pub approval_epoch: Option<PolicyEpoch>,
}

pub(crate) struct AuthorizedContext {
    decision_id: Uuid,
    action_kind: ActionKind,
    subject_id: SubjectId,
    session_id: Uuid,
    principal_id: String,
    epochs: ExecutionEpochs,
}

pub struct AuthorizedRequest {
    context: AuthorizedContext,
}

pub struct AuthorizedToolRequest {
    context: AuthorizedContext,
    tool_name: String,
    payload: serde_json::Value,
}

pub struct AuthorizedUtteranceRequest {
    context: AuthorizedContext,
    candidate: String,
}

pub struct AuthorizedExternalModelRequest {
    context: AuthorizedContext,
    artifact: ArtifactRef,
    payload: Vec<u8>,
}

macro_rules! context_getters {
    ($type:ty) => {
        impl $type {
            pub fn decision_id(&self) -> Uuid {
                self.context.decision_id
            }

            pub fn subject_id(&self) -> &SubjectId {
                &self.context.subject_id
            }

            pub fn session_id(&self) -> Uuid {
                self.context.session_id
            }

            pub fn principal_id(&self) -> &str {
                &self.context.principal_id
            }

            pub fn epochs(&self) -> ExecutionEpochs {
                self.context.epochs
            }
        }
    };
}

context_getters!(AuthorizedRequest);
context_getters!(AuthorizedToolRequest);
context_getters!(AuthorizedUtteranceRequest);
context_getters!(AuthorizedExternalModelRequest);

impl AuthorizedToolRequest {
    pub fn tool_name(&self) -> &str {
        &self.tool_name
    }

    pub fn payload(&self) -> &serde_json::Value {
        &self.payload
    }
}

impl AuthorizedUtteranceRequest {
    pub fn candidate(&self) -> &str {
        &self.candidate
    }
}

impl AuthorizedExternalModelRequest {
    pub fn artifact(&self) -> &ArtifactRef {
        &self.artifact
    }

    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

impl fmt::Debug for AuthorizedRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_authorized(formatter, &self.context)
    }
}

impl fmt::Debug for AuthorizedToolRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_authorized(formatter, &self.context)
    }
}

impl fmt::Debug for AuthorizedUtteranceRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_authorized(formatter, &self.context)
    }
}

impl fmt::Debug for AuthorizedExternalModelRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        debug_authorized(formatter, &self.context)
    }
}

fn debug_authorized(
    formatter: &mut fmt::Formatter<'_>,
    context: &AuthorizedContext,
) -> fmt::Result {
    formatter
        .debug_struct("AuthorizedRequest")
        .field("decision_id", &context.decision_id)
        .field("action_kind", &context.action_kind)
        .field("subject_id", &context.subject_id)
        .field("session_id", &context.session_id)
        .field("principal_id", &"REDACTED")
        .field("epochs", &context.epochs)
        .field("payload", &"REDACTED")
        .finish()
}

#[derive(Clone, Copy, Debug, Eq, thiserror::Error, PartialEq)]
#[error("trusted provider failed")]
pub struct ProviderError;

/// The dispatcher must consume the supplied epochs in the same execution
/// boundary. PolicyService consumes the permit before calling it, so provider
/// failures are never retried automatically. Dispatch methods run while the
/// coordinator's execution lease is held; dispatcher implementations must not
/// retain the coordinator or attempt an authorization-state mutation.
pub trait TrustedDispatcher: Send + Sync {
    fn start_recording(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn transcribe(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn search_memory(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn deliver_agent_utterance(
        &self,
        _request: AuthorizedUtteranceRequest,
    ) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn call_external_model(
        &self,
        _request: AuthorizedExternalModelRequest,
    ) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn export_research_data(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn family_access(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn pause_session(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }

    fn call_tool(&self, _request: AuthorizedToolRequest) -> Result<(), ProviderError> {
        Err(ProviderError)
    }
}

pub trait Clock: Send + Sync {
    fn now(&self) -> DateTime<Utc>;
}

pub trait DecisionIdSource: Send + Sync {
    fn next_id(&self) -> Uuid;
}

pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

pub struct UuidV4Source;

impl DecisionIdSource for UuidV4Source {
    fn next_id(&self) -> Uuid {
        Uuid::new_v4()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegistryLimits {
    pub(crate) max_total: usize,
    pub(crate) max_per_subject_session: usize,
    pub(crate) allow_ttl: Duration,
    pub(crate) pending_ttl: Duration,
}

impl RegistryLimits {
    pub fn new(
        max_total: usize,
        max_per_subject_session: usize,
        allow_ttl: Duration,
        pending_ttl: Duration,
    ) -> Result<Self, DependencyError> {
        if max_total == 0
            || max_per_subject_session == 0
            || allow_ttl.is_zero()
            || pending_ttl.is_zero()
            || allow_ttl > MAX_REGISTRY_TTL
            || pending_ttl > MAX_REGISTRY_TTL
            || chrono::Duration::from_std(allow_ttl).is_err()
            || chrono::Duration::from_std(pending_ttl).is_err()
        {
            return Err(DependencyError);
        }
        Ok(Self {
            max_total,
            max_per_subject_session,
            allow_ttl,
            pending_ttl,
        })
    }
}

impl Default for RegistryLimits {
    fn default() -> Self {
        Self {
            max_total: 4096,
            max_per_subject_session: 32,
            allow_ttl: Duration::from_secs(30),
            pending_ttl: Duration::from_secs(300),
        }
    }
}

pub struct PolicyPorts {
    pub(crate) coordinator: AuthorizationCoordinator,
    pub(crate) consent: Arc<dyn crate::ConsentProvider>,
    pub(crate) identity: Arc<dyn IdentityProvider>,
    pub(crate) safety: Arc<dyn SafetyContextProvider>,
    pub(crate) redaction: Arc<dyn RedactionProofProvider>,
    pub(crate) approvals: Arc<dyn HumanApprovalProvider>,
    pub(crate) dispatcher: Arc<dyn TrustedDispatcher>,
}

impl PolicyPorts {
    /// Every mutable provider must use this exact `coordinator` for all
    /// authorization-state changes. The dispatcher must not retain it.
    pub fn new(
        coordinator: AuthorizationCoordinator,
        consent: Arc<dyn crate::ConsentProvider>,
        identity: Arc<dyn IdentityProvider>,
        safety: Arc<dyn SafetyContextProvider>,
        redaction: Arc<dyn RedactionProofProvider>,
        approvals: Arc<dyn HumanApprovalProvider>,
        dispatcher: Arc<dyn TrustedDispatcher>,
    ) -> Self {
        Self {
            coordinator,
            consent,
            identity,
            safety,
            redaction,
            approvals,
            dispatcher,
        }
    }
}

pub struct PolicyRuntime {
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) ids: Arc<dyn DecisionIdSource>,
    pub(crate) limits: RegistryLimits,
}

impl PolicyRuntime {
    pub fn new(
        clock: Arc<dyn Clock>,
        ids: Arc<dyn DecisionIdSource>,
        limits: RegistryLimits,
    ) -> Self {
        Self { clock, ids, limits }
    }
}

impl Default for PolicyRuntime {
    fn default() -> Self {
        Self {
            clock: Arc::new(SystemClock),
            ids: Arc::new(UuidV4Source),
            limits: RegistryLimits::default(),
        }
    }
}

pub(crate) fn authorized_context(
    decision_id: Uuid,
    action_kind: ActionKind,
    subject_id: SubjectId,
    session_id: Uuid,
    principal_id: String,
    epochs: ExecutionEpochs,
) -> AuthorizedContext {
    AuthorizedContext {
        decision_id,
        action_kind,
        subject_id,
        session_id,
        principal_id,
        epochs,
    }
}

pub(crate) fn simple_request(context: AuthorizedContext) -> AuthorizedRequest {
    AuthorizedRequest { context }
}

pub(crate) fn tool_request(
    context: AuthorizedContext,
    tool_name: String,
    payload: serde_json::Value,
) -> AuthorizedToolRequest {
    AuthorizedToolRequest {
        context,
        tool_name,
        payload,
    }
}

pub(crate) fn utterance_request(
    context: AuthorizedContext,
    candidate: String,
) -> AuthorizedUtteranceRequest {
    AuthorizedUtteranceRequest { context, candidate }
}

pub(crate) fn external_request(
    context: AuthorizedContext,
    artifact: ArtifactRef,
    payload: Vec<u8>,
) -> AuthorizedExternalModelRequest {
    AuthorizedExternalModelRequest {
        context,
        artifact,
        payload,
    }
}
