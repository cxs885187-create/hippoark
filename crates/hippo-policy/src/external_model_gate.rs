use hippo_domain::{ConsentScope, ConsentState};

use crate::{PolicyOutcome, ReasonCode};

pub struct ExternalModelGate;

impl ExternalModelGate {
    pub fn evaluate(state: &ConsentState) -> PolicyOutcome {
        if !matches!(
            state,
            ConsentState::Active(_) | ConsentState::ScopeReduced(_)
        ) {
            return PolicyOutcome::deny(ReasonCode::ConsentInactive);
        }
        if !state.allows(ConsentScope::ExternalModel) {
            return PolicyOutcome::deny(ReasonCode::MissingConsentScope);
        }
        PolicyOutcome::allow()
    }
}
