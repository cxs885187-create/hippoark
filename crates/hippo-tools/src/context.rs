use hippo_domain::{ActorType, SubjectId};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActorIdentity {
    pub actor_type: ActorType,
    pub actor_id: String,
}

impl ActorIdentity {
    pub fn local_agent(actor_id: impl Into<String>) -> Self {
        Self {
            actor_type: ActorType::LocalAgent,
            actor_id: actor_id.into(),
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ToolContext {
    pub subject_id: SubjectId,
    pub session_id: String,
    pub actor: ActorIdentity,
    pub policy_decision_id: String,
    pub consent_version: i64,
    pub request_id: String,
}

impl ToolContext {
    pub fn approved_for(subject_id: impl Into<String>) -> Self {
        let raw_subject_id = subject_id.into();
        Self {
            subject_id: SubjectId::parse(raw_subject_id).expect("valid subject id"),
            session_id: "test-session".to_string(),
            actor: ActorIdentity::local_agent("hippo-interview-agent"),
            policy_decision_id: "policy-decision-approved".to_string(),
            consent_version: 1,
            request_id: "request-1".to_string(),
        }
    }

    pub(crate) fn is_authorized(&self) -> bool {
        !self.session_id.trim().is_empty()
            && !self.actor.actor_id.trim().is_empty()
            && !self.policy_decision_id.trim().is_empty()
            && self.consent_version > 0
            && !self.request_id.trim().is_empty()
    }
}
