use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Mutex;

use chrono::{DateTime, Utc};
use hippo_domain::SubjectId;
use uuid::Uuid;

use crate::ports::{
    ApprovalAssertion, ArtifactRef, AuthContext, ExecutionEpochs, ExecutionLease, IdentitySnapshot,
    PolicyPorts, PolicyRuntime, SafetyContextSnapshot, VerifiedHumanApproval,
    VerifiedRedactedArtifact, authorized_context, external_request, simple_request, tool_request,
    utterance_request,
};
use crate::{
    Action, ActionKind, ApprovalError, ConsentSnapshot, ConsentVersion, DispatchError, Effect,
    LocalStopDirective, PolicyDecision, PolicyEpoch, PolicyGate, PolicyOutcome, PolicyRequest,
    ReasonCode, Role, SafetyGate, sha256,
};

const MAX_ID_ATTEMPTS: usize = 8;

pub struct PolicyService {
    ports: PolicyPorts,
    runtime: PolicyRuntime,
    authority: DecisionAuthority,
}

impl PolicyService {
    pub fn new(ports: PolicyPorts) -> Self {
        Self::with_runtime(ports, PolicyRuntime::default())
    }

    pub fn with_runtime(ports: PolicyPorts, runtime: PolicyRuntime) -> Self {
        Self {
            ports,
            runtime,
            authority: DecisionAuthority::default(),
        }
    }

    pub fn decide(&self, auth: &AuthContext, request: &PolicyRequest) -> PolicyDecision {
        if request.session_id.is_nil() || request.action.kind() == ActionKind::LocalStop {
            return self
                .issue_without_context(request, PolicyOutcome::deny(ReasonCode::InvalidRequest));
        }
        let (consent, identity) = match self.load_base(auth, request) {
            Ok(context) => context,
            Err(decision) => return decision,
        };
        let mut outcome = PolicyGate::evaluate(identity.role, &consent.state, &request.action);
        if outcome.effect == Effect::Allow && request.action.kind() == ActionKind::AgentUtterance {
            outcome = PolicyOutcome::deny(ReasonCode::SafetyCheckRequired);
        }
        let redaction = if outcome.effect == Effect::Allow
            && request.action.kind() == ActionKind::CallExternalModel
        {
            match self.load_redaction(&request.action) {
                Ok(proof) => Some(proof),
                Err(reason) => {
                    outcome = PolicyOutcome::deny(reason);
                    None
                }
            }
        } else {
            None
        };
        self.issue(
            request,
            consent.version,
            Some(identity),
            None,
            redaction,
            None,
            outcome,
        )
    }

    pub fn decide_agent_utterance(
        &self,
        auth: &AuthContext,
        subject_id: SubjectId,
        session_id: Uuid,
        candidate: &str,
    ) -> PolicyDecision {
        let request =
            PolicyRequest::new(subject_id, session_id, Action::agent_utterance(candidate));
        if session_id.is_nil() {
            return self
                .issue_without_context(&request, PolicyOutcome::deny(ReasonCode::InvalidRequest));
        }
        let (consent, identity) = match self.load_base(auth, &request) {
            Ok(context) => context,
            Err(decision) => return decision,
        };
        let base = PolicyGate::evaluate(identity.role, &consent.state, &request.action);
        if base.effect != Effect::Allow {
            return self.issue(
                &request,
                consent.version,
                Some(identity),
                None,
                None,
                None,
                base,
            );
        }
        let safety = match self
            .ports
            .safety
            .load_context(&request.subject_id, request.session_id)
        {
            Ok(snapshot) => snapshot,
            Err(_) => {
                return self.issue(
                    &request,
                    consent.version,
                    Some(identity),
                    None,
                    None,
                    None,
                    PolicyOutcome::deny(ReasonCode::SafetyUnavailable),
                );
            }
        };
        if safety.candidate_sha256 != sha256(candidate.as_bytes()) {
            return self.issue(
                &request,
                consent.version,
                Some(identity),
                None,
                None,
                None,
                PolicyOutcome::deny(ReasonCode::SafetyContextMismatch),
            );
        }
        let assessment = SafetyGate.assess(&safety.candidate, &safety.observations);
        let outcome = PolicyOutcome::new(assessment.effect, assessment.primary_reason());
        self.issue(
            &request,
            consent.version,
            Some(identity),
            Some(SafetyBinding::from_snapshot(&safety)),
            None,
            None,
            outcome,
        )
    }

