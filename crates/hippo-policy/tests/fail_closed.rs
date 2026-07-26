use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier, RwLock};

use chrono::Utc;
use hippo_domain::{ConsentScope, ConsentState, SubjectId};
use hippo_policy::{
    Action, ApprovalAssertion, ArtifactRef, AuthContext, AuthorizationCoordinator,
    AuthorizedExternalModelRequest, AuthorizedRequest, AuthorizedUtteranceRequest, ConsentProvider,
    ConsentSnapshot, ConsentVersion, DependencyError, DispatchError, Effect, HumanApprovalProvider,
    IdentityProvider, IdentitySnapshot, PolicyDecision, PolicyEpoch, PolicyPorts, PolicyRequest,
    PolicyService, ProviderError, ReasonCode, RedactionProofProvider, Role, SafetyContextProvider,
    SafetyContextSnapshot, SafetyObservation, TrustedDispatcher, VerifiedHumanApproval,
    VerifiedRedactedArtifact,
};
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Clone)]
struct MutableConsent {
    snapshot: Arc<RwLock<Result<ConsentSnapshot, DependencyError>>>,
    coordinator: AuthorizationCoordinator,
}

impl MutableConsent {
    fn active(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(Ok(ConsentSnapshot {
                state: ConsentState::active([
                    ConsentScope::AudioRecording,
                    ConsentScope::Transcription,
                    ConsentScope::LocalAgentUse,
                    ConsentScope::ExternalModel,
                    ConsentScope::ResearchUse,
                    ConsentScope::FamilyAuthorization,
                ]),
                version: ConsentVersion::new(1).unwrap(),
            }))),
            coordinator,
        }
    }

    fn fail(&self) {
        self.coordinator
            .mutate(|| *self.snapshot.write().unwrap() = Err(DependencyError))
            .unwrap();
    }
}

impl ConsentProvider for MutableConsent {
    fn load_consent(&self, _subject_id: &SubjectId) -> Result<ConsentSnapshot, DependencyError> {
        self.snapshot.read().map_err(|_| DependencyError)?.clone()
    }
}

#[derive(Clone)]
struct MutableIdentity {
    identities: Arc<RwLock<HashMap<String, Result<IdentitySnapshot, DependencyError>>>>,
    coordinator: AuthorizationCoordinator,
}

impl MutableIdentity {
    fn new(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            identities: Arc::new(RwLock::new(HashMap::new())),
            coordinator,
        }
    }

    fn set(&self, auth: &AuthContext, principal: &str, role: Role, epoch: u64) {
        self.coordinator
            .mutate(|| {
                self.identities.write().unwrap().insert(
                    auth.as_opaque().to_owned(),
                    IdentitySnapshot::new(principal, role, PolicyEpoch::new(epoch).unwrap()),
                );
            })
            .unwrap();
    }

    fn fail(&self, auth: &AuthContext) {
        self.coordinator
            .mutate(|| {
                self.identities
                    .write()
                    .unwrap()
                    .insert(auth.as_opaque().to_owned(), Err(DependencyError));
            })
            .unwrap();
    }
}

impl IdentityProvider for MutableIdentity {
    fn resolve(
        &self,
        auth: &AuthContext,
        _subject_id: &SubjectId,
        _session_id: Uuid,
    ) -> Result<IdentitySnapshot, DependencyError> {
        self.identities
            .read()
            .map_err(|_| DependencyError)?
            .get(auth.as_opaque())
            .cloned()
            .unwrap_or(Err(DependencyError))
    }
}

#[derive(Clone)]
struct MutableSafety {
    snapshot: Arc<RwLock<Result<SafetyContextSnapshot, DependencyError>>>,
    coordinator: AuthorizationCoordinator,
}

impl MutableSafety {
    fn unavailable(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(Err(DependencyError))),
            coordinator,
        }
    }

    fn set(&self, candidate: &str, observations: Vec<SafetyObservation>, epoch: u64) {
        self.coordinator
            .mutate(|| {
                *self.snapshot.write().unwrap() = Ok(SafetyContextSnapshot::new(
                    PolicyEpoch::new(epoch).unwrap(),
                    candidate,
                    observations,
                ));
            })
            .unwrap();
    }
}

