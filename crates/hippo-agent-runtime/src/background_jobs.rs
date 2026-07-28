use std::collections::BTreeSet;

use crate::agent_definition::{
    AgentCapability, AgentRole, all_background_agent_definitions, forbidden_background_tool_names,
};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackgroundJobSpec {
    pub role: AgentRole,
    pub capabilities: BTreeSet<AgentCapability>,
    pub allowed_tool_names: BTreeSet<String>,
}

pub fn background_job_specs() -> Vec<BackgroundJobSpec> {
    all_background_agent_definitions()
        .into_iter()
        .map(|definition| BackgroundJobSpec {
            role: definition.role,
            capabilities: definition.capabilities,
            allowed_tool_names: definition.allowed_tool_names,
        })
        .collect()
}

pub fn background_jobs_are_draft_only() -> bool {
    let forbidden = forbidden_background_tool_names();
    background_job_specs().into_iter().all(|spec| {
        !spec
            .capabilities
            .contains(&AgentCapability::DialogueDelivery)
            && forbidden
                .iter()
                .all(|tool| !spec.allowed_tool_names.contains(*tool))
    })
}