    pub fn approve_after_human_review(
        &self,
        pending: &PolicyDecision,
        actor_auth: &AuthContext,
        request: &PolicyRequest,
        assertion: &ApprovalAssertion,
    ) -> Result<PolicyDecision, ApprovalError> {
        let record = self
            .authority
            .preflight(
                pending,
                &request.subject_id,
                request.session_id,
                &request.action,
                self.runtime.clock.now(),
            )
            .map_err(|_| ApprovalError::Denied)?;
        if record.decision.effect != Effect::RequireHumanApproval {
            return Err(ApprovalError::Denied);
        }
        let consent = self
            .ports
            .consent
            .load_consent(&request.subject_id)
            .map_err(|_| ApprovalError::Denied)?;
        if consent.version != record.consent_version
            || PolicyGate::evaluate(record.identity.role, &consent.state, &request.action).effect
                != Effect::Allow
        {
            self.authority.revoke(pending.decision_id);
            return Err(ApprovalError::Denied);
        }
        let actor = self
            .ports
            .identity
            .resolve(actor_auth, &request.subject_id, request.session_id)
            .map_err(|_| ApprovalError::Denied)?;
        if actor.principal_id != record.identity.principal_id {
            return Err(ApprovalError::Denied);
        }
        if actor != record.identity {
            self.authority.revoke(pending.decision_id);
            return Err(ApprovalError::Denied);
        }
        let safety_snapshot = self
            .ports
            .safety
            .load_context(&request.subject_id, request.session_id)
            .map_err(|_| ApprovalError::Denied)?;
        let Some(safety_binding) = &record.safety else {
            self.authority.revoke(pending.decision_id);
            return Err(ApprovalError::Denied);
        };
        if !safety_binding.matches(&safety_snapshot)
            || SafetyGate
                .assess(&safety_snapshot.candidate, &safety_snapshot.observations)
                .effect
                != Effect::RequireHumanApproval
        {
            self.authority.revoke(pending.decision_id);
            return Err(ApprovalError::Denied);
        }
        let verified = self
            .ports
            .approvals
            .verify(assertion)
            .map_err(|_| ApprovalError::Denied)?;
        let now = self.runtime.clock.now();
        if !approval_matches_request(&verified, pending, request, now) {
            return Err(ApprovalError::Denied);
        }
        let reviewer = self
            .ports
            .identity
            .resolve(
                &verified.reviewer_auth,
                &request.subject_id,
                request.session_id,
            )
            .map_err(|_| ApprovalError::Denied)?;
        if reviewer.role != Role::ResearchReviewer || reviewer.principal_id == actor.principal_id {
            return Err(ApprovalError::Denied);
        }
        self.authority
            .consume(pending, Effect::RequireHumanApproval, now)
            .map_err(|_| ApprovalError::Denied)?;
        let approval = ApprovalBinding {
            verified,
            reviewer_principal_id: reviewer.principal_id,
            reviewer_identity_epoch: reviewer.epoch,
        };
        Ok(self.issue(
            request,
            consent.version,
            Some(actor),
            record.safety,
            record.redaction,
            Some(approval),
            PolicyOutcome::new(Effect::Allow, ReasonCode::HumanApproved),
        ))
    }

