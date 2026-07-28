use std::collections::BTreeSet;

use crate::agent_definition::AgentCapability;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationDraft {
    pub kind: String,
    pub text: String,
    pub deliverable_to_elder: bool,
}

#[derive(Clone, Debug, Default)]
pub struct ResearchCopilot;

impl ResearchCopilot {
    pub fn new() -> Self {
        Self
    }

    pub fn capabilities(&self) -> BTreeSet<AgentCapability> {
        BTreeSet::from([
            AgentCapability::InformationGapDraft,
            AgentCapability::TranscriptDoubt,
            AgentCapability::RevisitSuggestion,
            AgentCapability::DecisionExplanation,
        ])
    }

    pub fn allowed_tool_names(&self) -> BTreeSet<&'static str> {
        BTreeSet::new()
    }

    pub fn information_gaps(&self, transcript_excerpt: &str) -> Vec<ObservationDraft> {
        vec![ObservationDraft {
            kind: "information_gap".to_string(),
            text: format!("待补充：{transcript_excerpt}"),
            deliverable_to_elder: false,
        }]
    }

    pub fn transcript_doubts(&self, transcript_excerpt: &str) -> Vec<ObservationDraft> {
        vec![ObservationDraft {
            kind: "transcript_doubt".to_string(),
            text: format!("需复核转写：{transcript_excerpt}"),
            deliverable_to_elder: false,
        }]
    }

    pub fn revisit_suggestions(&self, transcript_excerpt: &str) -> Vec<ObservationDraft> {
        vec![ObservationDraft {
            kind: "revisit_suggestion".to_string(),
            text: format!("建议稍后回访：{transcript_excerpt}"),
            deliverable_to_elder: false,
        }]
    }

    pub fn current_decision_explanation(&self, decision: &str) -> ObservationDraft {
        ObservationDraft {
            kind: "decision_explanation".to_string(),
            text: decision.to_string(),
            deliverable_to_elder: false,
        }
    }
}