impl SafetyContextProvider for MutableSafety {
    fn load_context(
        &self,
        _subject_id: &SubjectId,
        _session_id: Uuid,
    ) -> Result<SafetyContextSnapshot, DependencyError> {
        self.snapshot.read().map_err(|_| DependencyError)?.clone()
    }
}

#[derive(Clone)]
struct MutableRedaction {
    proof: Arc<RwLock<Result<VerifiedRedactedArtifact, DependencyError>>>,
    coordinator: AuthorizationCoordinator,
}

impl MutableRedaction {
    fn unavailable(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            proof: Arc::new(RwLock::new(Err(DependencyError))),
            coordinator,
        }
    }

    fn set(&self, artifact: &ArtifactRef, payload: &[u8], epoch: u64) {
        self.coordinator
            .mutate(|| {
                *self.proof.write().unwrap() = Ok(VerifiedRedactedArtifact::new(
                    artifact.clone(),
                    Sha256::digest(b"synthetic-source").into(),
                    payload,
                    PolicyEpoch::new(epoch).unwrap(),
                ));
            })
            .unwrap();
    }
}

impl RedactionProofProvider for MutableRedaction {
    fn verify(&self, _artifact: &ArtifactRef) -> Result<VerifiedRedactedArtifact, DependencyError> {
        self.proof.read().map_err(|_| DependencyError)?.clone()
    }
}

struct UnavailableApprovals;

impl HumanApprovalProvider for UnavailableApprovals {
    fn verify(
        &self,
        _assertion: &ApprovalAssertion,
    ) -> Result<VerifiedHumanApproval, DependencyError> {
        Err(DependencyError)
    }

    fn load(&self, _approval_id: Uuid) -> Result<VerifiedHumanApproval, DependencyError> {
        Err(DependencyError)
    }
}

#[derive(Default)]
struct CountingDispatcher {
    calls: AtomicUsize,
}

impl CountingDispatcher {
    fn count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }

    fn called(&self) -> Result<(), ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

impl TrustedDispatcher for CountingDispatcher {
    fn search_memory(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        self.called()
    }

    fn deliver_agent_utterance(
        &self,
        _request: AuthorizedUtteranceRequest,
    ) -> Result<(), ProviderError> {
        self.called()
    }

    fn call_external_model(
        &self,
        _request: AuthorizedExternalModelRequest,
    ) -> Result<(), ProviderError> {
        self.called()
    }
}

struct Rig {
    service: Arc<PolicyService>,
    consent: Arc<MutableConsent>,
    identity: Arc<MutableIdentity>,
    safety: Arc<MutableSafety>,
    redaction: Arc<MutableRedaction>,
    dispatcher: Arc<CountingDispatcher>,
    auth: AuthContext,
    subject_id: SubjectId,
    session_id: Uuid,
}

impl Rig {
    fn new() -> Self {
        let coordinator = AuthorizationCoordinator::new();
        let consent = Arc::new(MutableConsent::active(coordinator.clone()));
        let identity = Arc::new(MutableIdentity::new(coordinator.clone()));
        let safety = Arc::new(MutableSafety::unavailable(coordinator.clone()));
        let redaction = Arc::new(MutableRedaction::unavailable(coordinator.clone()));
        let dispatcher = Arc::new(CountingDispatcher::default());
        let auth = AuthContext::new("synthetic-actor-token").unwrap();
        identity.set(&auth, "synthetic-agent", Role::SystemAgent, 1);
        let ports = PolicyPorts::new(
            coordinator,
            consent.clone(),
            identity.clone(),
            safety.clone(),
            redaction.clone(),
            Arc::new(UnavailableApprovals),
            dispatcher.clone(),
        );
        Self {
            service: Arc::new(PolicyService::new(ports)),
            consent,
            identity,
            safety,
            redaction,
            dispatcher,
            auth,
            subject_id: SubjectId::parse("synthetic-subject").unwrap(),
            session_id: Uuid::new_v4(),
        }
    }

