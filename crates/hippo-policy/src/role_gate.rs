use crate::{ActionKind, Effect, PolicyOutcome, ReasonCode};

/// Roles use least privilege: participants can pause, field researchers can
/// collect local data, reviewers can search/export research data, family
/// delegates can use only authorized family access, and the system agent can
/// operate only local-agent and explicitly consented external-model actions.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Participant,
    FieldResearcher,
    ResearchReviewer,
    FamilyDelegate,
    SystemAgent,
}

pub struct RoleGate;

impl RoleGate {
    pub fn evaluate(role: Role, action: ActionKind) -> PolicyOutcome {
        if action == ActionKind::LocalStop {
            return PolicyOutcome::new(Effect::Stop, ReasonCode::ParticipantStop);
        }
        let allowed = match role {
            Role::Participant => matches!(action, ActionKind::PauseSession),
            Role::FieldResearcher => matches!(
                action,
                ActionKind::StartRecording
                    | ActionKind::Transcribe
                    | ActionKind::SearchMemory
                    | ActionKind::PauseSession
            ),
            Role::ResearchReviewer => {
                matches!(
                    action,
                    ActionKind::SearchMemory | ActionKind::ExportResearchData
                )
            }
            Role::FamilyDelegate => matches!(action, ActionKind::FamilyAccess),
            Role::SystemAgent => matches!(
                action,
                ActionKind::Transcribe
                    | ActionKind::SearchMemory
                    | ActionKind::AgentUtterance
                    | ActionKind::CallExternalModel
                    | ActionKind::PauseSession
                    | ActionKind::ToolCall
            ),
        };
        if allowed {
            PolicyOutcome::allow()
        } else {
            PolicyOutcome::deny(if action == ActionKind::Unsupported {
                ReasonCode::UnsupportedAction
            } else {
                ReasonCode::RoleForbidden
            })
        }
    }
}
