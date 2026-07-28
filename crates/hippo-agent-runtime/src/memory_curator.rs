use std::collections::BTreeSet;

use thiserror::Error;

use crate::agent_definition::AgentCapability;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum L0ApprovalState {
    PendingReview,
    Approved,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApprovedL0Turn {
    pub subject_id: String,
    pub approved_turn_id: String,
    pub text: String,
    pub approval_state: L0ApprovalState,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MemoryDraft {
    pub subject_id: String,
    pub source_turn_id: String,
    pub text: String,
    pub deliverable_to_elder: bool,
}

#[derive(Clone, Copy, Debug, Error, Eq, PartialEq)]
pub enum MemoryCuratorError {
    #[error("memory curator may only consume approved L0 turns")]
    UnapprovedL0Turn,
}

#[derive(Clone, Debug, Default)]
pub struct MemoryCurator;

impl MemoryCurator {
    pub fn new() -> Self {
        Self
    }

    pub fn capabilities(&self) -> BTreeSet<AgentCapability> {
        BTreeSet::from([AgentCapability::MemoryDraft])
    }

    pub fn allowed_tool_names(&self) -> BTreeSet<&'static str> {
        BTreeSet::new()
    }

    pub fn draft_from_l0(&self, turn: ApprovedL0Turn) -> Result<MemoryDraft, MemoryCuratorError> {
        if turn.approval_state != L0ApprovalState::Approved {
            return Err(MemoryCuratorError::UnapprovedL0Turn);
        }

        Ok(MemoryDraft {
            subject_id: turn.subject_id,
            source_turn_id: turn.approved_turn_id,
            text: turn.text,
            deliverable_to_elder: false,
        })
    }
}