    fn request(&self, action: Action) -> PolicyRequest {
        PolicyRequest::new(self.subject_id.clone(), self.session_id, action)
    }

    fn decide(&self, action: Action) -> PolicyDecision {
        self.service.decide(&self.auth, &self.request(action))
    }
}

#[test]
fn provider_failures_never_reach_the_trusted_dispatcher() {
    let consent = Rig::new();
    consent.consent.fail();
    let denied = consent.decide(Action::search_memory());
    assert_eq!(denied.reason_code, ReasonCode::ConsentUnavailable);
    assert_eq!(denied.consent_version, None);
    assert_eq!(
        consent.service.dispatch_search_memory(
            &denied,
            &consent.auth,
            &consent.subject_id,
            consent.session_id,
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(consent.dispatcher.count(), 0);

    let identity = Rig::new();
    identity.identity.fail(&identity.auth);
    let denied = identity.decide(Action::search_memory());
    assert_eq!(denied.reason_code, ReasonCode::IdentityUnavailable);
    assert_eq!(
        denied.consent_version,
        Some(ConsentVersion::new(1).unwrap())
    );
    assert_eq!(identity.dispatcher.count(), 0);

    let safety = Rig::new();
    let candidate = "synthetic safe candidate";
    let denied = safety.service.decide_agent_utterance(
        &safety.auth,
        safety.subject_id.clone(),
        safety.session_id,
        candidate,
    );
    assert_eq!(denied.reason_code, ReasonCode::SafetyUnavailable);
    assert_eq!(
        safety.service.dispatch_agent_utterance(
            &denied,
            &safety.auth,
            &safety.subject_id,
            safety.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(safety.dispatcher.count(), 0);

    let redaction = Rig::new();
    let artifact = ArtifactRef::new("synthetic-artifact").unwrap();
    let denied = redaction.decide(Action::call_external_model(artifact.clone()));
    assert_eq!(denied.reason_code, ReasonCode::RedactionProofUnavailable);
    assert_eq!(
        redaction.service.dispatch_external_model(
            &denied,
            &redaction.auth,
            &redaction.subject_id,
            redaction.session_id,
            &artifact,
            b"synthetic-redacted",
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(redaction.dispatcher.count(), 0);

    let approval = Rig::new();
    approval
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let request = approval.request(Action::agent_utterance(candidate));
    let pending = approval.service.decide_agent_utterance(
        &approval.auth,
        approval.subject_id.clone(),
        approval.session_id,
        candidate,
    );
    assert_eq!(pending.effect, Effect::RequireHumanApproval);
    let assertion = ApprovalAssertion::new("unavailable-approval").unwrap();
    assert!(
        approval
            .service
            .approve_after_human_review(&pending, &approval.auth, &request, &assertion)
            .is_err()
    );
    assert_eq!(
        approval.service.dispatch_agent_utterance(
            &pending,
            &approval.auth,
            &approval.subject_id,
            approval.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(approval.dispatcher.count(), 0);
}

#[test]
fn forged_or_wrongly_bound_requests_do_not_consume_a_valid_permit() {
    let rig = Rig::new();
    let decision = rig.decide(Action::search_memory());
    assert_eq!(decision.effect, Effect::Allow);

    let wrong_auth = AuthContext::new("synthetic-other-token").unwrap();
    rig.identity
        .set(&wrong_auth, "synthetic-other", Role::SystemAgent, 1);
    assert_eq!(
        rig.service
            .dispatch_search_memory(&decision, &wrong_auth, &rig.subject_id, rig.session_id,),
        Err(DispatchError::Denied)
    );

    let mut tampered = decision.clone();
    tampered.effect = Effect::Deny;
    assert_eq!(
        rig.service
            .dispatch_search_memory(&tampered, &rig.auth, &rig.subject_id, rig.session_id,),
        Err(DispatchError::Denied)
    );
    assert_eq!(
        rig.service
            .dispatch_search_memory(&decision, &rig.auth, &rig.subject_id, Uuid::new_v4(),),
        Err(DispatchError::Denied)
    );
    assert_eq!(rig.dispatcher.count(), 0);

    rig.service
        .dispatch_search_memory(&decision, &rig.auth, &rig.subject_id, rig.session_id)
        .unwrap();
    assert_eq!(rig.dispatcher.count(), 1);
    assert_eq!(
        rig.service
            .dispatch_search_memory(&decision, &rig.auth, &rig.subject_id, rig.session_id),
        Err(DispatchError::Denied)
    );
    assert_eq!(rig.dispatcher.count(), 1);
}

#[test]
fn allow_permit_is_consumed_only_once_under_concurrency() {
    let rig = Rig::new();
    let decision = rig.decide(Action::search_memory());
    let barrier = Arc::new(Barrier::new(8));
    let mut workers = Vec::new();
    for _ in 0..8 {
        let service = rig.service.clone();
        let decision = decision.clone();
        let auth = rig.auth.clone();
        let subject_id = rig.subject_id.clone();
        let barrier = barrier.clone();
        let session_id = rig.session_id;
        workers.push(std::thread::spawn(move || {
            barrier.wait();
            service.dispatch_search_memory(&decision, &auth, &subject_id, session_id)
        }));
    }
    let successes = workers
        .into_iter()
        .map(|worker| worker.join().unwrap().is_ok())
        .filter(|succeeded| *succeeded)
        .count();
    assert_eq!(successes, 1);
    assert_eq!(rig.dispatcher.count(), 1);
}

#[test]
fn external_payload_mismatch_does_not_consume_the_matching_permit() {
    let rig = Rig::new();
    let artifact = ArtifactRef::new("synthetic-artifact").unwrap();
    let payload = b"synthetic-redacted";
    rig.redaction.set(&artifact, payload, 1);
    let decision = rig.decide(Action::call_external_model(artifact.clone()));
    assert_eq!(decision.effect, Effect::Allow);

    assert_eq!(
        rig.service.dispatch_external_model(
            &decision,
            &rig.auth,
            &rig.subject_id,
            rig.session_id,
            &artifact,
            b"changed-payload",
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(rig.dispatcher.count(), 0);
    rig.service
        .dispatch_external_model(
            &decision,
            &rig.auth,
            &rig.subject_id,
            rig.session_id,
            &artifact,
            payload,
        )
        .unwrap();
    assert_eq!(rig.dispatcher.count(), 1);
}

#[test]
fn local_stop_and_debug_output_expose_no_execution_or_sensitive_payload() {
    let rig = Rig::new();
    let directive = rig
        .service
        .local_stop(rig.subject_id.clone(), rig.session_id);
    assert_eq!(directive.effect, Effect::Stop);
    assert!(directive.requires_audit);
    assert_eq!(rig.dispatcher.count(), 0);

    let candidate = "synthetic-secret-candidate";
    let artifact = ArtifactRef::new("synthetic-secret-artifact").unwrap();
    let action = Action::agent_utterance(candidate);
    let request = rig.request(action.clone());
    let debug = format!("{action:?} {request:?} {:?} {:?}", rig.auth, artifact);
    for secret in [
        candidate,
        "synthetic-actor-token",
        "synthetic-secret-artifact",
    ] {
        assert!(!debug.contains(secret));
    }

    let forged = PolicyDecision {
        decision_id: directive.directive_id,
        effect: Effect::Allow,
        reason_code: ReasonCode::PolicySatisfied,
        consent_version: Some(ConsentVersion::new(1).unwrap()),
        evaluated_at: Utc::now(),
        expires_at: Utc::now(),
        approval_id: None,
        reviewer_principal_hash: None,
    };
    assert_eq!(
        rig.service
            .dispatch_search_memory(&forged, &rig.auth, &rig.subject_id, rig.session_id,),
        Err(DispatchError::Denied)
    );
    assert_eq!(rig.dispatcher.count(), 0);
}
