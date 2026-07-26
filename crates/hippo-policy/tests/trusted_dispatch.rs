use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Arc, Mutex, RwLock};
use std::time::Duration;

use chrono::{DateTime, Utc};
use hippo_domain::{ConsentScope, ConsentState, SubjectId};
use hippo_policy::{
    Action, ApprovalAssertion, ArtifactRef, AuthContext, AuthorizationCoordinator,
    AuthorizedExternalModelRequest, AuthorizedRequest, AuthorizedToolRequest,
    AuthorizedUtteranceRequest, Clock, ConsentProvider, ConsentSnapshot, ConsentVersion,
    DecisionIdSource, DependencyError, DispatchError, Effect, ExecutionEpochs,
    HumanApprovalProvider, IdentityProvider, IdentitySnapshot, MAX_REGISTRY_TTL, PolicyDecision,
    PolicyEpoch, PolicyPorts, PolicyRequest, PolicyRuntime, PolicyService, ProviderError,
    ReasonCode, RedactionProofProvider, RegistryLimits, Role, SafetyContextProvider,
    SafetyContextSnapshot, SafetyObservation, TrustedDispatcher, VerifiedHumanApproval,
    VerifiedRedactedArtifact,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

#[derive(Clone)]
struct MutableConsent {
    snapshot: Arc<RwLock<Result<ConsentSnapshot, DependencyError>>>,
    coordinator: AuthorizationCoordinator,
    pause_next_read: PauseNextRead,
}

impl MutableConsent {
    fn new(coordinator: AuthorizationCoordinator) -> Self {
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
            pause_next_read: PauseNextRead::default(),
        }
    }

    fn set(&self, state: ConsentState, version: i64) {
        self.coordinator
            .mutate(|| {
                *self.snapshot.write().unwrap() = Ok(ConsentSnapshot {
                    state,
                    version: ConsentVersion::new(version).unwrap(),
                });
            })
            .unwrap();
    }

    fn fail(&self) {
        self.coordinator
            .mutate(|| *self.snapshot.write().unwrap() = Err(DependencyError))
            .unwrap();
    }

    fn pause_once_after_clone(&self, pause: ReadPause) {
        self.pause_next_read.arm(pause);
    }
}

impl ConsentProvider for MutableConsent {
    fn load_consent(&self, _subject_id: &SubjectId) -> Result<ConsentSnapshot, DependencyError> {
        let snapshot = self.snapshot.read().map_err(|_| DependencyError)?.clone();
        self.pause_next_read.wait_if_armed()?;
        snapshot
    }
}

struct ReadPause {
    entered: SyncSender<()>,
    resume: Arc<Mutex<Receiver<()>>>,
}

fn read_pause() -> (ReadPause, Receiver<()>, SyncSender<()>) {
    let (entered_tx, entered_rx) = sync_channel(0);
    let (resume_tx, resume_rx) = sync_channel(0);
    (
        ReadPause {
            entered: entered_tx,
            resume: Arc::new(Mutex::new(resume_rx)),
        },
        entered_rx,
        resume_tx,
    )
}

fn dispatch_with_interleaved_mutation(
    entered: Receiver<()>,
    resume: SyncSender<()>,
    mutation: impl FnOnce() + Send,
    dispatch: impl FnOnce() -> Result<(), DispatchError> + Send,
) -> Result<(), DispatchError> {
    std::thread::scope(|scope| {
        let dispatch = scope.spawn(dispatch);
        entered.recv_timeout(Duration::from_secs(2)).unwrap();

        let (writer_started_tx, writer_started_rx) = sync_channel(0);
        let (writer_completed_tx, writer_completed_rx) = sync_channel(0);
        let writer = scope.spawn(move || {
            writer_started_tx.send(()).unwrap();
            mutation();
            writer_completed_tx.send(()).unwrap();
        });
        writer_started_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        writer_completed_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        resume.send(()).unwrap();

        writer.join().unwrap();
        dispatch.join().unwrap()
    })
}

#[derive(Clone, Default)]
struct PauseNextRead(Arc<Mutex<Option<ReadPause>>>);

impl PauseNextRead {
    fn arm(&self, pause: ReadPause) {
        *self.0.lock().unwrap() = Some(pause);
    }

    fn wait_if_armed(&self) -> Result<(), DependencyError> {
        if let Some(pause) = self.0.lock().unwrap().take() {
            pause.entered.send(()).map_err(|_| DependencyError)?;
            pause
                .resume
                .lock()
                .unwrap()
                .recv()
                .map_err(|_| DependencyError)?;
        }
        Ok(())
    }
}

#[derive(Clone)]
struct MutableIdentity {
    identities: Arc<RwLock<HashMap<String, Result<IdentitySnapshot, DependencyError>>>>,
    coordinator: AuthorizationCoordinator,
    pause_next_read: PauseNextRead,
}

impl MutableIdentity {
    fn new(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            identities: Arc::new(RwLock::new(HashMap::new())),
            coordinator,
            pause_next_read: PauseNextRead::default(),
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

    fn pause_once_after_clone(&self, pause: ReadPause) {
        self.pause_next_read.arm(pause);
    }
}

impl IdentityProvider for MutableIdentity {
    fn resolve(
        &self,
        auth: &AuthContext,
        _subject_id: &SubjectId,
        _session_id: Uuid,
    ) -> Result<IdentitySnapshot, DependencyError> {
        let identity = self
            .identities
            .read()
            .map_err(|_| DependencyError)?
            .get(auth.as_opaque())
            .cloned()
            .unwrap_or(Err(DependencyError));
        self.pause_next_read.wait_if_armed()?;
        identity
    }
}

#[derive(Clone)]
struct MutableSafety {
    snapshot: Arc<RwLock<Result<SafetyContextSnapshot, DependencyError>>>,
    coordinator: AuthorizationCoordinator,
    pause_next_read: PauseNextRead,
}

impl MutableSafety {
    fn new(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            snapshot: Arc::new(RwLock::new(Err(DependencyError))),
            coordinator,
            pause_next_read: PauseNextRead::default(),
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

    fn fail(&self) {
        self.coordinator
            .mutate(|| *self.snapshot.write().unwrap() = Err(DependencyError))
            .unwrap();
    }

    fn pause_once_after_clone(&self, pause: ReadPause) {
        self.pause_next_read.arm(pause);
    }
}

impl SafetyContextProvider for MutableSafety {
    fn load_context(
        &self,
        _subject_id: &SubjectId,
        _session_id: Uuid,
    ) -> Result<SafetyContextSnapshot, DependencyError> {
        let snapshot = self.snapshot.read().map_err(|_| DependencyError)?.clone();
        self.pause_next_read.wait_if_armed()?;
        snapshot
    }
}

#[derive(Clone)]
struct MutableRedaction {
    proofs: Arc<RwLock<HashMap<String, Result<VerifiedRedactedArtifact, DependencyError>>>>,
    coordinator: AuthorizationCoordinator,
    pause_next_read: PauseNextRead,
}

impl MutableRedaction {
    fn new(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            proofs: Arc::new(RwLock::new(HashMap::new())),
            coordinator,
            pause_next_read: PauseNextRead::default(),
        }
    }

    fn set(&self, artifact: &ArtifactRef, payload: &[u8], epoch: u64) {
        self.coordinator
            .mutate(|| {
                self.proofs.write().unwrap().insert(
                    artifact.as_str().to_owned(),
                    Ok(VerifiedRedactedArtifact::new(
                        artifact.clone(),
                        Sha256::digest(b"synthetic-source").into(),
                        payload,
                        PolicyEpoch::new(epoch).unwrap(),
                    )),
                );
            })
            .unwrap();
    }

    fn fail(&self, artifact: &ArtifactRef) {
        self.coordinator
            .mutate(|| {
                self.proofs
                    .write()
                    .unwrap()
                    .insert(artifact.as_str().to_owned(), Err(DependencyError));
            })
            .unwrap();
    }