    pub fn dispatch_start_recording(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<(), DispatchError> {
        self.dispatch_simple(
            decision,
            auth,
            subject_id,
            session_id,
            Action::start_recording(),
        )
    }

    pub fn dispatch_transcribe(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<(), DispatchError> {
        self.dispatch_simple(decision, auth, subject_id, session_id, Action::transcribe())
    }

    pub fn dispatch_search_memory(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<(), DispatchError> {
        self.dispatch_simple(
            decision,
            auth,
            subject_id,
            session_id,
            Action::search_memory(),
        )
    }

    pub fn dispatch_export_research_data(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<(), DispatchError> {
        self.dispatch_simple(
            decision,
            auth,
            subject_id,
            session_id,
            Action::export_research_data(),
        )
    }

    pub fn dispatch_family_access(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<(), DispatchError> {
        self.dispatch_simple(
            decision,
            auth,
            subject_id,
            session_id,
            Action::family_access(),
        )
    }

    pub fn dispatch_pause_session(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
    ) -> Result<(), DispatchError> {
        self.dispatch_simple(
            decision,
            auth,
            subject_id,
            session_id,
            Action::pause_session(),
        )
    }

    pub fn dispatch_tool_call(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
        tool_name: &str,
        payload: &serde_json::Value,
    ) -> Result<(), DispatchError> {
        let action = Action::tool_call(tool_name, payload).map_err(|_| DispatchError::Denied)?;
        let prepared =
            self.prepare_dispatch(decision, auth, subject_id, session_id, &action, None)?;
        let context = prepared.authorized_context();
        self.ports
            .dispatcher
            .call_tool(tool_request(context, tool_name.to_owned(), payload.clone()))
            .map_err(|_| DispatchError::ProviderFailed)
    }

    pub fn dispatch_agent_utterance(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
        candidate: &str,
    ) -> Result<(), DispatchError> {
        let action = Action::agent_utterance(candidate);
        let prepared =
            self.prepare_dispatch(decision, auth, subject_id, session_id, &action, None)?;
        let context = prepared.authorized_context();
        self.ports
            .dispatcher
            .deliver_agent_utterance(utterance_request(context, candidate.to_owned()))
            .map_err(|_| DispatchError::ProviderFailed)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn dispatch_external_model(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
        artifact: &ArtifactRef,
        payload: &[u8],
    ) -> Result<(), DispatchError> {
        let action = Action::call_external_model(artifact.clone());
        let prepared = self.prepare_dispatch(
            decision,
            auth,
            subject_id,
            session_id,
            &action,
            Some(payload),
        )?;
        let context = prepared.authorized_context();
        self.ports
            .dispatcher
            .call_external_model(external_request(
                context,
                artifact.clone(),
                payload.to_vec(),
            ))
            .map_err(|_| DispatchError::ProviderFailed)
    }

    pub fn local_stop(&self, subject_id: SubjectId, session_id: Uuid) -> LocalStopDirective {
        LocalStopDirective::request(subject_id, session_id)
    }

    fn dispatch_simple(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
        action: Action,
    ) -> Result<(), DispatchError> {
        let prepared =
            self.prepare_dispatch(decision, auth, subject_id, session_id, &action, None)?;
        let kind = action.kind();
        let request = simple_request(prepared.authorized_context());
        let result = match kind {
            ActionKind::StartRecording => self.ports.dispatcher.start_recording(request),
            ActionKind::Transcribe => self.ports.dispatcher.transcribe(request),
            ActionKind::SearchMemory => self.ports.dispatcher.search_memory(request),
            ActionKind::ExportResearchData => self.ports.dispatcher.export_research_data(request),
            ActionKind::FamilyAccess => self.ports.dispatcher.family_access(request),
            ActionKind::PauseSession => self.ports.dispatcher.pause_session(request),
            ActionKind::AgentUtterance
            | ActionKind::CallExternalModel
            | ActionKind::ToolCall
            | ActionKind::LocalStop
            | ActionKind::Unsupported => return Err(DispatchError::Denied),
        };
        result.map_err(|_| DispatchError::ProviderFailed)
    }

    fn prepare_dispatch<'a>(
        &'a self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
        action: &Action,
        external_payload: Option<&[u8]>,
    ) -> Result<PreparedDispatch<'a>, DispatchError> {
        self.validate_dispatch(
            decision,
            auth,
            subject_id,
            session_id,
            action,
            external_payload,
            self.runtime.clock.now(),
        )?;
        let lease = self
            .ports
            .coordinator
            .acquire_execution()
            .map_err(|_| DispatchError::Denied)?;
        let now = self.runtime.clock.now();
        let context = self.validate_dispatch(
            decision,
            auth,
            subject_id,
            session_id,
            action,
            external_payload,
            now,
        )?;
        self.authority.consume(decision, Effect::Allow, now)?;
        Ok(PreparedDispatch {
            _lease: lease,
            context,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn validate_dispatch(
        &self,
        decision: &PolicyDecision,
        auth: &AuthContext,
        subject_id: &SubjectId,
        session_id: Uuid,
        action: &Action,
        external_payload: Option<&[u8]>,
        now: DateTime<Utc>,
    ) -> Result<PreparedContext, DispatchError> {
        let record = self
            .authority
            .preflight(decision, subject_id, session_id, action, now)?;
        if let Some(payload) = external_payload {
            let Some(redaction) = &record.redaction else {
                return Err(DispatchError::Denied);
            };
            if redaction.proof.payload_sha256 != sha256(payload) {
                return Err(DispatchError::Denied);
            }
        }
        let consent = match self.ports.consent.load_consent(subject_id) {
            Ok(consent) => consent,
            Err(_) => return self.revoke_and_deny(decision.decision_id),
        };
        if consent.version != record.consent_version
            || PolicyGate::evaluate(record.identity.role, &consent.state, action).effect
                != Effect::Allow
        {
            return self.revoke_and_deny(decision.decision_id);
        }
        let identity = match self.ports.identity.resolve(auth, subject_id, session_id) {
            Ok(identity) => identity,
            Err(_) => return Err(DispatchError::Denied),
        };
        if identity.principal_id != record.identity.principal_id {
            return Err(DispatchError::Denied);
        }
        if identity != record.identity {
            return self.revoke_and_deny(decision.decision_id);
        }
        if let Some(binding) = &record.safety {
            let snapshot = match self.ports.safety.load_context(subject_id, session_id) {
                Ok(snapshot) => snapshot,
                Err(_) => return self.revoke_and_deny(decision.decision_id),
            };
            if !binding.matches(&snapshot) {
                return self.revoke_and_deny(decision.decision_id);
            }
            let effect = SafetyGate
                .assess(&snapshot.candidate, &snapshot.observations)
                .effect;
            let approved_human_risk =
                record.approval.is_some() && effect == Effect::RequireHumanApproval;
            if effect != Effect::Allow && !approved_human_risk {
                return self.revoke_and_deny(decision.decision_id);
            }
        }
        if let Some(binding) = &record.redaction {
            let current = match self.ports.redaction.verify(&binding.proof.artifact) {
                Ok(proof) => proof,
                Err(_) => return self.revoke_and_deny(decision.decision_id),
            };
            if current != binding.proof {
                return self.revoke_and_deny(decision.decision_id);
            }
        }
        if let Some(binding) = &record.approval {
            let current = match self.ports.approvals.load(binding.verified.approval_id) {
                Ok(approval) => approval,
                Err(_) => return self.revoke_and_deny(decision.decision_id),
            };
            if current != binding.verified || current.expires_at <= now {
                return self.revoke_and_deny(decision.decision_id);
            }
            let reviewer =
                match self
                    .ports
                    .identity
                    .resolve(&current.reviewer_auth, subject_id, session_id)
                {
                    Ok(identity) => identity,
                    Err(_) => return self.revoke_and_deny(decision.decision_id),
                };
            if reviewer.role != Role::ResearchReviewer
                || reviewer.principal_id != binding.reviewer_principal_id
                || reviewer.epoch != binding.reviewer_identity_epoch
            {
                return self.revoke_and_deny(decision.decision_id);
            }
        }
        Ok(PreparedContext {
            decision_id: decision.decision_id,
            subject_id: subject_id.clone(),
            session_id,
            action_kind: action.kind(),
            identity,
            consent_version: consent.version,
            safety_epoch: record.safety.map(|binding| binding.epoch),
            redaction_epoch: record.redaction.map(|binding| binding.proof.epoch),
            approval_id: record
                .approval
                .as_ref()
                .map(|binding| binding.verified.approval_id),
            approval_epoch: record
                .approval
                .as_ref()
                .map(|binding| binding.verified.epoch),
        })
    }

    fn revoke_and_deny<T>(&self, decision_id: Uuid) -> Result<T, DispatchError> {
        self.authority.revoke(decision_id);
        Err(DispatchError::Denied)
    }

    fn load_base(
        &self,
        auth: &AuthContext,
        request: &PolicyRequest,
    ) -> Result<(ConsentSnapshot, IdentitySnapshot), PolicyDecision> {
        let consent = self
            .ports
            .consent
            .load_consent(&request.subject_id)
            .map_err(|_| {
                self.issue_without_context(
                    request,
                    PolicyOutcome::deny(ReasonCode::ConsentUnavailable),
                )
            })?;
        let identity = self
            .ports
            .identity
            .resolve(auth, &request.subject_id, request.session_id)
            .map_err(|_| {
                self.issue(
                    request,
                    consent.version,
                    None,
                    None,
                    None,
                    None,
                    PolicyOutcome::deny(ReasonCode::IdentityUnavailable),
                )
            })?;
        Ok((consent, identity))
    }

    fn load_redaction(&self, action: &Action) -> Result<RedactionBinding, ReasonCode> {
        let artifact = action
            .artifact_ref()
            .ok_or(ReasonCode::RedactionProofMismatch)?;
        let proof = self
            .ports
            .redaction
            .verify(&artifact)
            .map_err(|_| ReasonCode::RedactionProofUnavailable)?;
        if proof.artifact != artifact {
            return Err(ReasonCode::RedactionProofMismatch);
        }
        Ok(RedactionBinding { proof })
    }

    fn issue_without_context(
        &self,
        _request: &PolicyRequest,
        outcome: PolicyOutcome,
    ) -> PolicyDecision {
        let now = self.runtime.clock.now();
        decision(self.runtime.ids.next_id(), outcome, None, now, now, None)
    }

    #[allow(clippy::too_many_arguments)]
    fn issue(
        &self,
        request: &PolicyRequest,
        consent_version: ConsentVersion,
        identity: Option<IdentitySnapshot>,
        safety: Option<SafetyBinding>,
        redaction: Option<RedactionBinding>,
        approval: Option<ApprovalBinding>,
        outcome: PolicyOutcome,
    ) -> PolicyDecision {
        self.authority.issue(
            &self.runtime,
            request.subject_id.clone(),
            request.session_id,
            request.action.clone(),
            consent_version,
            identity,
            safety,
            redaction,
            approval,
            outcome,
        )
    }
}

#[derive(Clone)]
struct SafetyBinding {
    epoch: PolicyEpoch,
    candidate_sha256: [u8; 32],
}

impl SafetyBinding {
    fn from_snapshot(snapshot: &SafetyContextSnapshot) -> Self {
        Self {
            epoch: snapshot.epoch,
            candidate_sha256: snapshot.candidate_sha256,
        }
    }

    fn matches(&self, snapshot: &SafetyContextSnapshot) -> bool {
        self.epoch == snapshot.epoch && self.candidate_sha256 == snapshot.candidate_sha256
    }
}

#[derive(Clone)]
struct RedactionBinding {
    proof: VerifiedRedactedArtifact,
}

#[derive(Clone)]
struct ApprovalBinding {
    verified: VerifiedHumanApproval,
    reviewer_principal_id: String,
    reviewer_identity_epoch: PolicyEpoch,
}

struct DecisionRecord {
    decision: PolicyDecision,
    subject_id: SubjectId,
    session_id: Uuid,
    action: Action,
    consent_version: ConsentVersion,
    identity: IdentitySnapshot,
    safety: Option<SafetyBinding>,
    redaction: Option<RedactionBinding>,
    approval: Option<ApprovalBinding>,
}

#[derive(Clone)]
struct RecordSnapshot {
    decision: PolicyDecision,
    consent_version: ConsentVersion,
    identity: IdentitySnapshot,
    safety: Option<SafetyBinding>,
    redaction: Option<RedactionBinding>,
    approval: Option<ApprovalBinding>,
}

impl From<&DecisionRecord> for RecordSnapshot {
    fn from(record: &DecisionRecord) -> Self {
        Self {
            decision: record.decision.clone(),
            consent_version: record.consent_version,
            identity: record.identity.clone(),
            safety: record.safety.clone(),
            redaction: record.redaction.clone(),
            approval: record.approval.clone(),
        }
    }
}

#[derive(Default)]
struct DecisionAuthority {
    records: Mutex<HashMap<Uuid, DecisionRecord>>,
}

impl DecisionAuthority {
    #[allow(clippy::too_many_arguments)]
    fn issue(
        &self,
        runtime: &PolicyRuntime,
        subject_id: SubjectId,
        session_id: Uuid,
        action: Action,
        consent_version: ConsentVersion,
        identity: Option<IdentitySnapshot>,
        safety: Option<SafetyBinding>,
        redaction: Option<RedactionBinding>,
        approval: Option<ApprovalBinding>,
        outcome: PolicyOutcome,
    ) -> PolicyDecision {
        let now = runtime.clock.now();
        let executable = matches!(outcome.effect, Effect::Allow | Effect::RequireHumanApproval);
        let ttl = if outcome.effect == Effect::RequireHumanApproval {
            runtime.limits.pending_ttl
        } else {
            runtime.limits.allow_ttl
        };
        if !executable {
            return decision(
                runtime.ids.next_id(),
                outcome,
                Some(consent_version),
                now,
                now,
                approval.as_ref(),
            );
        }
        let Some(expires_at) = chrono::Duration::from_std(ttl)
            .ok()
            .and_then(|ttl| now.checked_add_signed(ttl))
        else {
            return decision(
                runtime.ids.next_id(),
                PolicyOutcome::deny(ReasonCode::RegistryUnavailable),
                Some(consent_version),
                now,
                now,
                None,
            );
        };
        let Some(identity) = identity else {
            return decision(
                runtime.ids.next_id(),
                PolicyOutcome::deny(ReasonCode::RegistryUnavailable),
                Some(consent_version),
                now,
                now,
                None,
            );
        };
        for _ in 0..MAX_ID_ATTEMPTS {
            let decision_id = runtime.ids.next_id();
            let Ok(mut records) = self.records.lock() else {
                return decision(
                    decision_id,
                    PolicyOutcome::deny(ReasonCode::RegistryUnavailable),
                    Some(consent_version),
                    now,
                    now,
                    None,
                );
            };
            cleanup_expired(&mut records, now);
            let per_binding = records
                .values()
                .filter(|record| record.subject_id == subject_id && record.session_id == session_id)
                .count();
            if records.len() >= runtime.limits.max_total
                || per_binding >= runtime.limits.max_per_subject_session
            {
                return decision(
                    decision_id,
                    PolicyOutcome::deny(ReasonCode::RegistryCapacityExceeded),
                    Some(consent_version),
                    now,
                    now,
                    None,
                );
            }
            if let Entry::Vacant(entry) = records.entry(decision_id) {
                let decision = decision(
                    decision_id,
                    outcome,
                    Some(consent_version),
                    now,
                    expires_at,
                    approval.as_ref(),
                );
                entry.insert(DecisionRecord {
                    decision: decision.clone(),
                    subject_id,
                    session_id,
                    action,
                    consent_version,
                    identity,
                    safety,
                    redaction,
                    approval,
                });
                return decision;
            }
        }
        decision(
            runtime.ids.next_id(),
            PolicyOutcome::deny(ReasonCode::RegistryUnavailable),
            Some(consent_version),
            now,
            now,
            None,
        )
    }

    fn preflight(
        &self,
        decision: &PolicyDecision,
        subject_id: &SubjectId,
        session_id: Uuid,
        action: &Action,
        now: DateTime<Utc>,
    ) -> Result<RecordSnapshot, DispatchError> {
        let mut records = self.records.lock().map_err(|_| DispatchError::Denied)?;
        cleanup_expired(&mut records, now);
        let record = records
            .get(&decision.decision_id)
            .ok_or(DispatchError::Denied)?;
        if record.decision != *decision
            || record.subject_id != *subject_id
            || record.session_id != session_id
            || record.action != *action
        {
            return Err(DispatchError::Denied);
        }
        Ok(RecordSnapshot::from(record))
    }

    fn consume(
        &self,
        decision: &PolicyDecision,
        expected_effect: Effect,
        now: DateTime<Utc>,
    ) -> Result<(), DispatchError> {
        let mut records = self.records.lock().map_err(|_| DispatchError::Denied)?;
        cleanup_expired(&mut records, now);
        let record = records
            .get(&decision.decision_id)
            .ok_or(DispatchError::Denied)?;
        if record.decision != *decision || record.decision.effect != expected_effect {
            return Err(DispatchError::Denied);
        }
        records.remove(&decision.decision_id);
        Ok(())
    }

    fn revoke(&self, decision_id: Uuid) {
        if let Ok(mut records) = self.records.lock() {
            records.remove(&decision_id);
        }
    }
}

struct PreparedDispatch<'a> {
    _lease: ExecutionLease<'a>,
    context: PreparedContext,
}

struct PreparedContext {
    decision_id: Uuid,
    subject_id: SubjectId,
    session_id: Uuid,
    action_kind: ActionKind,
    identity: IdentitySnapshot,
    consent_version: ConsentVersion,
    safety_epoch: Option<PolicyEpoch>,
    redaction_epoch: Option<PolicyEpoch>,
    approval_id: Option<Uuid>,
    approval_epoch: Option<PolicyEpoch>,
}

impl PreparedDispatch<'_> {
    fn authorized_context(&self) -> crate::ports::AuthorizedContext {
        self.context.authorized_context()
    }
}

impl PreparedContext {
    fn authorized_context(&self) -> crate::ports::AuthorizedContext {
        authorized_context(
            self.decision_id,
            self.action_kind,
            self.subject_id.clone(),
            self.session_id,
            self.identity.principal_id.clone(),
            ExecutionEpochs {
                consent_version: self.consent_version,
                identity_epoch: self.identity.epoch,
                safety_epoch: self.safety_epoch,
                redaction_epoch: self.redaction_epoch,
                approval_id: self.approval_id,
                approval_epoch: self.approval_epoch,
            },
        )
    }
}

fn cleanup_expired(records: &mut HashMap<Uuid, DecisionRecord>, now: DateTime<Utc>) {
    records.retain(|_, record| record.decision.expires_at > now);
}

fn decision(
    decision_id: Uuid,
    outcome: PolicyOutcome,
    consent_version: Option<ConsentVersion>,
    evaluated_at: DateTime<Utc>,
    expires_at: DateTime<Utc>,
    approval: Option<&ApprovalBinding>,
) -> PolicyDecision {
    PolicyDecision {
        decision_id,
        effect: outcome.effect,
        reason_code: outcome.reason_code,
        consent_version,
        evaluated_at,
        expires_at,
        approval_id: approval.map(|binding| binding.verified.approval_id),
        reviewer_principal_hash: approval
            .map(|binding| sha256(binding.reviewer_principal_id.as_bytes())),
    }
}

fn approval_matches_request(
    approval: &VerifiedHumanApproval,
    pending: &PolicyDecision,
    request: &PolicyRequest,
    now: DateTime<Utc>,
) -> bool {
    !approval.approval_id.is_nil()
        && approval.pending_decision_id == pending.decision_id
        && approval.subject_id == request.subject_id
        && approval.session_id == request.session_id
        && approval.action_sha256 == request.action.digest()
        && approval.nonce_sha256 != sha256(b"")
        && approval.expires_at > now
}
