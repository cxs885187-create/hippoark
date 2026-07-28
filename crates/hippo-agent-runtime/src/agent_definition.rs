use std::collections::BTreeSet;

use hippo_tools::V1_INTERVIEW_TOOL_NAMES;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AgentRole {
    InterviewConductor,
    ResearchCopilot,
    MemoryCurator,
    AssetCurator,
    LanguageAnalyst,
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum AgentCapability {
    DialogueDelivery,
    ToolUse,
    InformationGapDraft,
    TranscriptDoubt,
    RevisitSuggestion,
    DecisionExplanation,
    MemoryDraft,
    AssetDraft,
    LanguageObservation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentDefinition {
    pub role: AgentRole,
    pub name: String,
    pub system_prompt: String,
    pub capabilities: BTreeSet<AgentCapability>,
    pub allowed_tool_names: BTreeSet<String>,
}

impl AgentDefinition {
    pub fn has_capability(&self, capability: AgentCapability) -> bool {
        self.capabilities.contains(&capability)
    }
}

pub fn interview_conductor_definition() -> AgentDefinition {
    AgentDefinition {
        role: AgentRole::InterviewConductor,
        name: "InterviewConductor".to_string(),
        system_prompt: include_str!("../agents/interview-conductor.md").to_string(),
        capabilities: BTreeSet::from([AgentCapability::DialogueDelivery, AgentCapability::ToolUse]),
        allowed_tool_names: V1_INTERVIEW_TOOL_NAMES
            .iter()
            .map(|tool| (*tool).to_string())
            .collect(),
    }
}

pub fn research_copilot_definition() -> AgentDefinition {
    AgentDefinition {
        role: AgentRole::ResearchCopilot,
        name: "ResearchCopilot".to_string(),
        system_prompt: include_str!("../agents/research-copilot.md").to_string(),
        capabilities: BTreeSet::from([
            AgentCapability::InformationGapDraft,
            AgentCapability::TranscriptDoubt,
            AgentCapability::RevisitSuggestion,
            AgentCapability::DecisionExplanation,
        ]),
        allowed_tool_names: BTreeSet::new(),
    }
}

pub fn memory_curator_definition() -> AgentDefinition {
    AgentDefinition {
        role: AgentRole::MemoryCurator,
        name: "MemoryCurator".to_string(),
        system_prompt: "只读取研究员批准的 L0 转写，生成可复核的 Memory 草稿；不得面向老人发言。"
            .to_string(),
        capabilities: BTreeSet::from([AgentCapability::MemoryDraft]),
        allowed_tool_names: BTreeSet::new(),
    }
}

pub fn all_background_agent_definitions() -> Vec<AgentDefinition> {
    vec![
        research_copilot_definition(),
        memory_curator_definition(),
        AgentDefinition {
            role: AgentRole::AssetCurator,
            name: "AssetCurator".to_string(),
            system_prompt: "只生成事实、归因、智慧三层资产草稿；不得面向老人发言。".to_string(),
            capabilities: BTreeSet::from([AgentCapability::AssetDraft]),
            allowed_tool_names: BTreeSet::new(),
        },
        AgentDefinition {
            role: AgentRole::LanguageAnalyst,
            name: "LanguageAnalyst".to_string(),
            system_prompt: "只生成确定性语言观察；不得面向老人发言。".to_string(),
            capabilities: BTreeSet::from([AgentCapability::LanguageObservation]),
            allowed_tool_names: BTreeSet::new(),
        },
    ]
}

pub fn forbidden_background_tool_names() -> Vec<&'static str> {
    vec![
        "hippo.dialogue.deliver_prompt",
        "hippo.recording.get_status",
        "hippo.export.create_bundle",
        "hippo.export.destroy_bundle",
        "hippo.memory.retract",
        "hippo.memory.rebuild",
        "hippo.subject.destroy",
        "hippo.evidence.destroy",
    ]
}