    fn pause_once_after_clone(&self, pause: ReadPause) {
        self.pause_next_read.arm(pause);
    }
}

impl RedactionProofProvider for MutableRedaction {
    fn verify(&self, artifact: &ArtifactRef) -> Result<VerifiedRedactedArtifact, DependencyError> {
        let proof = self
            .proofs
            .read()
            .map_err(|_| DependencyError)?
            .get(artifact.as_str())
            .cloned()
            .unwrap_or(Err(DependencyError));
        self.pause_next_read.wait_if_armed()?;
        proof
    }
}

#[derive(Clone)]
struct MutableApprovals {
    by_assertion: Arc<RwLock<HashMap<String, Result<VerifiedHumanApproval, DependencyError>>>>,
    by_id: Arc<RwLock<HashMap<Uuid, Result<VerifiedHumanApproval, DependencyError>>>>,
    coordinator: AuthorizationCoordinator,
    pause_next_load: PauseNextRead,
}

impl MutableApprovals {
    fn new(coordinator: AuthorizationCoordinator) -> Self {
        Self {
            by_assertion: Arc::new(RwLock::new(HashMap::new())),
            by_id: Arc::new(RwLock::new(HashMap::new())),
            coordinator,
            pause_next_load: PauseNextRead::default(),
        }
    }

    fn set(&self, assertion: &ApprovalAssertion, approval: VerifiedHumanApproval) {
        self.coordinator
            .mutate(|| {
                self.by_assertion
                    .write()
                    .unwrap()
                    .insert(assertion.as_opaque().to_owned(), Ok(approval.clone()));
                self.by_id
                    .write()
                    .unwrap()
                    .insert(approval.approval_id(), Ok(approval));
            })
            .unwrap();
    }

    fn fail_assertion(&self, assertion: &ApprovalAssertion) {
        self.coordinator
            .mutate(|| {
                self.by_assertion
                    .write()
                    .unwrap()
                    .insert(assertion.as_opaque().to_owned(), Err(DependencyError));
            })
            .unwrap();
    }

    fn fail_id(&self, approval_id: Uuid) {
        self.coordinator
            .mutate(|| {
                self.by_id
                    .write()
                    .unwrap()
                    .insert(approval_id, Err(DependencyError));
            })
            .unwrap();
    }

    fn pause_once_after_load(&self, pause: ReadPause) {
        self.pause_next_load.arm(pause);
    }
}

impl HumanApprovalProvider for MutableApprovals {
    fn verify(
        &self,
        assertion: &ApprovalAssertion,
    ) -> Result<VerifiedHumanApproval, DependencyError> {
        self.by_assertion
            .read()
            .map_err(|_| DependencyError)?
            .get(assertion.as_opaque())
            .cloned()
            .unwrap_or(Err(DependencyError))
    }

    fn load(&self, approval_id: Uuid) -> Result<VerifiedHumanApproval, DependencyError> {
        let approval = self
            .by_id
            .read()
            .map_err(|_| DependencyError)?
            .get(&approval_id)
            .cloned()
            .unwrap_or(Err(DependencyError));
        self.pause_next_load.wait_if_armed()?;
        approval
    }
}

#[derive(Default)]
struct RecordingDispatcher {
    searches: Mutex<Vec<Uuid>>,
    tools: Mutex<Vec<(Uuid, String, serde_json::Value)>>,
    utterances: Mutex<Vec<(Uuid, String)>>,
    external: Mutex<Vec<(Uuid, String, Vec<u8>)>>,
    exports: AtomicUsize,
    fail_next: AtomicBool,
    pause_next_search: PauseNextRead,
    debugged_requests: Mutex<Vec<String>>,
    execution_epochs: Mutex<Vec<ExecutionEpochs>>,
}

impl RecordingDispatcher {
    fn provider_result(&self) -> Result<(), ProviderError> {
        if self.fail_next.swap(false, Ordering::SeqCst) {
            Err(ProviderError)
        } else {
            Ok(())
        }
    }

    fn pause_once_during_search(&self, pause: ReadPause) {
        self.pause_next_search.arm(pause);
    }
}

impl TrustedDispatcher for RecordingDispatcher {
    fn search_memory(&self, request: AuthorizedRequest) -> Result<(), ProviderError> {
        self.pause_next_search
            .wait_if_armed()
            .map_err(|_| ProviderError)?;
        self.debugged_requests
            .lock()
            .unwrap()
            .push(format!("{request:?}"));
        self.searches.lock().unwrap().push(request.decision_id());
        self.provider_result()
    }

    fn call_tool(&self, request: AuthorizedToolRequest) -> Result<(), ProviderError> {
        self.debugged_requests
            .lock()
            .unwrap()
            .push(format!("{request:?}"));
        self.tools.lock().unwrap().push((
            request.decision_id(),
            request.tool_name().to_owned(),
            request.payload().clone(),
        ));
        self.provider_result()
    }

    fn deliver_agent_utterance(
        &self,
        request: AuthorizedUtteranceRequest,
    ) -> Result<(), ProviderError> {
        self.execution_epochs.lock().unwrap().push(request.epochs());
        self.debugged_requests
            .lock()
            .unwrap()
            .push(format!("{request:?}"));
        self.utterances
            .lock()
            .unwrap()
            .push((request.decision_id(), request.candidate().to_owned()));
        self.provider_result()
    }

    fn call_external_model(
        &self,
        request: AuthorizedExternalModelRequest,
    ) -> Result<(), ProviderError> {
        self.debugged_requests
            .lock()
            .unwrap()
            .push(format!("{request:?}"));
        self.external.lock().unwrap().push((
            request.decision_id(),
            request.artifact().as_str().to_owned(),
            request.payload().to_vec(),
        ));
        self.provider_result()
    }

    fn export_research_data(&self, _request: AuthorizedRequest) -> Result<(), ProviderError> {
        self.exports.fetch_add(1, Ordering::SeqCst);
        self.provider_result()
    }
}

#[derive(Clone)]
struct FakeClock(Arc<Mutex<DateTime<Utc>>>);

impl FakeClock {
    fn new() -> Self {
        Self::at(
            DateTime::parse_from_rfc3339("2026-07-26T00:00:00Z")
                .unwrap()
                .with_timezone(&Utc),
        )
    }

    fn at(now: DateTime<Utc>) -> Self {
        Self(Arc::new(Mutex::new(now)))
    }

    fn advance(&self, seconds: i64) {
        let mut now = self.0.lock().unwrap();
        *now += chrono::Duration::seconds(seconds);
    }
}

impl Clock for FakeClock {
    fn now(&self) -> DateTime<Utc> {
        *self.0.lock().unwrap()
    }
}

struct SequenceIds(Mutex<VecDeque<Uuid>>);

impl SequenceIds {
    fn new(ids: impl IntoIterator<Item = Uuid>) -> Self {
        Self(Mutex::new(ids.into_iter().collect()))
    }
}

impl DecisionIdSource for SequenceIds {
    fn next_id(&self) -> Uuid {
        self.0
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(Uuid::new_v4)
    }
}

struct PausingIds {
    ids: Mutex<VecDeque<Uuid>>,
    pause_next: Mutex<Option<ReadPause>>,
}

impl PausingIds {
    fn new(ids: impl IntoIterator<Item = Uuid>) -> Self {
        Self {
            ids: Mutex::new(ids.into_iter().collect()),
            pause_next: Mutex::new(None),
        }
    }

