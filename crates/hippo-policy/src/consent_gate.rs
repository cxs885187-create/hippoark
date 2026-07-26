use hippo_domain::{ConsentScope, ConsentState};

use crate::{Action, ActionKind, Effect, PolicyOutcome, ReasonCode};

pub struct ConsentGate;

impl ConsentGate {
    pub fn evaluate(state: &ConsentState, action: &Action) -> PolicyOutcome {
        match action.kind() {
            ActionKind::LocalStop => {
                return PolicyOutcome::new(Effect::Stop, ReasonCode::ParticipantStop);
            }
            ActionKind::Unsupported => {
                return PolicyOutcome::deny(ReasonCode::UnsupportedAction);
            }
            _ => {}
        }

        if !matches!(
            state,
            ConsentState::Active(_) | ConsentState::ScopeReduced(_)
        ) {
            return PolicyOutcome::deny(ReasonCode::ConsentInactive);
        }

        let required_scope = match action.kind() {
            ActionKind::StartRecording => Some(ConsentScope::AudioRecording),
            ActionKind::Transcribe => Some(ConsentScope::Transcription),
            ActionKind::SearchMemory | ActionKind::AgentUtterance | ActionKind::ToolCall => {
                Some(ConsentScope::LocalAgentUse)
            }
            ActionKind::CallExternalModel => Some(ConsentScope::ExternalModel),
            ActionKind::ExportResearchData => Some(ConsentScope::ResearchUse),
            ActionKind::FamilyAccess => Some(ConsentScope::FamilyAuthorization),
            ActionKind::PauseSession => None,
            ActionKind::LocalStop | ActionKind::Unsupported => unreachable!(),
        };
        if required_scope.is_some_and(|scope| !state.allows(scope)) {
            return PolicyOutcome::deny(ReasonCode::MissingConsentScope);
        }

        PolicyOutcome::allow()
    }
}