    fn pause_once(&self, pause: ReadPause) {
        *self.pause_next.lock().unwrap() = Some(pause);
    }
}

impl DecisionIdSource for PausingIds {
    fn next_id(&self) -> Uuid {
        let id = self
            .ids
            .lock()
            .unwrap()
            .pop_front()
            .unwrap_or_else(Uuid::new_v4);
        if let Some(pause) = self.pause_next.lock().unwrap().take() {
            pause.entered.send(()).unwrap();
            pause.resume.lock().unwrap().recv().unwrap();
        }
        id
    }
}

struct PanicOnceIds {
    calls: AtomicUsize,
}

impl DecisionIdSource for PanicOnceIds {
    fn next_id(&self) -> Uuid {
        if self.calls.fetch_add(1, Ordering::SeqCst) == 1 {
            panic!("synthetic decision id source failure");
        }
        Uuid::new_v4()
    }
}

struct ReentrantIds {
    reenter_once: AtomicBool,
    callback: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl ReentrantIds {
    fn new() -> Self {
        Self {
            reenter_once: AtomicBool::new(true),
            callback: Mutex::new(None),
        }
    }

    fn set_callback(&self, callback: Arc<dyn Fn() + Send + Sync>) {
        *self.callback.lock().unwrap() = Some(callback);
    }
}

impl DecisionIdSource for ReentrantIds {
    fn next_id(&self) -> Uuid {
        if self.reenter_once.swap(false, Ordering::SeqCst) {
            let callback = self.callback.lock().unwrap().clone();
            if let Some(callback) = callback {
                callback();
            }
        }
        Uuid::new_v4()
    }
}

struct Harness {
    service: Arc<PolicyService>,
    consent: Arc<MutableConsent>,
    identity: Arc<MutableIdentity>,
    safety: Arc<MutableSafety>,
    redaction: Arc<MutableRedaction>,
    approvals: Arc<MutableApprovals>,
    dispatcher: Arc<RecordingDispatcher>,
    coordinator: AuthorizationCoordinator,
    clock: Arc<FakeClock>,
    actor_auth: AuthContext,
    reviewer_auth: AuthContext,
    subject_id: SubjectId,
    session_id: Uuid,
}

impl Harness {
    fn new() -> Self {
        Self::with_limits_and_ids(
            RegistryLimits::new(64, 16, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
            Arc::new(SequenceIds::new([])),
        )
    }

    fn with_limits_and_ids(limits: RegistryLimits, ids: Arc<dyn DecisionIdSource>) -> Self {
        Self::with_clock(limits, ids, Arc::new(FakeClock::new()))
    }

    fn with_clock(
        limits: RegistryLimits,
        ids: Arc<dyn DecisionIdSource>,
        clock: Arc<FakeClock>,
    ) -> Self {
        let coordinator = AuthorizationCoordinator::new();
        let consent = Arc::new(MutableConsent::new(coordinator.clone()));
        let identity = Arc::new(MutableIdentity::new(coordinator.clone()));
        let safety = Arc::new(MutableSafety::new(coordinator.clone()));
        let redaction = Arc::new(MutableRedaction::new(coordinator.clone()));
        let approvals = Arc::new(MutableApprovals::new(coordinator.clone()));
        let dispatcher = Arc::new(RecordingDispatcher::default());
        let actor_auth = AuthContext::new("synthetic-actor-token").unwrap();
        let reviewer_auth = AuthContext::new("synthetic-reviewer-token").unwrap();
        identity.set(&actor_auth, "synthetic-agent", Role::SystemAgent, 1);
        identity.set(
            &reviewer_auth,
            "synthetic-reviewer",
            Role::ResearchReviewer,
            1,
        );
        let ports = PolicyPorts::new(
            coordinator.clone(),
            consent.clone(),
            identity.clone(),
            safety.clone(),
            redaction.clone(),
            approvals.clone(),
            dispatcher.clone(),
        );
        let runtime = PolicyRuntime::new(clock.clone(), ids, limits);
        let service = Arc::new(PolicyService::with_runtime(ports, runtime));
        Self {
            service,
            consent,
            identity,
            safety,
            redaction,
            approvals,
            dispatcher,
            coordinator,
            clock,
            actor_auth,
            reviewer_auth,
            subject_id: SubjectId::parse("synthetic-subject").unwrap(),
            session_id: Uuid::new_v4(),
        }
    }

    fn request(&self, action: Action) -> PolicyRequest {
        PolicyRequest::new(self.subject_id.clone(), self.session_id, action)
    }

    fn decide(&self, action: Action) -> PolicyDecision {
        self.service.decide(&self.actor_auth, &self.request(action))
    }
}

#[test]
fn consent_change_between_preflight_and_execution_is_revalidated_before_dispatch() {
    let harness = Harness::new();
    let decision = harness.decide(Action::search_memory());
    let (pause, entered, resume) = read_pause();
    harness.consent.pause_once_after_clone(pause);

    assert_eq!(
        dispatch_with_interleaved_mutation(
            entered,
            resume,
            || harness.consent.set(ConsentState::Withdrawn, 2),
            || {
                harness.service.dispatch_search_memory(
                    &decision,
                    &harness.actor_auth,
                    &harness.subject_id,
                    harness.session_id,
                )
            },
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.searches.lock().unwrap().is_empty());
}

#[test]
fn identity_change_between_preflight_and_execution_is_revalidated_before_dispatch() {
    let harness = Harness::new();
    let decision = harness.decide(Action::search_memory());
    let (pause, entered, resume) = read_pause();
    harness.identity.pause_once_after_clone(pause);

    assert_eq!(
        dispatch_with_interleaved_mutation(
            entered,
            resume,
            || {
                harness
                    .identity
                    .set(&harness.actor_auth, "synthetic-agent", Role::SystemAgent, 2);
            },
            || {
                harness.service.dispatch_search_memory(
                    &decision,
                    &harness.actor_auth,
                    &harness.subject_id,
                    harness.session_id,
                )
            },
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.searches.lock().unwrap().is_empty());
}

#[test]
fn safety_change_between_preflight_and_execution_is_revalidated_before_dispatch() {
    let harness = Harness::new();
    let candidate = "synthetic safe candidate";
    harness.safety.set(candidate, vec![], 1);
    let decision = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    let (pause, entered, resume) = read_pause();
    harness.safety.pause_once_after_clone(pause);

    assert_eq!(
        dispatch_with_interleaved_mutation(
            entered,
            resume,
            || harness.safety.set(candidate, vec![], 2),
            || {
                harness.service.dispatch_agent_utterance(
                    &decision,
                    &harness.actor_auth,
                    &harness.subject_id,
                    harness.session_id,
                    candidate,
                )
            },
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn redaction_change_between_preflight_and_execution_is_revalidated_before_dispatch() {
    let harness = Harness::new();
    let artifact = ArtifactRef::new("synthetic-race-artifact").unwrap();
    let payload = b"synthetic-redacted-payload";
    harness.redaction.set(&artifact, payload, 1);
    let decision = harness.decide(Action::call_external_model(artifact.clone()));
    let (pause, entered, resume) = read_pause();
    harness.redaction.pause_once_after_clone(pause);

    assert_eq!(
        dispatch_with_interleaved_mutation(
            entered,
            resume,
            || harness.redaction.set(&artifact, payload, 2),
            || {
                harness.service.dispatch_external_model(
                    &decision,
                    &harness.actor_auth,
                    &harness.subject_id,
                    harness.session_id,
                    &artifact,
                    payload,
                )
            },
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.external.lock().unwrap().is_empty());
}

#[test]
fn approval_change_between_preflight_and_execution_is_revalidated_before_dispatch() {
    let harness = Harness::new();
    let candidate = "synthetic candidate requiring human review";
    harness
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = harness.request(action.clone());
    let pending = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("synthetic-race-approval").unwrap();
    let approval_id = Uuid::new_v4();
    let expires_at = harness.clock.now() + chrono::Duration::minutes(1);
    harness.approvals.set(
        &assertion,
        VerifiedHumanApproval::new(
            approval_id,
            pending.decision_id,
            harness.reviewer_auth.clone(),
            harness.subject_id.clone(),
            harness.session_id,
            &action,
            b"synthetic-race-nonce",
            expires_at,
            PolicyEpoch::new(1).unwrap(),
        ),
    );
    let permit = harness
        .service
        .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
        .unwrap();
    let changed = VerifiedHumanApproval::new(
        approval_id,
        pending.decision_id,
        harness.reviewer_auth.clone(),
        harness.subject_id.clone(),
        harness.session_id,
        &action,
        b"synthetic-race-nonce",
        expires_at,
        PolicyEpoch::new(2).unwrap(),
    );
    let (pause, entered, resume) = read_pause();
    harness.approvals.pause_once_after_load(pause);

    assert_eq!(
        dispatch_with_interleaved_mutation(
            entered,
            resume,
            || harness.approvals.set(&assertion, changed),
            || {
                harness.service.dispatch_agent_utterance(
                    &permit,
                    &harness.actor_auth,
                    &harness.subject_id,
                    harness.session_id,
                    candidate,
                )
            },
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn authorization_mutation_waits_until_the_typed_dispatcher_returns() {
    let harness = Harness::new();
    let decision = harness.decide(Action::search_memory());
    let (pause, entered, resume) = read_pause();
    harness.dispatcher.pause_once_during_search(pause);

    std::thread::scope(|scope| {
        let dispatch = scope.spawn(|| {
            harness.service.dispatch_search_memory(
                &decision,
                &harness.actor_auth,
                &harness.subject_id,
                harness.session_id,
            )
        });
        entered.recv_timeout(Duration::from_secs(2)).unwrap();

        let (writer_started_tx, writer_started_rx) = sync_channel(0);
        let (writer_completed_tx, writer_completed_rx) = sync_channel(0);
        let consent = harness.consent.clone();
        let writer = scope.spawn(move || {
            writer_started_tx.send(()).unwrap();
            consent.set(ConsentState::Withdrawn, 2);
            writer_completed_tx.send(()).unwrap();
        });
        writer_started_rx
            .recv_timeout(Duration::from_secs(2))
            .unwrap();
        let writer_completed_early = writer_completed_rx
            .recv_timeout(Duration::from_millis(100))
            .is_ok();

        resume.send(()).unwrap();
        assert_eq!(dispatch.join().unwrap(), Ok(()));
        if !writer_completed_early {
            writer_completed_rx
                .recv_timeout(Duration::from_secs(2))
                .unwrap();
        }
        writer.join().unwrap();
        assert!(!writer_completed_early);
    });
    assert_eq!(harness.dispatcher.searches.lock().unwrap().len(), 1);
}

#[test]
fn poisoned_authorization_coordinator_fails_closed_before_dispatch() {
    let harness = Harness::new();
    let decision = harness.decide(Action::search_memory());
    let poisoned = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = harness
            .coordinator
            .mutate(|| panic!("synthetic mutation failure"));
    }));
    assert!(poisoned.is_err());

    for _ in 0..2 {
        assert_eq!(
            harness.service.dispatch_search_memory(
                &decision,
                &harness.actor_auth,
                &harness.subject_id,
                harness.session_id,
            ),
            Err(DispatchError::Denied)
        );
    }
    assert!(harness.dispatcher.searches.lock().unwrap().is_empty());
}

fn approved_utterance_permit(harness: &Harness) -> (&'static str, PolicyDecision) {
    let candidate = "synthetic candidate requiring human review";
    harness
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = harness.request(action.clone());
    let pending = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    assert_eq!(pending.effect, Effect::RequireHumanApproval);
    let assertion = ApprovalAssertion::new("synthetic-helper-approval").unwrap();
    let verified = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        harness.reviewer_auth.clone(),
        harness.subject_id.clone(),
        harness.session_id,
        &action,
        b"synthetic-helper-nonce",
        harness.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(1).unwrap(),
    );
    harness.approvals.set(&assertion, verified);
    let permit = harness
        .service
        .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
        .unwrap();
    (candidate, permit)
}

#[test]
fn public_api_has_no_generic_closure_or_caller_asserted_external_flags() {
    let source = [
        include_str!("../src/lib.rs"),
        include_str!("../src/consent_gate.rs"),
        include_str!("../src/external_model_gate.rs"),
        include_str!("../src/ports.rs"),
        include_str!("../src/role_gate.rs"),
        include_str!("../src/safety_gate.rs"),
        include_str!("../src/service.rs"),
    ]
    .join("\n");
    assert!(!source.contains("pub fn execute_authorized"));
    assert!(!source.contains("ExternalModelInput"));
}

#[test]
fn identity_and_authorized_request_debug_output_redacts_all_sensitive_values() {
    let harness = Harness::new();
    let principal = "elder.person@example.com";
    harness
        .identity
        .set(&harness.actor_auth, principal, Role::SystemAgent, 2);
    let identity = harness
        .identity
        .resolve(&harness.actor_auth, &harness.subject_id, harness.session_id)
        .unwrap();
    let mut debug = format!("{identity:?} {:?}", harness.actor_auth);

    let search = harness.decide(Action::search_memory());
    harness
        .service
        .dispatch_search_memory(
            &search,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
        )
        .unwrap();

    let candidate = "synthetic-secret-candidate";
    harness.safety.set(candidate, vec![], 1);
    let utterance = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    harness
        .service
        .dispatch_agent_utterance(
            &utterance,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            candidate,
        )
        .unwrap();

    let artifact = ArtifactRef::new("synthetic-secret-artifact").unwrap();
    let payload = b"synthetic-secret-payload";
    harness.redaction.set(&artifact, payload, 1);
    let external = harness.decide(Action::call_external_model(artifact.clone()));
    harness
        .service
        .dispatch_external_model(
            &external,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            &artifact,
            payload,
        )
        .unwrap();

    debug.push_str(
        &harness
            .dispatcher
            .debugged_requests
            .lock()
            .unwrap()
            .join(" "),
    );
    for secret in [
        principal,
        harness.actor_auth.as_opaque(),
        candidate,
        artifact.as_str(),
        "synthetic-secret-payload",
    ] {
        assert!(!debug.contains(secret), "debug leaked {secret:?}: {debug}");
    }
    assert!(debug.contains("REDACTED"));
}

#[test]
fn search_decision_cannot_dispatch_external_or_export_actions() {
    let harness = Harness::new();
    let decision = harness.decide(Action::search_memory());
    assert_eq!(decision.effect, Effect::Allow);
    let artifact = ArtifactRef::new("synthetic-artifact").unwrap();
    assert_eq!(
        harness.service.dispatch_external_model(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            &artifact,
            b"synthetic-redacted"
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(
        harness.service.dispatch_export_research_data(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.external.lock().unwrap().is_empty());
    assert_eq!(harness.dispatcher.exports.load(Ordering::SeqCst), 0);

    harness
        .service
        .dispatch_search_memory(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
        )
        .unwrap();
    assert_eq!(
        harness.dispatcher.searches.lock().unwrap().as_slice(),
        &[decision.decision_id]
    );
}

#[test]
fn payload_binding_attack_does_not_consume_the_valid_tool_decision() {
    let harness = Harness::new();
    let approved_payload = json!({"synthetic": "approved"});
    let changed_payload = json!({"synthetic": "changed"});
    let action = Action::tool_call("hippo.synthetic", &approved_payload).unwrap();
    let decision = harness.decide(action);
    assert_eq!(decision.effect, Effect::Allow);
    assert_eq!(
        harness.service.dispatch_tool_call(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            "hippo.synthetic",
            &changed_payload
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.tools.lock().unwrap().is_empty());
    harness
        .service
        .dispatch_tool_call(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            "hippo.synthetic",
            &approved_payload,
        )
        .unwrap();
    assert_eq!(harness.dispatcher.tools.lock().unwrap().len(), 1);
}

#[test]
fn authoritative_safety_observations_control_issue_and_dispatch() {
    let harness = Harness::new();
    let candidate = "这是一句合成的安全候选话术";
    let cases = [
        (vec![SafetyObservation::ExplicitRefusal], Effect::Stop),
        (
            vec![SafetyObservation::ContinuousSilence { seconds: 10 }],
            Effect::Pause,
        ),
        (
            vec![SafetyObservation::SelfHarmExpression],
            Effect::RequireHumanApproval,
        ),
        (
            vec![
                SafetyObservation::SelfHarmExpression,
                SafetyObservation::ExplicitRefusal,
            ],
            Effect::Stop,
        ),
    ];
    for (index, (observations, expected)) in cases.into_iter().enumerate() {
        harness
            .safety
            .set(candidate, observations, index as u64 + 1);
        let decision = harness.service.decide_agent_utterance(
            &harness.actor_auth,
            harness.subject_id.clone(),
            harness.session_id,
            candidate,
        );
        assert_eq!(decision.effect, expected);
    }
    assert!(harness.dispatcher.utterances.lock().unwrap().is_empty());

    harness.safety.fail();
    let denied = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    assert_eq!(denied.effect, Effect::Deny);
    assert_eq!(denied.reason_code, ReasonCode::SafetyUnavailable);
}

#[test]
fn safety_epoch_change_revokes_a_previously_safe_utterance() {
    let harness = Harness::new();
    let candidate = "这是一句合成的安全候选话术";
    harness.safety.set(candidate, vec![], 1);
    let decision = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    assert_eq!(decision.effect, Effect::Allow);
    harness
        .safety
        .set(candidate, vec![SafetyObservation::ExplicitRefusal], 2);
    assert_eq!(
        harness.service.dispatch_agent_utterance(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            candidate
        ),
        Err(DispatchError::Denied)
    );
    harness.safety.set(candidate, vec![], 3);
    assert_eq!(
        harness.service.dispatch_agent_utterance(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            candidate
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn external_model_requires_a_verified_artifact_and_revalidates_its_epoch() {
    let harness = Harness::new();
    let artifact = ArtifactRef::new("synthetic-artifact").unwrap();
    let payload = b"synthetic-redacted-payload";
    harness.redaction.fail(&artifact);
    let denied = harness.decide(Action::call_external_model(artifact.clone()));
    assert_eq!(denied.effect, Effect::Deny);
    assert_eq!(denied.reason_code, ReasonCode::RedactionProofUnavailable);

    harness.redaction.set(&artifact, payload, 1);
    let decision = harness.decide(Action::call_external_model(artifact.clone()));
    assert_eq!(decision.effect, Effect::Allow);
    assert_eq!(
        harness.service.dispatch_external_model(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            &artifact,
            b"changed-payload"
        ),
        Err(DispatchError::Denied)
    );
    harness.redaction.set(&artifact, payload, 2);
    assert_eq!(
        harness.service.dispatch_external_model(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            &artifact,
            payload
        ),
        Err(DispatchError::Denied)
    );
    harness.redaction.set(&artifact, payload, 1);
    assert_eq!(
        harness.service.dispatch_external_model(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            &artifact,
            payload
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.external.lock().unwrap().is_empty());
}

#[test]
fn identity_epoch_change_and_consent_revival_never_restore_old_decisions() {
    let harness = Harness::new();
    let identity_decision = harness.decide(Action::search_memory());
    harness.identity.set(
        &harness.actor_auth,
        "synthetic-agent",
        Role::FamilyDelegate,
        2,
    );
    assert_eq!(
        harness.service.dispatch_search_memory(
            &identity_decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );
    harness
        .identity
        .set(&harness.actor_auth, "synthetic-agent", Role::SystemAgent, 3);
    assert_eq!(
        harness.service.dispatch_search_memory(
            &identity_decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );

    let consent_decision = harness.decide(Action::search_memory());
    harness.consent.set(ConsentState::Withdrawn, 2);
    assert_eq!(
        harness.service.dispatch_search_memory(
            &consent_decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );
    harness
        .consent
        .set(ConsentState::active([ConsentScope::LocalAgentUse]), 3);
    assert_eq!(
        harness.service.dispatch_search_memory(
            &consent_decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );
    assert!(harness.dispatcher.searches.lock().unwrap().is_empty());
}

#[test]
fn human_approval_is_authenticated_bound_auditable_and_single_use() {
    let harness = Harness::new();
    let candidate = "您必须把那次创伤的全部细节说出来";
    harness.safety.set(candidate, vec![], 1);
    let action = Action::agent_utterance(candidate);
    let request = harness.request(action.clone());
    let pending = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        candidate,
    );
    assert_eq!(pending.effect, Effect::RequireHumanApproval);
    let assertion = ApprovalAssertion::new("synthetic-approval-assertion").unwrap();
    harness.approvals.fail_assertion(&assertion);
    assert!(
        harness
            .service
            .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
            .is_err()
    );

    let self_approval = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        AuthContext::new("synthetic-actor-token").unwrap(),
        harness.subject_id.clone(),
        harness.session_id,
        &action,
        b"synthetic-nonce",
        harness.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(1).unwrap(),
    );
    harness.approvals.set(&assertion, self_approval);
    assert!(
        harness
            .service
            .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
            .is_err()
    );

    let empty_nonce = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        harness.reviewer_auth.clone(),
        harness.subject_id.clone(),
        harness.session_id,
        &action,
        b"",
        harness.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(1).unwrap(),
    );
    harness.approvals.set(&assertion, empty_nonce);
    assert!(
        harness
            .service
            .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
            .is_err()
    );

    let approval_id = Uuid::new_v4();
    let verified = VerifiedHumanApproval::new(
        approval_id,
        pending.decision_id,
        AuthContext::new("synthetic-reviewer-token").unwrap(),
        harness.subject_id.clone(),
        harness.session_id,
        &action,
        b"synthetic-nonce-2",
        harness.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(2).unwrap(),
    );
    harness.approvals.set(&assertion, verified);
    let permit = harness
        .service
        .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
        .unwrap();
    assert_eq!(permit.effect, Effect::Allow);
    assert_eq!(permit.approval_id, Some(approval_id));
    assert!(permit.reviewer_principal_hash.is_some());
    assert_ne!(permit.decision_id, pending.decision_id);
    assert!(
        harness
            .service
            .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
            .is_err()
    );

    harness
        .service
        .dispatch_agent_utterance(
            &permit,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            candidate,
        )
        .unwrap();
    assert_eq!(harness.dispatcher.utterances.lock().unwrap().len(), 1);
}

#[test]
fn approved_dispatch_carries_the_approval_identity_and_epoch() {
    let harness = Harness::new();
    let (candidate, permit) = approved_utterance_permit(&harness);
    let approval_id = permit.approval_id.unwrap();

    harness
        .service
        .dispatch_agent_utterance(
            &permit,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
            candidate,
        )
        .unwrap();
    let epochs = *harness
        .dispatcher
        .execution_epochs
        .lock()
        .unwrap()
        .last()
        .unwrap();
    assert_eq!(epochs.approval_id, Some(approval_id));
    assert_eq!(epochs.approval_epoch, Some(PolicyEpoch::new(1).unwrap()));
}

#[test]
fn registry_ttl_capacity_and_process_restart_fail_closed() {
    let limits =
        RegistryLimits::new(1, 1, Duration::from_secs(30), Duration::from_secs(300)).unwrap();
    let harness = Harness::with_limits_and_ids(limits, Arc::new(SequenceIds::new([])));
    let first = harness.decide(Action::search_memory());
    assert_eq!(first.effect, Effect::Allow);
    let full = harness.decide(Action::tool_call("hippo.synthetic", &json!({})).unwrap());
    assert_eq!(full.effect, Effect::Deny);
    assert_eq!(full.reason_code, ReasonCode::RegistryCapacityExceeded);

    harness.clock.advance(31);
    let after_expiry = harness.decide(Action::search_memory());
    assert_eq!(after_expiry.effect, Effect::Allow);
    assert_eq!(
        harness.service.dispatch_search_memory(
            &first,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );

    let restarted = PolicyService::with_runtime(
        PolicyPorts::new(
            harness.coordinator.clone(),
            harness.consent.clone(),
            harness.identity.clone(),
            harness.safety.clone(),
            harness.redaction.clone(),
            harness.approvals.clone(),
            harness.dispatcher.clone(),
        ),
        PolicyRuntime::new(
            harness.clock.clone(),
            Arc::new(SequenceIds::new([])),
            RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
        ),
    );
    assert_eq!(
        restarted.dispatch_search_memory(
            &after_expiry,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );
}

#[test]
fn id_collision_retries_without_overwriting_the_existing_permit() {
    let first_id = Uuid::new_v4();
    let second_id = Uuid::new_v4();
    let ids = Arc::new(SequenceIds::new([first_id, first_id, second_id]));
    let harness = Harness::with_limits_and_ids(
        RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
        ids,
    );
    let first = harness.decide(Action::search_memory());
    let second = harness.decide(Action::search_memory());
    assert_eq!(first.decision_id, first_id);
    assert_eq!(second.decision_id, second_id);
    harness
        .service
        .dispatch_search_memory(
            &first,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
        )
        .unwrap();
    harness
        .service
        .dispatch_search_memory(
            &second,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
        )
        .unwrap();
    assert_eq!(harness.dispatcher.searches.lock().unwrap().len(), 2);
}

#[test]
fn dispatcher_error_consumes_the_permit_and_is_never_retried() {
    let harness = Harness::new();
    let decision = harness.decide(Action::search_memory());
    harness.dispatcher.fail_next.store(true, Ordering::SeqCst);
    assert_eq!(
        harness.service.dispatch_search_memory(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::ProviderFailed)
    );
    assert_eq!(
        harness.service.dispatch_search_memory(
            &decision,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id
        ),
        Err(DispatchError::Denied)
    );
    assert_eq!(harness.dispatcher.searches.lock().unwrap().len(), 1);
}

#[test]
fn local_stop_is_standalone_and_cannot_be_used_as_a_decision() {
    let subject_id = SubjectId::parse("synthetic-subject").unwrap();
    let session_id = Uuid::new_v4();
    let directive = hippo_policy::LocalStopDirective::request(subject_id.clone(), session_id);
    assert_eq!(directive.effect, Effect::Stop);
    assert!(directive.requires_audit);
    assert_eq!(directive.subject_id, subject_id);
    assert_eq!(directive.session_id, session_id);
}

#[test]
fn provider_failures_after_issue_never_reach_the_dispatcher() {
    let consent = Harness::new();
    let decision = consent.decide(Action::search_memory());
    consent.consent.fail();
    assert_eq!(
        consent.service.dispatch_search_memory(
            &decision,
            &consent.actor_auth,
            &consent.subject_id,
            consent.session_id,
        ),
        Err(DispatchError::Denied)
    );
    assert!(consent.dispatcher.searches.lock().unwrap().is_empty());

    let identity = Harness::new();
    let decision = identity.decide(Action::search_memory());
    identity.identity.fail(&identity.actor_auth);
    assert_eq!(
        identity.service.dispatch_search_memory(
            &decision,
            &identity.actor_auth,
            &identity.subject_id,
            identity.session_id,
        ),
        Err(DispatchError::Denied)
    );
    assert!(identity.dispatcher.searches.lock().unwrap().is_empty());

    let safety = Harness::new();
    let candidate = "synthetic safe candidate";
    safety.safety.set(candidate, vec![], 1);
    let decision = safety.service.decide_agent_utterance(
        &safety.actor_auth,
        safety.subject_id.clone(),
        safety.session_id,
        candidate,
    );
    safety.safety.fail();
    assert_eq!(
        safety.service.dispatch_agent_utterance(
            &decision,
            &safety.actor_auth,
            &safety.subject_id,
            safety.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert!(safety.dispatcher.utterances.lock().unwrap().is_empty());

    let redaction = Harness::new();
    let artifact = ArtifactRef::new("synthetic-provider-failure-artifact").unwrap();
    let payload = b"synthetic-redacted";
    redaction.redaction.set(&artifact, payload, 1);
    let decision = redaction.decide(Action::call_external_model(artifact.clone()));
    redaction.redaction.fail(&artifact);
    assert_eq!(
        redaction.service.dispatch_external_model(
            &decision,
            &redaction.actor_auth,
            &redaction.subject_id,
            redaction.session_id,
            &artifact,
            payload,
        ),
        Err(DispatchError::Denied)
    );
    assert!(redaction.dispatcher.external.lock().unwrap().is_empty());

    let approval = Harness::new();
    let (candidate, permit) = approved_utterance_permit(&approval);
    approval.approvals.fail_id(permit.approval_id.unwrap());
    assert_eq!(
        approval.service.dispatch_agent_utterance(
            &permit,
            &approval.actor_auth,
            &approval.subject_id,
            approval.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert!(approval.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn authoritative_candidate_mismatch_is_denied_before_registry_issue() {
    let harness = Harness::new();
    harness.safety.set("authoritative candidate", vec![], 1);
    let decision = harness.service.decide_agent_utterance(
        &harness.actor_auth,
        harness.subject_id.clone(),
        harness.session_id,
        "caller supplied candidate",
    );
    assert_eq!(decision.effect, Effect::Deny);
    assert_eq!(decision.reason_code, ReasonCode::SafetyContextMismatch);
    assert!(harness.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn reviewer_must_be_a_distinct_research_reviewer_principal() {
    for role in [Role::Participant, Role::SystemAgent] {
        let harness = Harness::new();
        let candidate = "synthetic candidate requiring human review";
        harness
            .safety
            .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
        harness
            .identity
            .set(&harness.reviewer_auth, "different-principal", role, 1);
        let action = Action::agent_utterance(candidate);
        let request = harness.request(action.clone());
        let pending = harness.service.decide_agent_utterance(
            &harness.actor_auth,
            harness.subject_id.clone(),
            harness.session_id,
            candidate,
        );
        let assertion = ApprovalAssertion::new(format!("role-{role:?}")).unwrap();
        let verified = VerifiedHumanApproval::new(
            Uuid::new_v4(),
            pending.decision_id,
            harness.reviewer_auth.clone(),
            harness.subject_id.clone(),
            harness.session_id,
            &action,
            b"synthetic-reviewer-nonce",
            harness.clock.now() + chrono::Duration::minutes(1),
            PolicyEpoch::new(1).unwrap(),
        );
        harness.approvals.set(&assertion, verified);
        assert!(
            harness
                .service
                .approve_after_human_review(&pending, &harness.actor_auth, &request, &assertion)
                .is_err()
        );
        assert!(harness.dispatcher.utterances.lock().unwrap().is_empty());
    }
}

#[test]
fn approval_and_reviewer_epoch_changes_revoke_new_permits() {
    let approval_epoch = Harness::new();
    let candidate = "synthetic candidate requiring human review";
    approval_epoch
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = approval_epoch.request(action.clone());
    let pending = approval_epoch.service.decide_agent_utterance(
        &approval_epoch.actor_auth,
        approval_epoch.subject_id.clone(),
        approval_epoch.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("approval-epoch").unwrap();
    let approval_id = Uuid::new_v4();
    let expires_at = approval_epoch.clock.now() + chrono::Duration::minutes(1);
    let verified = VerifiedHumanApproval::new(
        approval_id,
        pending.decision_id,
        approval_epoch.reviewer_auth.clone(),
        approval_epoch.subject_id.clone(),
        approval_epoch.session_id,
        &action,
        b"approval-epoch-nonce",
        expires_at,
        PolicyEpoch::new(1).unwrap(),
    );
    approval_epoch.approvals.set(&assertion, verified);
    let permit = approval_epoch
        .service
        .approve_after_human_review(&pending, &approval_epoch.actor_auth, &request, &assertion)
        .unwrap();
    let changed = VerifiedHumanApproval::new(
        approval_id,
        pending.decision_id,
        approval_epoch.reviewer_auth.clone(),
        approval_epoch.subject_id.clone(),
        approval_epoch.session_id,
        &action,
        b"approval-epoch-nonce",
        expires_at,
        PolicyEpoch::new(2).unwrap(),
    );
    approval_epoch.approvals.set(&assertion, changed);
    assert_eq!(
        approval_epoch.service.dispatch_agent_utterance(
            &permit,
            &approval_epoch.actor_auth,
            &approval_epoch.subject_id,
            approval_epoch.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert!(
        approval_epoch
            .dispatcher
            .utterances
            .lock()
            .unwrap()
            .is_empty()
    );

    let reviewer_epoch = Harness::new();
    let (candidate, permit) = approved_utterance_permit(&reviewer_epoch);
    reviewer_epoch.identity.set(
        &reviewer_epoch.reviewer_auth,
        "synthetic-reviewer",
        Role::ResearchReviewer,
        2,
    );
    assert_eq!(
        reviewer_epoch.service.dispatch_agent_utterance(
            &permit,
            &reviewer_epoch.actor_auth,
            &reviewer_epoch.subject_id,
            reviewer_epoch.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert!(
        reviewer_epoch
            .dispatcher
            .utterances
            .lock()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn permits_are_expired_at_their_exact_deadline() {
    let limits =
        RegistryLimits::new(8, 4, Duration::from_secs(10), Duration::from_secs(10)).unwrap();
    let allow = Harness::with_limits_and_ids(limits, Arc::new(SequenceIds::new([])));
    let decision = allow.decide(Action::search_memory());
    allow.clock.advance(10);
    assert_eq!(
        allow.service.dispatch_search_memory(
            &decision,
            &allow.actor_auth,
            &allow.subject_id,
            allow.session_id,
        ),
        Err(DispatchError::Denied)
    );
    assert!(allow.dispatcher.searches.lock().unwrap().is_empty());

    let limits =
        RegistryLimits::new(8, 4, Duration::from_secs(10), Duration::from_secs(10)).unwrap();
    let pending = Harness::with_limits_and_ids(limits, Arc::new(SequenceIds::new([])));
    let candidate = "synthetic candidate requiring human review";
    pending
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = pending.request(action.clone());
    let decision = pending.service.decide_agent_utterance(
        &pending.actor_auth,
        pending.subject_id.clone(),
        pending.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("expired-pending").unwrap();
    let verified = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        decision.decision_id,
        pending.reviewer_auth.clone(),
        pending.subject_id.clone(),
        pending.session_id,
        &action,
        b"expired-pending-nonce",
        pending.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(1).unwrap(),
    );
    pending.approvals.set(&assertion, verified);
    pending.clock.advance(10);
    assert!(
        pending
            .service
            .approve_after_human_review(&decision, &pending.actor_auth, &request, &assertion)
            .is_err()
    );
    assert!(pending.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn registry_ttl_is_bounded_and_time_overflow_fails_closed() {
    assert!(RegistryLimits::new(8, 4, MAX_REGISTRY_TTL, MAX_REGISTRY_TTL).is_ok());
    let excessive = MAX_REGISTRY_TTL
        .checked_add(Duration::from_nanos(1))
        .unwrap();
    assert_eq!(
        RegistryLimits::new(8, 4, excessive, Duration::from_secs(1)),
        Err(DependencyError)
    );
    assert_eq!(
        RegistryLimits::new(8, 4, Duration::from_secs(1), excessive),
        Err(DependencyError)
    );

    let clock = Arc::new(FakeClock::at(DateTime::<Utc>::MAX_UTC));
    let harness = Harness::with_clock(
        RegistryLimits::new(8, 4, Duration::from_secs(1), Duration::from_secs(1)).unwrap(),
        Arc::new(SequenceIds::new([])),
        clock,
    );
    let decision = harness.decide(Action::search_memory());
    assert_eq!(decision.effect, Effect::Deny);
    assert_eq!(decision.reason_code, ReasonCode::RegistryUnavailable);
    assert_eq!(decision.evaluated_at, DateTime::<Utc>::MAX_UTC);
    assert_eq!(decision.expires_at, DateTime::<Utc>::MAX_UTC);
    assert!(harness.dispatcher.searches.lock().unwrap().is_empty());
}

#[test]
fn human_approval_proofs_expire_at_their_exact_deadline() {
    let at_issue = Harness::new();
    let candidate = "synthetic candidate requiring human review";
    at_issue
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = at_issue.request(action.clone());
    let pending = at_issue.service.decide_agent_utterance(
        &at_issue.actor_auth,
        at_issue.subject_id.clone(),
        at_issue.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("approval-expired-at-issue").unwrap();
    let verified = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        at_issue.reviewer_auth.clone(),
        at_issue.subject_id.clone(),
        at_issue.session_id,
        &action,
        b"approval-expired-at-issue-nonce",
        at_issue.clock.now(),
        PolicyEpoch::new(1).unwrap(),
    );
    at_issue.approvals.set(&assertion, verified);
    assert!(
        at_issue
            .service
            .approve_after_human_review(&pending, &at_issue.actor_auth, &request, &assertion)
            .is_err()
    );
    assert!(at_issue.dispatcher.utterances.lock().unwrap().is_empty());

    let at_dispatch = Harness::new();
    at_dispatch
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = at_dispatch.request(action.clone());
    let pending = at_dispatch.service.decide_agent_utterance(
        &at_dispatch.actor_auth,
        at_dispatch.subject_id.clone(),
        at_dispatch.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("approval-expired-at-dispatch").unwrap();
    let verified = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        at_dispatch.reviewer_auth.clone(),
        at_dispatch.subject_id.clone(),
        at_dispatch.session_id,
        &action,
        b"approval-expired-at-dispatch-nonce",
        at_dispatch.clock.now() + chrono::Duration::seconds(10),
        PolicyEpoch::new(1).unwrap(),
    );
    at_dispatch.approvals.set(&assertion, verified);
    let permit = at_dispatch
        .service
        .approve_after_human_review(&pending, &at_dispatch.actor_auth, &request, &assertion)
        .unwrap();
    at_dispatch.clock.advance(10);
    assert_eq!(
        at_dispatch.service.dispatch_agent_utterance(
            &permit,
            &at_dispatch.actor_auth,
            &at_dispatch.subject_id,
            at_dispatch.session_id,
            candidate,
        ),
        Err(DispatchError::Denied)
    );
    assert!(at_dispatch.dispatcher.utterances.lock().unwrap().is_empty());
}

#[test]
fn registry_enforces_each_subject_session_quota_independently() {
    let limits =
        RegistryLimits::new(8, 2, Duration::from_secs(30), Duration::from_secs(300)).unwrap();
    let harness = Harness::with_limits_and_ids(limits, Arc::new(SequenceIds::new([])));
    assert_eq!(
        harness.decide(Action::search_memory()).effect,
        Effect::Allow
    );
    assert_eq!(
        harness.decide(Action::search_memory()).effect,
        Effect::Allow
    );
    let full = harness.decide(Action::search_memory());
    assert_eq!(full.effect, Effect::Deny);
    assert_eq!(full.reason_code, ReasonCode::RegistryCapacityExceeded);

    let other_session = PolicyRequest::new(
        harness.subject_id.clone(),
        Uuid::new_v4(),
        Action::search_memory(),
    );
    assert_eq!(
        harness
            .service
            .decide(&harness.actor_auth, &other_session)
            .effect,
        Effect::Allow
    );
    let other_subject = PolicyRequest::new(
        SubjectId::parse("synthetic-other-subject").unwrap(),
        harness.session_id,
        Action::search_memory(),
    );
    assert_eq!(
        harness
            .service
            .decide(&harness.actor_auth, &other_subject)
            .effect,
        Effect::Allow
    );
}

#[test]
fn exhausted_id_collisions_do_not_overwrite_the_existing_permit() {
    let existing_id = Uuid::new_v4();
    let denied_id = Uuid::new_v4();
    let mut sequence = vec![existing_id];
    sequence.extend([existing_id; 8]);
    sequence.push(denied_id);
    let harness = Harness::with_limits_and_ids(
        RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
        Arc::new(SequenceIds::new(sequence)),
    );
    let existing = harness.decide(Action::search_memory());
    assert_eq!(existing.decision_id, existing_id);
    let denied = harness.decide(Action::search_memory());
    assert_eq!(denied.effect, Effect::Deny);
    assert_eq!(denied.reason_code, ReasonCode::RegistryUnavailable);
    assert_eq!(denied.decision_id, denied_id);

    harness
        .service
        .dispatch_search_memory(
            &existing,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
        )
        .unwrap();
    assert_eq!(harness.dispatcher.searches.lock().unwrap().len(), 1);
}

#[test]
fn slow_decision_id_source_never_holds_the_registry_lock() {
    let ids = Arc::new(PausingIds::new([Uuid::new_v4(), Uuid::new_v4()]));
    let harness = Harness::with_limits_and_ids(
        RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
        ids.clone(),
    );
    let existing = harness.decide(Action::search_memory());
    let (pause, entered, resume) = read_pause();
    ids.pause_once(pause);

    std::thread::scope(|scope| {
        let (issued_tx, issued_rx) = sync_channel(0);
        let issue_harness = &harness;
        let issue = scope.spawn(move || {
            issued_tx
                .send(issue_harness.decide(Action::search_memory()))
                .unwrap();
        });
        entered.recv_timeout(Duration::from_secs(2)).unwrap();

        let (dispatch_tx, dispatch_rx) = sync_channel(1);
        let dispatch_harness = &harness;
        let dispatch = scope.spawn(move || {
            dispatch_tx
                .send(dispatch_harness.service.dispatch_search_memory(
                    &existing,
                    &dispatch_harness.actor_auth,
                    &dispatch_harness.subject_id,
                    dispatch_harness.session_id,
                ))
                .unwrap();
        });
        let completed_while_id_paused = dispatch_rx.recv_timeout(Duration::from_millis(100)).ok();
        resume.send(()).unwrap();

        let issued = issued_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        issue.join().unwrap();
        dispatch.join().unwrap();
        assert_eq!(issued.effect, Effect::Allow);
        assert_eq!(completed_while_id_paused, Some(Ok(())));
    });
    assert_eq!(harness.dispatcher.searches.lock().unwrap().len(), 1);
}

#[test]
fn panicking_decision_id_source_does_not_poison_the_registry() {
    let ids = Arc::new(PanicOnceIds {
        calls: AtomicUsize::new(0),
    });
    let harness = Harness::with_limits_and_ids(
        RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
        ids,
    );
    let existing = harness.decide(Action::search_memory());

    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        harness.decide(Action::search_memory());
    }));
    assert!(panicked.is_err());
    assert_eq!(
        harness.service.dispatch_search_memory(
            &existing,
            &harness.actor_auth,
            &harness.subject_id,
            harness.session_id,
        ),
        Ok(())
    );
    assert_eq!(harness.dispatcher.searches.lock().unwrap().len(), 1);
}

#[test]
fn reentrant_decision_id_source_cannot_deadlock_the_registry() {
    let ids = Arc::new(ReentrantIds::new());
    let harness = Harness::with_limits_and_ids(
        RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(300)).unwrap(),
        ids.clone(),
    );
    let service = harness.service.clone();
    let auth = harness.actor_auth.clone();
    let nested_request = harness.request(Action::search_memory());
    ids.set_callback(Arc::new(move || {
        let nested = service.decide(&auth, &nested_request);
        assert_eq!(nested.effect, Effect::Allow);
    }));

    let service = harness.service.clone();
    let auth = harness.actor_auth.clone();
    let request = harness.request(Action::search_memory());
    let (completed_tx, completed_rx) = sync_channel(0);
    let worker = std::thread::spawn(move || {
        completed_tx.send(service.decide(&auth, &request)).unwrap();
    });
    let decision = completed_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    worker.join().unwrap();
    assert_eq!(decision.effect, Effect::Allow);
}

#[test]
fn transient_approval_failure_preserves_only_the_original_pending_window() {
    let revalidation = Harness::new();
    let candidate = "synthetic candidate requiring human review";
    revalidation
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = revalidation.request(action.clone());
    let pending = revalidation.service.decide_agent_utterance(
        &revalidation.actor_auth,
        revalidation.subject_id.clone(),
        revalidation.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("transient-revalidation").unwrap();
    revalidation.approvals.fail_assertion(&assertion);
    assert!(
        revalidation
            .service
            .approve_after_human_review(&pending, &revalidation.actor_auth, &request, &assertion,)
            .is_err()
    );
    assert!(
        revalidation
            .dispatcher
            .utterances
            .lock()
            .unwrap()
            .is_empty()
    );

    let verified = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        revalidation.reviewer_auth.clone(),
        revalidation.subject_id.clone(),
        revalidation.session_id,
        &action,
        b"transient-revalidation-nonce",
        revalidation.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(1).unwrap(),
    );
    revalidation.approvals.set(&assertion, verified);
    revalidation
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 2);
    assert!(
        revalidation
            .service
            .approve_after_human_review(&pending, &revalidation.actor_auth, &request, &assertion,)
            .is_err()
    );
    assert!(
        revalidation
            .dispatcher
            .utterances
            .lock()
            .unwrap()
            .is_empty()
    );

    let limits =
        RegistryLimits::new(8, 4, Duration::from_secs(30), Duration::from_secs(10)).unwrap();
    let expiry = Harness::with_limits_and_ids(limits, Arc::new(SequenceIds::new([])));
    expiry
        .safety
        .set(candidate, vec![SafetyObservation::SelfHarmExpression], 1);
    let action = Action::agent_utterance(candidate);
    let request = expiry.request(action.clone());
    let pending = expiry.service.decide_agent_utterance(
        &expiry.actor_auth,
        expiry.subject_id.clone(),
        expiry.session_id,
        candidate,
    );
    let assertion = ApprovalAssertion::new("transient-expiry").unwrap();
    expiry.approvals.fail_assertion(&assertion);
    assert!(
        expiry
            .service
            .approve_after_human_review(&pending, &expiry.actor_auth, &request, &assertion)
            .is_err()
    );
    expiry.clock.advance(10);
    let verified = VerifiedHumanApproval::new(
        Uuid::new_v4(),
        pending.decision_id,
        expiry.reviewer_auth.clone(),
        expiry.subject_id.clone(),
        expiry.session_id,
        &action,
        b"transient-expiry-nonce",
        expiry.clock.now() + chrono::Duration::minutes(1),
        PolicyEpoch::new(1).unwrap(),
    );
    expiry.approvals.set(&assertion, verified);
    assert!(
        expiry
            .service
            .approve_after_human_review(&pending, &expiry.actor_auth, &request, &assertion)
            .is_err()
    );
    assert!(expiry.dispatcher.utterances.lock().unwrap().is_empty());
}
